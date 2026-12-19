//! Protokol API eksternal Dynamic Island (versi 1).
//!
//! Transport: named pipe `\\.\pipe\dynamic-island-<USERNAME>`, hanya bisa dibuka user yang sama.
//! Setiap pesan = satu baris JSON (UTF-8, diakhiri `\n`, maksimal [`MAX_LINE`] byte).
//!
//! ```text
//! → {"v":1,"req":1,"op":"activity.start","id":"build","compact":{"trailing":{"text":"62%"}}}
//! ← {"v":1,"req":1,"ok":true}
//! ← {"v":1,"event":"action","id":"build","button":"cancel"}     (setelah "subscribe")
//! ```
//!
//! Crate ini hanya berisi tipe & validasi (tanpa Windows) sehingga bisa dipakai server, SDK, dan
//! diuji/di-fuzz dengan cepat.

mod base64;
mod model;

pub use base64::decode as decode_base64;
pub use model::*;

use serde::{Deserialize, Serialize};
use serde_json::Value;

/// Versi protokol yang didukung server ini.
pub const PROTOCOL: u32 = 1;
/// Batas satu baris pesan (termasuk gambar base64).
pub const MAX_LINE: usize = 512 * 1024;
/// Batas gambar setelah decode base64.
pub const MAX_IMAGE_BYTES: usize = 256 * 1024;
/// Aktivitas eksternal yang boleh hidup bersamaan (semua klien).
pub const MAX_ACTIVITIES: usize = 8;
/// Koneksi bersamaan.
pub const MAX_CONNECTIONS: usize = 8;
/// Rate limit per koneksi: isi ulang token per detik & kapasitas burst.
pub const RATE_PER_SEC: f64 = 30.0;
pub const RATE_BURST: f64 = 60.0;

/// Nama pipe untuk user tertentu.
pub fn pipe_name(user: &str) -> String {
    let user: String = user
        .chars()
        .map(|c| if c == '\\' || c == '/' { '_' } else { c })
        .collect();
    format!(r"\\.\pipe\dynamic-island-{user}")
}

/// Permintaan dari klien.
#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
#[serde(tag = "op")]
pub enum Request {
    /// Info server & versi protokol.
    #[serde(rename = "hello")]
    Hello,
    /// Mulai (atau ganti seluruhnya) aktivitas dengan `id` ini.
    #[serde(rename = "activity.start")]
    Start(ActivitySpec),
    /// Ubah sebagian aktivitas: bagian yang dikirim menggantikan bagian lama.
    #[serde(rename = "activity.update")]
    Update(ActivitySpec),
    /// Akhiri aktivitas; `dismiss_after` detik menampilkan keadaan terakhir dulu (maks 10).
    #[serde(rename = "activity.end")]
    End {
        id: String,
        #[serde(default)]
        dismiss_after: f64,
    },
    /// Daftar id aktivitas yang sedang hidup.
    #[serde(rename = "activity.list")]
    List,
    /// Alert singkat (seperti HUD) atau banner bila ada `text`.
    #[serde(rename = "alert.show")]
    Alert(AlertSpec),
    /// Koneksi ini menerima event (tombol ditekan, aktivitas disembunyikan/berakhir).
    #[serde(rename = "subscribe")]
    Subscribe,
}

impl Request {
    pub fn op(&self) -> &'static str {
        match self {
            Request::Hello => "hello",
            Request::Start(_) => "activity.start",
            Request::Update(_) => "activity.update",
            Request::End { .. } => "activity.end",
            Request::List => "activity.list",
            Request::Alert(_) => "alert.show",
            Request::Subscribe => "subscribe",
        }
    }
}

/// Amplop: versi + nomor permintaan opsional (dikembalikan apa adanya di respons).
#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
pub struct Envelope {
    #[serde(default = "default_version")]
    pub v: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub req: Option<Value>,
    #[serde(flatten)]
    pub request: Request,
}

