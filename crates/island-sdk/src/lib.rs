//! Klien Rust untuk API Dynamic Island (named pipe, protokol `island-ipc` v1).
//!
//! ```no_run
//! use island_sdk::{ActivityBuilder, Client};
//!
//! let mut island = Client::connect()?;
//! island.start(
//!     ActivityBuilder::new("build")
//!         .icon("download")
//!         .title("Build proyek")
//!         .progress(0.3)
//!         .trailing_text("30%")
//!         .button("stop", "Hentikan")
//!         .build(),
//! )?;
//! island.subscribe()?;
//! while let Ok(event) = island.next_event() {
//!     println!("{event:?}");
//! }
//! # Ok::<(), island_sdk::Error>(())
//! ```

use std::collections::VecDeque;
use std::fs::File;
use std::io::{BufRead, BufReader, Write};
use std::time::Duration;

pub use island_ipc::{
    ActivitySpec, AlertSpec, ApiError, BottomSpec, ButtonSpec, CenterSpec, CompactSpec, ErrorCode, Event,
    ExpandedSpec, ICONS, Priority, Request, SlotSpec,
};
use serde_json::Value;

#[derive(Debug)]
pub enum Error {
    /// Island tidak berjalan / pipe tidak bisa dibuka / koneksi putus.
    Io(std::io::Error),
    /// Island menolak permintaan.
    Api(ApiError),
    /// Jawaban tidak bisa dibaca.
    Protocol(String),
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Error::Io(e) => write!(f, "tidak bisa terhubung ke island: {e}"),
            Error::Api(e) => write!(f, "{e}"),
            Error::Protocol(e) => write!(f, "jawaban island tidak valid: {e}"),
        }
    }
}

impl std::error::Error for Error {}

impl From<std::io::Error> for Error {
    fn from(e: std::io::Error) -> Self {
        Error::Io(e)
    }
}

pub type Result<T> = std::result::Result<T, Error>;

/// Koneksi ke island.
pub struct Client {
    writer: File,
    reader: BufReader<File>,
    next_req: u64,
    events: VecDeque<Event>,
}

impl Client {
    /// Hubungkan ke island milik user saat ini (`%USERNAME%`).
    pub fn connect() -> Result<Self> {
        let user = std::env::var("USERNAME").unwrap_or_else(|_| "user".into());
        Self::connect_to(&island_ipc::pipe_name(&user))
    }

    pub fn connect_to(pipe: &str) -> Result<Self> {
        // ERROR_PIPE_BUSY (231): instance berikutnya sedang disiapkan server; coba lagi sebentar.
        let mut last = None;
        for _ in 0..20 {
            match std::fs::OpenOptions::new().read(true).write(true).open(pipe) {
                Ok(file) => {
                    let reader = BufReader::new(file.try_clone()?);
                    return Ok(Self {
                        writer: file,
                        reader,
                        next_req: 1,
                        events: VecDeque::new(),
                    });
                }
                Err(e) if e.raw_os_error() == Some(231) => {
                    last = Some(e);
                    std::thread::sleep(Duration::from_millis(50));
                }
                Err(e) => return Err(e.into()),
            }
        }
        Err(last.map_or_else(|| Error::Protocol("pipe sibuk".into()), Error::Io))
    }

    fn read_value(&mut self) -> Result<Value> {
        let mut line = String::new();
        if self.reader.read_line(&mut line)? == 0 {
            return Err(Error::Io(std::io::ErrorKind::UnexpectedEof.into()));
        }
        serde_json::from_str(&line).map_err(|e| Error::Protocol(e.to_string()))
    }

