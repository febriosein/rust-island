//! Pengecekan versi baru di thread latar — hanya pemberitahuan, tanpa unduh atau pasang.
//!
//! - Paling sering sekali sehari: waktu cek terakhir disimpan di
//!   `%LOCALAPPDATA%\DynamicIsland\update-check.txt` (tetap berlaku setelah island / PC restart).
//! - `GET https://api.github.com/repos/febriosein/rust-island/releases/latest` lewat WinHTTP
//!   (bawaan Windows, ikut proxy sistem). Tanpa autentikasi, cookie, atau kredensial Windows;
//!   User-Agent generik "DynamicIsland" tanpa versi.
//! - Setiap jawaban HTTP (termasuk 403/404/5xx) dicatat sebagai cek hari itu. Hanya kegagalan
//!   jaringan (offline, DNS, timeout) yang dicoba lagi lebih cepat, karena permintaannya tidak
//!   sampai ke GitHub.
//! - Logika versi & jadwal (Rust murni, teruji) ada di `island_core::update`.

use std::path::PathBuf;
use std::sync::mpsc::{self, RecvTimeoutError};
use std::time::{Duration, Instant};

use anyhow::{Result, bail};
use island_core::update;

/// Jeda setelah island mulai sebelum cek pertama: saat masuk Windows jaringan sering belum siap,
/// dan startup tidak perlu bersaing dengan permintaan jaringan.
const STARTUP_DELAY: Duration = Duration::from_secs(90);
/// Coba lagi setelah kegagalan jaringan (permintaan tidak sampai ke GitHub).
const RETRY_AFTER: u64 = 60 * 60;
/// Bangun paling lama selang ini untuk menilai ulang jadwal terhadap jam dinding (setelah sleep /
/// hibernate, jam monoton tidak bisa diandalkan).
const MAX_SLEEP: Duration = Duration::from_secs(60 * 60);
/// Batas ukuran jawaban (JSON release ±10–50 KB).
const MAX_BODY: usize = 2 * 1024 * 1024;
const TIMEOUT_MS: i32 = 15_000;

/// Versi yang lebih baru daripada yang sedang berjalan.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Release {
    /// Mis. "1.0.0" (tanpa awalan "v").
    pub version: String,
    /// Halaman release di GitHub.
    pub url: String,
}

/// Thread pengecek. Dibuang (drop) → thread berhenti pada bangun berikutnya.
pub struct UpdateChecker {
    tx: mpsc::Sender<bool>,
}

impl UpdateChecker {
    /// `enabled` = `general.check_updates`; `on_found` dipanggil dari thread latar.
    pub fn spawn(enabled: bool, on_found: impl Fn(Release) + Send + 'static) -> Self {
        let (tx, rx) = mpsc::channel();
        let spawned = std::thread::Builder::new()
            .name("update-check".into())
            .spawn(move || run(rx, enabled, on_found));
        if let Err(e) = spawned {
            eprintln!("[update] thread tidak bisa dibuat: {e}");
        }
        Self { tx }
    }

    /// Sakelar config berubah (hot reload / Settings).
    pub fn set_enabled(&self, on: bool) {
        let _ = self.tx.send(on);
    }
}

fn run(rx: mpsc::Receiver<bool>, mut enabled: bool, on_found: impl Fn(Release)) {
    let started = Instant::now();
    // Detik Unix sebelum cek boleh dicoba lagi setelah kegagalan jaringan.
    let mut retry_at = 0u64;
    loop {
        let wait = enabled.then(|| {
            let now = unix_secs();
            let due = update::due_in(load_last_check(), now).max(retry_at.saturating_sub(now));
            Duration::from_secs(due).max(STARTUP_DELAY.saturating_sub(started.elapsed()))
        });
        let message = match wait {
            Some(d) if d.is_zero() => {
                let now = unix_secs();
                match fetch_latest() {
                    Ok((status, body)) => {
                        save_last_check(now);
                        retry_at = 0;
                        match evaluate(status, &body, env!("CARGO_PKG_VERSION")) {
                            Some(release) => {
                                println!("[update] versi baru {} tersedia", release.version);
                                on_found(release);
                            }
                            None if status != 200 => eprintln!("[update] GitHub menjawab HTTP {status}"),
                            None => {}
                        }
                    }
                    Err(e) => {
                        eprintln!("[update] cek gagal, dicoba lagi dalam 1 jam: {e:#}");
                        retry_at = now + RETRY_AFTER;
                    }
                }
                continue;
            }
            Some(d) => rx.recv_timeout(d.min(MAX_SLEEP)),
            // Dimatikan: tidur sampai sakelar berubah.
            None => rx.recv().map_err(|_| RecvTimeoutError::Disconnected),
        };
        match message {
            Ok(on) => enabled = on,
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return,
        }
    }
}