fn default_version() -> u32 {
    PROTOCOL
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ErrorCode {
    /// Baris bukan JSON / tidak cocok skema.
    Parse,
    /// Versi protokol tidak didukung.
    Version,
    /// Nilai tidak valid (id, warna, ikon, gambar, …).
    Invalid,
    /// `id` tidak dikenal.
    NotFound,
    /// Batas tercapai (jumlah aktivitas, koneksi, ukuran).
    Limit,
    /// Terlalu banyak pesan.
    RateLimited,
    /// API dimatikan di Settings.
    Disabled,
    /// Island tidak menjawab tepat waktu.
    Busy,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ApiError {
    pub code: ErrorCode,
    pub message: String,
}

impl ApiError {
    pub fn new(code: ErrorCode, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
        }
    }
}

impl std::fmt::Display for ApiError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{:?}: {}", self.code, self.message)
    }
}

impl std::error::Error for ApiError {}

/// Jawaban untuk satu permintaan.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Response {
    pub v: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub req: Option<Value>,
    pub ok: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub result: Option<Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<ApiError>,
}

impl Response {
    pub fn ok(req: Option<Value>, result: Option<Value>) -> Self {
        Self {
            v: PROTOCOL,
            req,
            ok: true,
            result,
            error: None,
        }
    }

    pub fn err(req: Option<Value>, error: ApiError) -> Self {
        Self {
            v: PROTOCOL,
            req,
            ok: false,
            result: None,
            error: Some(error),
        }
    }

    pub fn to_line(&self) -> String {
        let mut s = serde_json::to_string(self).unwrap_or_else(|_| r#"{"v":1,"ok":false}"#.into());
        s.push('\n');
        s
    }
}

/// Event yang dikirim ke koneksi yang sudah `subscribe`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "event", rename_all = "snake_case")]
pub enum Event {
    /// Tombol di tampilan expanded ditekan.
    Action { id: String, button: String },
    /// Pengguna mengetuk konten aktivitas (judul/ikon) saat island terbuka.
    Tap { id: String },
    /// Pengguna menyembunyikan aktivitas (geser pil).
    Hidden { id: String },
    /// Aktivitas berakhir: `ended` (klien), `ttl` (kedaluwarsa), `replaced`, `disabled`.
    Ended { id: String, reason: String },
}

impl Event {
    pub fn to_line(&self) -> String {
        let mut value = serde_json::to_value(self).unwrap_or_default();
        if let Some(map) = value.as_object_mut() {
            map.insert("v".into(), PROTOCOL.into());
        }
        let mut s = value.to_string();
        s.push('\n');
        s
    }
}

/// Urai satu baris dari klien. `req` dikembalikan juga saat gagal (bila bisa dibaca).
pub fn parse_line(line: &str) -> Result<Envelope, (Option<Value>, ApiError)> {
    if line.len() > MAX_LINE {
        return Err((
            None,
            ApiError::new(ErrorCode::Limit, format!("pesan lebih dari {MAX_LINE} byte")),
        ));
    }
    let value: Value = serde_json::from_str(line).map_err(|e| {
        (
            None,
            ApiError::new(ErrorCode::Parse, format!("JSON tidak valid: {e}")),
        )
    })?;
    let req = value.get("req").cloned();
    let v = value.get("v").and_then(Value::as_u64).unwrap_or(PROTOCOL as u64);
    if v != PROTOCOL as u64 {
        return Err((
            req,
            ApiError::new(
                ErrorCode::Version,
                format!("versi {v} tidak didukung; server memakai {PROTOCOL}"),
            ),
        ));
    }
    serde_json::from_value::<Envelope>(value)
        .map_err(|e| (req, ApiError::new(ErrorCode::Parse, e.to_string())))
}

/// Rate limiter token bucket (per koneksi).
#[derive(Clone, Debug)]
pub struct RateLimiter {
    tokens: f64,
    last: f64,
}

impl RateLimiter {
    pub fn new(now: f64) -> Self {
        Self {
            tokens: RATE_BURST,
            last: now,
        }
    }