    /// Kirim satu permintaan dan tunggu jawabannya (event yang datang di antaranya disimpan).
    pub fn request(&mut self, request: Request) -> Result<Option<Value>> {
        let req = self.next_req;
        self.next_req += 1;
        let mut value = serde_json::to_value(&request).map_err(|e| Error::Protocol(e.to_string()))?;
        if let Some(map) = value.as_object_mut() {
            map.insert("v".into(), island_ipc::PROTOCOL.into());
            map.insert("req".into(), req.into());
        }
        self.send_line(&value.to_string())?;
        loop {
            let value = self.read_value()?;
            if value.get("event").is_some() {
                if let Ok(e) = serde_json::from_value(value) {
                    self.events.push_back(e);
                }
                continue;
            }
            let response: island_ipc::Response =
                serde_json::from_value(value).map_err(|e| Error::Protocol(e.to_string()))?;
            if response.req.as_ref().is_some_and(|r| r.as_u64() != Some(req)) {
                continue; // jawaban lama
            }
            return match (response.ok, response.error) {
                (true, _) => Ok(response.result),
                (false, Some(e)) => Err(Error::Api(e)),
                (false, None) => Err(Error::Protocol("ok=false tanpa error".into())),
            };
        }
    }

    /// Kirim baris JSON mentah (untuk `islandctl send`).
    pub fn send_line(&mut self, line: &str) -> Result<()> {
        self.writer.write_all(line.trim_end().as_bytes())?;
        self.writer.write_all(b"\n")?;
        self.writer.flush()?;
        Ok(())
    }

    /// Baca satu baris jawaban apa adanya.
    pub fn read_raw(&mut self) -> Result<Value> {
        self.read_value()
    }

    pub fn hello(&mut self) -> Result<Value> {
        Ok(self.request(Request::Hello)?.unwrap_or_default())
    }

    pub fn start(&mut self, activity: ActivitySpec) -> Result<()> {
        self.request(Request::Start(activity)).map(drop)
    }

    pub fn update(&mut self, patch: ActivitySpec) -> Result<()> {
        self.request(Request::Update(patch)).map(drop)
    }

    pub fn end(&mut self, id: &str, dismiss_after: f64) -> Result<()> {
        self.request(Request::End {
            id: id.into(),
            dismiss_after,
        })
        .map(drop)
    }

    pub fn alert(&mut self, alert: AlertSpec) -> Result<()> {
        self.request(Request::Alert(alert)).map(drop)
    }

    pub fn list(&mut self) -> Result<Vec<String>> {
        let v = self.request(Request::List)?.unwrap_or_default();
        Ok(v["ids"]
            .as_array()
            .map(|a| a.iter().filter_map(|s| s.as_str().map(String::from)).collect())
            .unwrap_or_default())
    }

    /// Mulai menerima event (tombol, ketuk, disembunyikan, berakhir).
    pub fn subscribe(&mut self) -> Result<()> {
        self.request(Request::Subscribe).map(drop)
    }

    /// Tunggu event berikutnya (setelah [`subscribe`](Self::subscribe)).
    pub fn next_event(&mut self) -> Result<Event> {
        if let Some(e) = self.events.pop_front() {
            return Ok(e);
        }
        loop {
            let value = self.read_value()?;
            if value.get("event").is_some() {
                return serde_json::from_value(value).map_err(|e| Error::Protocol(e.to_string()));
            }
        }
    }
}

/// Pembuat [`ActivitySpec`] yang ringkas. Hanya bagian yang diisi yang dikirim, sehingga hasilnya
/// juga cocok untuk `update` (perubahan sebagian).
#[derive(Clone, Debug, Default)]
pub struct ActivityBuilder {
    spec: ActivitySpec,
}

impl ActivityBuilder {
    pub fn new(id: impl Into<String>) -> Self {
        Self {
            spec: ActivitySpec {
                id: id.into(),
                ..Default::default()
            },
        }
    }

    fn compact(&mut self) -> &mut CompactSpec {
        self.spec.compact.get_or_insert_with(Default::default)
    }

    fn expanded(&mut self) -> &mut ExpandedSpec {
        self.spec.expanded.get_or_insert_with(Default::default)
    }

    fn bottom(&mut self) -> &mut BottomSpec {
        self.expanded().bottom.get_or_insert_with(Default::default)
    }

    fn center(&mut self) -> &mut CenterSpec {
        self.expanded().center.get_or_insert_with(Default::default)
    }

    /// Ikon bawaan di kiri pil compact dan di kiri tampilan expanded.
    pub fn icon(mut self, name: &str) -> Self {
        let slot = SlotSpec {
            icon: Some(name.into()),
            ..Default::default()
        };
        self.compact().leading = Some(slot.clone());
        self.expanded().leading = Some(slot);
        self
    }