/// Jawaban GitHub → versi baru, bila `tag_name` lebih baru daripada `current`.
pub fn evaluate(status: u32, body: &str, current: &str) -> Option<Release> {
    if status != 200 {
        return None;
    }
    let json: serde_json::Value = serde_json::from_str(body).ok()?;
    if json.get("draft").and_then(|v| v.as_bool()) == Some(true)
        || json.get("prerelease").and_then(|v| v.as_bool()) == Some(true)
    {
        return None;
    }
    let tag = json.get("tag_name")?.as_str()?;
    let version = update::newer_version(tag, current)?;
    Some(Release {
        version: version.to_string(),
        url: update::release_page(tag),
    })
}

fn state_path() -> Option<PathBuf> {
    let base = std::env::var_os("LOCALAPPDATA")?;
    Some(PathBuf::from(base).join("DynamicIsland").join("update-check.txt"))
}

fn load_last_check() -> Option<u64> {
    update::decode_last_check(&std::fs::read_to_string(state_path()?).ok()?)
}

fn save_last_check(unix: u64) {
    let Some(path) = state_path() else { return };
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let tmp = path.with_extension("tmp");
    if std::fs::write(&tmp, update::encode_last_check(unix)).is_ok() {
        let _ = std::fs::rename(&tmp, &path);
    }
}

fn unix_secs() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

/// Handle WinHTTP yang ditutup saat drop.
struct Handle(*mut core::ffi::c_void);

impl Handle {
    fn new(h: *mut core::ffi::c_void) -> Result<Self> {
        if h.is_null() {
            return Err(windows::core::Error::from_thread().into());
        }
        Ok(Self(h))
    }
}

impl Drop for Handle {
    fn drop(&mut self) {
        unsafe {
            let _ = windows::Win32::Networking::WinHttp::WinHttpCloseHandle(self.0);
        }
    }
}

