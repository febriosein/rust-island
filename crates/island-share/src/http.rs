//! HTTP/1.1 secukupnya untuk mengunduh file: GET, HEAD, dan melanjutkan unduhan (Range).

use std::io::{self, Read, Write};
use std::net::TcpStream;
use std::time::{Duration, Instant};

/// Kepala permintaan browser HP jauh di bawah ini.
const MAX_HEAD: usize = 16 * 1024;
const HEAD_DEADLINE: Duration = Duration::from_secs(10);

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Request {
    pub method: String,
    /// Tanpa query.
    pub path: String,
    pub range: Option<String>,
    pub if_range: Option<String>,
    pub language: Option<String>,
}

impl Request {
    pub fn parse(head: &str) -> Option<Self> {
        let mut lines = head.split("\r\n");
        let mut first = lines.next()?.split(' ');
        let (method, target, version) = (first.next()?, first.next()?, first.next()?);
        if first.next().is_some() || !version.starts_with("HTTP/1.") || !target.starts_with('/') {
            return None;
        }
        let mut r = Self {
            method: method.into(),
            path: target.split(['?', '#']).next()?.into(),
            ..Default::default()
        };
        for line in lines.take_while(|l| !l.is_empty()) {
            let (name, value) = line.split_once(':')?;
            let slot = match name.to_ascii_lowercase().as_str() {
                "range" => &mut r.range,
                "if-range" => &mut r.if_range,
                "accept-language" => &mut r.language,
                _ => continue,
            };
            *slot = Some(value.trim().into());
        }
        Some(r)
    }