    /// Gambar PNG/JPEG (byte mentah) sebagai ganti ikon.
    pub fn image(mut self, png_or_jpeg: &[u8]) -> Self {
        let slot = SlotSpec {
            image: Some(encode_base64(png_or_jpeg)),
            ..Default::default()
        };
        self.compact().leading = Some(slot.clone());
        self.expanded().leading = Some(slot);
        self
    }

    pub fn title(mut self, text: &str) -> Self {
        self.center().text = Some(text.into());
        self
    }

    pub fn subtitle(mut self, text: &str) -> Self {
        self.center().subtitle = Some(text.into());
        self
    }

    /// Teks di kanan pil compact (mis. "62%", "3 mnt").
    pub fn trailing_text(mut self, text: &str) -> Self {
        let slot = SlotSpec {
            text: Some(text.into()),
            ..Default::default()
        };
        self.compact().trailing = Some(slot.clone());
        self.expanded().trailing = Some(slot);
        self
    }

    /// Progress 0..1: bar di tampilan expanded, dan cincin di pil compact bila belum ada teks kanan.
    pub fn progress(mut self, value: f32) -> Self {
        self.bottom().progress = Some(value);
        if self
            .spec
            .compact
            .as_ref()
            .and_then(|c| c.trailing.as_ref())
            .is_none()
        {
            self.compact().trailing = Some(SlotSpec {
                progress: Some(value),
                ..Default::default()
            });
        }
        self
    }

    pub fn bottom_text(mut self, text: &str) -> Self {
        self.bottom().text = Some(text.into());
        self
    }

    pub fn button(mut self, id: &str, label: &str) -> Self {
        self.bottom()
            .buttons
            .get_or_insert_with(Vec::new)
            .push(ButtonSpec {
                id: id.into(),
                label: label.into(),
            });
        self
    }

    pub fn tint(mut self, hex: &str) -> Self {
        self.spec.tint = Some(hex.into());
        self
    }

    pub fn priority(mut self, p: Priority) -> Self {
        self.spec.priority = Some(p);
        self
    }

    pub fn ttl(mut self, seconds: f64) -> Self {
        self.spec.ttl = Some(seconds);
        self
    }

    pub fn build(self) -> ActivitySpec {
        self.spec
    }
}

/// Encoder base64 standar (dengan padding).
pub fn encode_base64(data: &[u8]) -> String {
    const ABC: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(data.len().div_ceil(3) * 4);
    for chunk in data.chunks(3) {
        let b = [chunk[0], *chunk.get(1).unwrap_or(&0), *chunk.get(2).unwrap_or(&0)];
        let n = (b[0] as u32) << 16 | (b[1] as u32) << 8 | b[2] as u32;
        for i in 0..4 {
            if i <= chunk.len() {
                out.push(ABC[(n >> (18 - 6 * i) & 63) as usize] as char);
            } else {
                out.push('=');
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base64_roundtrip() {
        for data in [&b""[..], b"f", b"fo", b"foo", b"foobar", &[0, 255, 128, 7, 9]] {
            assert_eq!(island_ipc::decode_base64(&encode_base64(data)).unwrap(), data);
        }
        assert_eq!(encode_base64(b"fo"), "Zm8=");
    }

    #[test]
    fn builder_produces_valid_activity_and_partial_update() {
        let spec = ActivityBuilder::new("dl")
            .icon("download")
            .title("Unduh")
            .progress(0.4)
            .button("stop", "Stop")
            .tint("#0a84ff")
            .build();
        let a = spec.validate_start().unwrap();
        assert_eq!(a.compact_trailing.progress, Some(0.4), "cincin bila tanpa teks");
        assert_eq!(a.leading.icon, Some("download"));
        let patch = ActivityBuilder::new("dl").progress(0.9).build();
        assert!(
            patch.compact.as_ref().unwrap().leading.is_none(),
            "update hanya bagian yang diisi"
        );
        let mut merged = spec.clone();
        merged.merge(patch);
        assert_eq!(merged.validate_start().unwrap().progress, Some(0.9));
    }
}