/// GET release terbaru → (kode status HTTP, isi). `Err` hanya bila tidak ada jawaban HTTP.
fn fetch_latest() -> Result<(u32, String)> {
    use windows::Win32::Networking::WinHttp::*;
    use windows::core::{HSTRING, PCWSTR};

    let agent = HSTRING::from(update::USER_AGENT);
    let host = HSTRING::from(update::API_HOST);
    let path = HSTRING::from(update::API_PATH);
    let accept = HSTRING::from("application/vnd.github+json");
    let accept_types = [PCWSTR(accept.as_ptr()), PCWSTR::null()];
    unsafe {
        // Proxy otomatis (WPAD / pengaturan proxy Windows), Windows 8.1+.
        let session = Handle::new(WinHttpOpen(
            &agent,
            WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
            PCWSTR::null(),
            PCWSTR::null(),
            0,
        ))?;
        WinHttpSetTimeouts(session.0, TIMEOUT_MS, TIMEOUT_MS, TIMEOUT_MS, TIMEOUT_MS)?;
        let connect = Handle::new(WinHttpConnect(session.0, &host, INTERNET_DEFAULT_HTTPS_PORT, 0))?;
        let request = Handle::new(WinHttpOpenRequest(
            connect.0,
            &HSTRING::from("GET"),
            &path,
            PCWSTR::null(),
            PCWSTR::null(),
            accept_types.as_ptr(),
            WINHTTP_FLAG_SECURE,
        ))?;
        // Tanpa identitas: tidak ada cookie, dan kredensial Windows tidak pernah dikirim otomatis.
        WinHttpSetOption(
            Some(request.0),
            WINHTTP_OPTION_DISABLE_FEATURE,
            Some(&WINHTTP_DISABLE_COOKIES.to_ne_bytes()),
        )?;
        WinHttpSetOption(
            Some(request.0),
            WINHTTP_OPTION_AUTOLOGON_POLICY,
            Some(&WINHTTP_AUTOLOGON_SECURITY_LEVEL_HIGH.to_ne_bytes()),
        )?;
        WinHttpSendRequest(request.0, None, None, 0, 0, 0)?;
        WinHttpReceiveResponse(request.0, std::ptr::null_mut())?;

        let mut status = 0u32;
        let mut len = size_of::<u32>() as u32;
        WinHttpQueryHeaders(
            request.0,
            WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
            PCWSTR::null(),
            Some(&mut status as *mut u32 as *mut _),
            &mut len,
            std::ptr::null_mut(),
        )?;

        let mut body = Vec::new();
        loop {
            let mut available = 0u32;
            WinHttpQueryDataAvailable(request.0, &mut available)?;
            if available == 0 {
                break;
            }
            let start = body.len();
            if start + available as usize > MAX_BODY {
                bail!("jawaban terlalu besar");
            }
            body.resize(start + available as usize, 0);
            let mut read = 0u32;
            WinHttpReadData(request.0, body[start..].as_mut_ptr().cast(), available, &mut read)?;
            body.truncate(start + read as usize);
            if read == 0 {
                break;
            }
        }
        Ok((status, String::from_utf8_lossy(&body).into_owned()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RELEASE: &str = r#"{
        "url": "https://api.github.com/repos/febriosein/rust-island/releases/1",
        "html_url": "https://github.com/febriosein/rust-island/releases/tag/v1.0.0",
        "tag_name": "v1.0.0",
        "name": "Dynamic Island 1.0.0",
        "draft": false,
        "prerelease": false,
        "assets": []
    }"#;

    #[test]
    fn newer_release_is_reported() {
        assert_eq!(
            evaluate(200, RELEASE, "0.9.0"),
            Some(Release {
                version: "1.0.0".into(),
                url: "https://github.com/febriosein/rust-island/releases/tag/v1.0.0".into(),
            })
        );
    }

    #[test]
    fn same_older_or_odd_answers_are_ignored() {
        assert_eq!(evaluate(200, RELEASE, "1.0.0"), None, "sudah terbaru");
        assert_eq!(evaluate(200, RELEASE, "1.1.0"), None, "build lokal lebih baru");
        assert_eq!(evaluate(404, r#"{"message":"Not Found"}"#, "0.9.0"), None);
        assert_eq!(evaluate(403, RELEASE, "0.9.0"), None, "rate limit");
        assert_eq!(evaluate(200, "<html>", "0.9.0"), None);
        assert_eq!(evaluate(200, r#"{"tag_name": 5}"#, "0.9.0"), None);
        assert_eq!(evaluate(200, r#"{"tag_name": "nightly"}"#, "0.9.0"), None);
        let pre = RELEASE.replace(r#""prerelease": false"#, r#""prerelease": true"#);
        assert_eq!(
            evaluate(200, &pre, "0.9.0"),
            None,
            "prerelease tidak diberitahukan"
        );
    }

    #[test]
    fn odd_tags_never_open_an_odd_url() {
        let body = r#"{"tag_name": "v2.0.0+../../x"}"#;
        let r = evaluate(200, body, "0.9.0").unwrap();
        assert_eq!(r.version, "2.0.0");
        assert_eq!(r.url, "https://github.com/febriosein/rust-island/releases/latest");
    }

    /// Permintaan sungguhan ke GitHub (tidak dijalankan otomatis):
    /// `cargo test -p island-app update::tests::live -- --ignored --nocapture`
    #[test]
    #[ignore = "butuh internet"]
    fn live_github_request() {
        let (status, body) = fetch_latest().expect("jawaban HTTP");
        println!("HTTP {status}, {} byte", body.len());
        assert!(matches!(status, 200 | 403 | 404), "status {status}");
        if status == 200 {
            let json: serde_json::Value = serde_json::from_str(&body).unwrap();
            let tag = json["tag_name"].as_str().unwrap();
            println!("tag_name = {tag}");
            assert!(update::Version::parse(tag).is_some());
        }
    }
}