    /// Bagian file yang diminta. `Err` = di luar file (416).
    pub fn slice(&self, len: u64, etag: &str) -> Result<Slice, ()> {
        let whole = Slice {
            start: 0,
            len,
            partial: false,
        };
        let Some(range) = &self.range else {
            return Ok(whole);
        };
        // File berubah sejak unduhan pertama → kirim ulang seluruhnya.
        if self.if_range.as_deref().is_some_and(|t| t != etag) {
            return Ok(whole);
        }
        // Beberapa rentang sekaligus atau bentuk lain boleh diabaikan (RFC 9110 §14.2).
        let Some((from, to)) = range.strip_prefix("bytes=").and_then(|r| r.split_once('-')) else {
            return Ok(whole);
        };
        let number = |s: &str| s.trim().parse::<u64>().ok();
        let (start, end) = match (number(from), number(to)) {
            (Some(a), Some(b)) if a <= b => (a, b.saturating_add(1).min(len)),
            (Some(a), None) if to.trim().is_empty() => (a, len),
            (None, Some(n)) if from.trim().is_empty() => (len.saturating_sub(n), len),
            _ => return Ok(whole),
        };
        if start >= end {
            return Err(());
        }
        Ok(Slice {
            start,
            len: end - start,
            partial: true,
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Slice {
    pub start: u64,
    pub len: u64,
    pub partial: bool,
}

/// Baca kepala permintaan. `None` = bukan HTTP yang kita layani, terlalu besar, atau terlalu lama.
pub fn read_request(stream: &mut TcpStream) -> io::Result<Option<Request>> {
    let deadline = Instant::now() + HEAD_DEADLINE;
    let mut head = Vec::with_capacity(1024);
    let mut chunk = [0u8; 2048];
    loop {
        let left = deadline.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return Ok(None);
        }
        stream.set_read_timeout(Some(left.max(Duration::from_millis(1))))?;
        let n = stream.read(&mut chunk)?;
        if n == 0 {
            return Ok(None);
        }
        let from = head.len().saturating_sub(3);
        head.extend_from_slice(&chunk[..n]);
        if let Some(i) = head[from..].windows(4).position(|w| w == b"\r\n\r\n") {
            return Ok(Request::parse(&String::from_utf8_lossy(&head[..from + i + 4])));
        }
        if head.len() > MAX_HEAD {
            return Ok(None);
        }
    }
}

/// Persen-encoding untuk satu potong path / `filename*` (RFC 5987).
pub fn percent(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for b in text.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'.' | b'_' | b'~') {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

/// Selalu "unduh", tidak pernah dibuka di dalam browser; nama asli lewat `filename*`.
fn disposition(name: &str) -> String {
    let plain: String = name
        .chars()
        .map(|c| match c {
            '"' | '\\' | '%' => '_',
            c if c.is_ascii_graphic() || c == ' ' => c,
            _ => '_',
        })
        .collect();
    format!(
        "attachment; filename=\"{plain}\"; filename*=UTF-8''{}",
        percent(name)
    )
}

/// Jenis yang bisa dilihat dulu di HP; sisanya cukup sebagai file biasa.
pub fn mime(name: &str) -> &'static str {
    let ext = name.rsplit_once('.').map_or("", |(_, e)| e).to_ascii_lowercase();
    match ext.as_str() {
        "pdf" => "application/pdf",
        "zip" => "application/zip",
        "jpg" | "jpeg" => "image/jpeg",
        "png" => "image/png",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "heic" => "image/heic",
        "mp4" | "m4v" => "video/mp4",
        "mov" => "video/quicktime",
        "mp3" => "audio/mpeg",
        "m4a" => "audio/mp4",
        "wav" => "audio/wav",
        "docx" => "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
        "xlsx" => "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
        "pptx" => "application/vnd.openxmlformats-officedocument.presentationml.presentation",
        _ => "application/octet-stream",
    }
}

fn head(status: &str, kind: &str, len: u64, extra: &str) -> String {
    format!(
        "HTTP/1.1 {status}\r\nContent-Type: {kind}\r\nContent-Length: {len}\r\nConnection: close\r\n\
         Cache-Control: no-store\r\nX-Content-Type-Options: nosniff\r\nReferrer-Policy: no-referrer\r\n\
         {extra}\r\n"
    )
}

/// Kepala jawaban untuk sebuah file. `etag` kosong = tidak bisa dilanjutkan (ZIP dibuat langsung).
pub fn file_head(name: &str, total: u64, slice: Slice, etag: &str) -> String {
    let mut extra = format!("Content-Disposition: {}\r\n", disposition(name));
    if etag.is_empty() {
        extra.push_str("Accept-Ranges: none\r\n");
    } else {
        extra.push_str(&format!("Accept-Ranges: bytes\r\nETag: {etag}\r\n"));
    }
    let status = if slice.partial {
        let last = slice.start + slice.len - 1;
        extra.push_str(&format!(
            "Content-Range: bytes {}-{last}/{total}\r\n",
            slice.start
        ));
        "206 Partial Content"
    } else {
        "200 OK"
    };
    head(status, mime(name), slice.len, &extra)
}

pub fn html(out: &mut impl Write, body: &str, nonce: &str, with_body: bool) -> io::Result<()> {
    let policy = format!(
        "Content-Security-Policy: default-src 'none'; style-src 'nonce-{nonce}'; script-src 'nonce-{nonce}'; \
         base-uri 'none'; form-action 'none'; frame-ancestors 'none'\r\n"
    );
    out.write_all(head("200 OK", "text/html; charset=utf-8", body.len() as u64, &policy).as_bytes())?;
    if with_body {
        out.write_all(body.as_bytes())?;
    }
    Ok(())
}

pub fn error(out: &mut impl Write, status: &str, extra: &str) -> io::Result<()> {
    out.write_all(head(status, "text/plain; charset=utf-8", status.len() as u64, extra).as_bytes())?;
    out.write_all(status.as_bytes())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn request(range: &str, if_range: Option<&str>) -> Request {
        Request {
            range: Some(range.into()),
            if_range: if_range.map(Into::into),
            ..Default::default()
        }
    }

    #[test]
    fn parses_what_a_phone_sends() {
        let r = Request::parse(
            "GET /tok/0/a%20b.pdf?x=1 HTTP/1.1\r\nHost: 10.0.0.2:5\r\nrange:  bytes=5-\r\n\
             Accept-Language: id-ID,id;q=0.9\r\n\r\n",
        )
        .unwrap();
        assert_eq!((r.method.as_str(), r.path.as_str()), ("GET", "/tok/0/a%20b.pdf"));
        assert_eq!(r.range.as_deref(), Some("bytes=5-"));
        assert_eq!(r.language.as_deref(), Some("id-ID,id;q=0.9"));
        for bad in [
            "",
            "GET /\r\n\r\n",
            "GET http://lain/ HTTP/1.1\r\n\r\n",
            "GET / x HTTP/1.1\r\n\r\n",
            "GET / HTTP/2\r\n\r\n",
            "GET / HTTP/1.1\r\ntanpa titik dua\r\n\r\n",
        ] {
            assert_eq!(Request::parse(bad), None, "{bad:?}");
        }
    }

    #[test]
    fn ranges() {
        let part = |start, len| {
            Ok(Slice {
                start,
                len,
                partial: true,
            })
        };
        let whole = Ok(Slice {
            start: 0,
            len: 100,
            partial: false,
        });
        assert_eq!(Request::default().slice(100, "e"), whole);
        assert_eq!(request("bytes=0-1", None).slice(100, "e"), part(0, 2));
        assert_eq!(request("bytes=40-", None).slice(100, "e"), part(40, 60));
        assert_eq!(request("bytes=90-500", None).slice(100, "e"), part(90, 10));
        assert_eq!(request("bytes=-10", None).slice(100, "e"), part(90, 10));
        assert_eq!(request("bytes=40-", Some("e")).slice(100, "e"), part(40, 60));
        assert_eq!(request("bytes=40-", Some("lama")).slice(100, "e"), whole);
        for odd in ["bytes=5-2", "bytes=a-b", "bytes=0-1,4-5", "baris=1-2", "bytes=-"] {
            assert_eq!(request(odd, None).slice(100, "e"), whole, "{odd}");
        }
        assert_eq!(request("bytes=100-", None).slice(100, "e"), Err(()));
        assert_eq!(request("bytes=0-", None).slice(0, "e"), Err(()));
        let huge = format!("bytes=0-{}", u64::MAX);
        assert_eq!(request(&huge, None).slice(100, "e"), part(0, 100));
    }

    #[test]
    fn names_cannot_break_out_of_the_header() {
        let d = disposition("a\"\r\nSet-Cookie: x\\é.pdf");
        assert!(!d.contains('\r') && !d.contains('\n'));
        assert!(
            d.starts_with("attachment; filename=\"a___Set-Cookie: x__.pdf\";"),
            "{d}"
        );
        assert!(
            d.ends_with("filename*=UTF-8''a%22%0D%0ASet-Cookie%3A%20x%5C%C3%A9.pdf"),
            "{d}"
        );
        // Halaman web yang dibagikan tidak pernah dijalankan sebagai halaman.
        assert_eq!(mime("x.HTML"), "application/octet-stream");
        assert_eq!(mime("x.svg"), "application/octet-stream");
        assert_eq!(mime("FOTO.JPG"), "image/jpeg");
    }
}