    /// `true` jika pesan boleh diproses.
    pub fn allow(&mut self, now: f64) -> bool {
        self.tokens = (self.tokens + (now - self.last).max(0.0) * RATE_PER_SEC).min(RATE_BURST);
        self.last = now;
        if self.tokens >= 1.0 {
            self.tokens -= 1.0;
            true
        } else {
            false
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_start_with_req_and_default_version() {
        let line = r##"{"req":7,"op":"activity.start","id":"build-42","priority":"high","tint":"#34C759",
            "compact":{"leading":{"icon":"download"},"trailing":{"text":"62%"}},
            "expanded":{"center":{"text":"Build proyek"},"bottom":{"progress":0.62,"buttons":[{"id":"stop","label":"Stop"}]}}}"##;
        let env = parse_line(line).unwrap();
        assert_eq!(env.v, 1);
        assert_eq!(env.req, Some(Value::from(7)));
        let Request::Start(spec) = env.request else {
            panic!()
        };
        let a = spec.validate_start().unwrap();
        assert_eq!(a.id, "build-42");
        assert_eq!(a.priority, Priority::High);
        assert_eq!(a.tint, Some(Rgb(0x34, 0xC7, 0x59)));
        assert_eq!(a.compact_trailing.text.as_deref(), Some("62%"));
        assert_eq!(a.progress, Some(0.62));
        assert_eq!(
            a.buttons,
            vec![Button {
                id: "stop".into(),
                label: "Stop".into()
            }]
        );
    }

    #[test]
    fn errors_keep_req_and_code() {
        let (req, e) = parse_line(r#"{"v":2,"req":"a","op":"hello"}"#).unwrap_err();
        assert_eq!(req, Some(Value::from("a")));
        assert_eq!(e.code, ErrorCode::Version);
        assert_eq!(parse_line("nope").unwrap_err().1.code, ErrorCode::Parse);
        assert_eq!(
            parse_line(r#"{"op":"terbang"}"#).unwrap_err().1.code,
            ErrorCode::Parse
        );
        let big = format!(r#"{{"op":"hello","x":"{}"}}"#, "a".repeat(MAX_LINE));
        assert_eq!(parse_line(&big).unwrap_err().1.code, ErrorCode::Limit);
    }

    #[test]
    fn responses_and_events_serialize() {
        let r = Response::err(Some(Value::from(1)), ApiError::new(ErrorCode::NotFound, "x"));
        assert_eq!(
            r.to_line(),
            "{\"v\":1,\"req\":1,\"ok\":false,\"error\":{\"code\":\"not_found\",\"message\":\"x\"}}\n"
        );
        let e = Event::Action {
            id: "b".into(),
            button: "stop".into(),
        };
        let back: Value = serde_json::from_str(&e.to_line()).unwrap();
        assert_eq!(back["event"], "action");
        assert_eq!(back["v"], 1);
        assert_eq!(back["button"], "stop");
    }

    #[test]
    fn rate_limit_burst_then_refill() {
        let mut r = RateLimiter::new(0.0);
        let allowed = (0..100).filter(|_| r.allow(0.0)).count();
        assert_eq!(allowed, RATE_BURST as usize);
        assert!(!r.allow(0.0));
        assert!(r.allow(0.1), "isi ulang 3 token setelah 0,1 dtk");
    }

    #[test]
    fn garbage_never_panics() {
        // Fuzz sederhana: potongan & mutasi pesan valid tidak boleh membuat panic.
        let base = r##"{"v":1,"op":"activity.start","id":"x","tint":"#fff","compact":{"leading":{"image":"aGVsbG8=","progress":2}},"expanded":{"bottom":{"buttons":[{"id":"a","label":"b"}]}}}"##;
        let bytes = base.as_bytes();
        let mut seed = 0x2545F4914F6CDD1Du64;
        for i in 0..4000 {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            let mut b = bytes[..(seed as usize % bytes.len()).max(1)].to_vec();
            if i % 2 == 0 {
                let pos = (seed >> 8) as usize % b.len();
                b[pos] = (seed >> 16) as u8;
            }
            if let Ok(text) = std::str::from_utf8(&b)
                && let Ok(env) = parse_line(text)
            {
                match env.request {
                    Request::Start(s) => drop(s.validate_start()),
                    Request::Update(s) => drop(s.validate_patch()),
                    Request::Alert(a) => drop(a.validate()),
                    _ => {}
                }
            }
        }
    }

    #[test]
    fn pipe_name_per_user() {
        assert_eq!(pipe_name("Budi"), r"\\.\pipe\dynamic-island-Budi");
        assert_eq!(pipe_name(r"a\b"), r"\\.\pipe\dynamic-island-a_b");
    }
}
