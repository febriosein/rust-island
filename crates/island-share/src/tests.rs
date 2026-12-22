//! Server sungguhan di 127.0.0.1 dengan klien HTTP sederhana.

use std::io::{Read, Write};
use std::path::Path;
use std::sync::mpsc::{Receiver, channel};

use super::*;

const WAIT: Duration = Duration::from_secs(10);

struct Files(PathBuf);

impl Files {
    fn new(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("island-share-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        Self(dir)
    }

    fn write(&self, name: &str, data: &[u8]) -> PathBuf {
        let path = self.0.join(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, data).unwrap();
        path
    }
}

impl Drop for Files {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn start(paths: Vec<PathBuf>, change: impl FnOnce(&mut Options)) -> (Session, Receiver<Event>) {
    let mut options = Options {
        loopback: true,
        ..Default::default()
    };
    change(&mut options);
    let (tx, rx) = channel();
    let tx = Mutex::new(tx);
    let session = Session::start(paths, options, move |e| {
        let _ = lock(&tx).send(e);
    });
    (session, rx)
}

fn ready(rx: &Receiver<Event>) -> Link {
    match rx.recv_timeout(WAIT).unwrap() {
        Event::Ready(link) => link,
        e => panic!("bukan Ready: {e:?}"),
    }
}

fn wait_for(rx: &Receiver<Event>, what: &str, ok: impl Fn(&Event) -> bool) -> Event {
    let end = Instant::now() + WAIT;
    while let Ok(e) = rx.recv_timeout(end.saturating_duration_since(Instant::now())) {
        if ok(&e) {
            return e;
        }
    }
    panic!("tidak pernah: {what}");
}

/// (alamat, token) dari URL di QR.
fn split(url: &str) -> (String, String) {
    let (host, token) = url.strip_prefix("http://").unwrap().split_once('/').unwrap();
    (host.into(), token.into())
}

struct Reply {
    head: String,
    body: Vec<u8>,
}

impl Reply {
    fn status(&self) -> u32 {
        self.head.split(' ').nth(1).unwrap().parse().unwrap()
    }

    fn header(&self, name: &str) -> Option<&str> {
        self.head.lines().find_map(|l| {
            let (n, v) = l.split_once(": ")?;
            n.eq_ignore_ascii_case(name).then_some(v)
        })
    }
}

fn ask(host: &str, raw: &str) -> Reply {
    let mut s = TcpStream::connect(host).unwrap();
    s.write_all(raw.as_bytes()).unwrap();
    let mut data = Vec::new();
    s.read_to_end(&mut data).unwrap();
    let cut = data
        .windows(4)
        .position(|w| w == b"\r\n\r\n")
        .expect("kepala jawaban")
        + 4;
    let reply = Reply {
        head: String::from_utf8(data[..cut].to_vec()).unwrap(),
        body: data[cut..].to_vec(),
    };
    if !raw.starts_with("HEAD") {
        assert_eq!(
            reply.header("content-length").unwrap(),
            reply.body.len().to_string()
        );
    }
    reply
}

fn get(host: &str, path: &str) -> Reply {
    ask(host, &format!("GET {path} HTTP/1.1\r\nHost: {host}\r\n\r\n"))
}

fn sample(len: usize) -> Vec<u8> {
    (0..len as u32)
        .map(|i| (i.wrapping_mul(2_654_435_761) >> 13) as u8)
        .collect()
}

/// Ekstrak dengan `tar.exe` bawaan Windows (libarchive): pembaca ZIP yang bukan buatan kita.
fn unzip(zip: &[u8], into: &Path) {
    std::fs::create_dir_all(into).unwrap();
    let file = into.with_extension("zip");
    std::fs::write(&file, zip).unwrap();
    let tar = Path::new(&std::env::var_os("SystemRoot").unwrap()).join("System32/tar.exe");
    let out = std::process::Command::new(tar)
        .arg("-xf")
        .arg(&file)
        .arg("-C")
        .arg(into)
        .output()
        .unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
}

#[test]
fn one_file_goes_from_page_to_phone() {
    let files = Files::new("satu");
    let data = sample(3_000_000);
    let (session, rx) = start(vec![files.write("Laporan Akhir é.pdf", &data)], |_| {});
    let link = ready(&rx);
    assert_eq!(link.size, data.len() as u64);
    assert_eq!(link.network, Network::Loopback);
    assert!(link.url.starts_with("http://127.0.0.1:"));
    let (host, token) = split(&link.url);
    assert_eq!(token.len(), TOKEN_LEN);

    let page = get(&host, &format!("/{token}"));
    assert_eq!(page.status(), 200);
    assert!(
        page.header("content-security-policy")
            .unwrap()
            .contains("default-src 'none'")
    );
    assert_eq!(page.header("cache-control"), Some("no-store"));
    wait_for(
        &rx,
        "dibuka",
        |e| matches!(e, Event::Status(s) if s.opened && s.delivered == 0),
    );
    // Ikuti tautan persis seperti yang tertulis di halaman.
    let html = String::from_utf8(page.body).unwrap();
    let href = html
        .split("id=\"go\" href=\"")
        .nth(1)
        .unwrap()
        .split('"')
        .next()
        .unwrap();
    let file = get(&host, href);
    assert_eq!(file.status(), 200);
    assert!(file.body == data, "isi file sama persis");
    assert_eq!(file.header("content-type"), Some("application/pdf"));
    let disposition = file.header("content-disposition").unwrap();
    assert!(
        disposition.starts_with("attachment;") && disposition.ends_with("''Laporan%20Akhir%20%C3%A9.pdf")
    );

    let done = wait_for(&rx, "terkirim", |e| matches!(e, Event::Status(s) if s.complete()));
    assert!(matches!(done, Event::Status(s) if (s.delivered, s.items) == (1, 1)));
    drop(session);
}

#[test]
fn nothing_without_the_secret_or_outside_the_list() {
    let files = Files::new("rahasia");
    let shared = files.write("boleh.txt", b"boleh");
    files.write("rahasia.txt", b"jangan");
    let (_session, rx) = start(vec![shared], |_| {});
    let (host, token) = split(&ready(&rx).url);
    let mut wrong = token.clone().into_bytes();
    wrong[15] = if wrong[15] == b'A' { b'B' } else { b'A' };
    let wrong = String::from_utf8(wrong).unwrap();
    for path in [
        "/".to_string(),
        "/favicon.ico".into(),
        format!("/{wrong}"),
        format!("/{wrong}/0/boleh.txt"),
        format!("/{}/0/boleh.txt", &token[..15]),
        format!("/{token}/1/rahasia.txt"),
        format!("/{token}/-1/x"),
        format!("/{token}/rahasia.txt"),
        format!("/{token}/../rahasia.txt"),
        format!("/{token}/..%5Crahasia.txt"),
        format!("/{token}/zip/Island.zip"), // hanya ada bila filenya lebih dari satu
    ] {
        let r = get(&host, &path);
        assert_eq!(r.status(), 404, "{path}");
        assert!(!r.body.windows(6).any(|w| w == b"jangan"));
    }
    // Nama di alamat tidak menentukan apa pun: tetap file nomor 0.
    assert_eq!(
        get(&host, &format!("/{token}/0/../../rahasia.txt")).body,
        b"boleh"
    );
    assert_eq!(
        ask(&host, &format!("POST /{token} HTTP/1.1\r\n\r\n")).status(),
        405
    );
    assert_eq!(ask(&host, "omong kosong\r\n\r\n").status(), 400);
    assert_eq!(
        ask(&host, &format!("GET /{} HTTP/1.1\r\n\r\n", "a".repeat(20_000))).status(),
        400
    );
}

#[test]
fn interrupted_downloads_can_resume() {
    let files = Files::new("lanjut");
    let data = sample(500_000);
    let (_session, rx) = start(vec![files.write("video.mp4", &data)], |_| {});
    let (host, token) = split(&ready(&rx).url);
    let path = format!("/{token}/0/video.mp4");
    let head = ask(&host, &format!("HEAD {path} HTTP/1.1\r\n\r\n"));
    assert_eq!(head.header("content-length"), Some("500000"));
    assert!(head.body.is_empty());
    let etag = head.header("etag").unwrap().to_string();

    let probe = ask(&host, &format!("GET {path} HTTP/1.1\r\nRange: bytes=0-1\r\n\r\n"));
    assert_eq!((probe.status(), probe.body.as_slice()), (206, &data[..2]));
    assert_eq!(probe.header("content-range"), Some("bytes 0-1/500000"));
    let rest = ask(
        &host,
        &format!("GET {path} HTTP/1.1\r\nRange: bytes=200000-\r\nIf-Range: {etag}\r\n\r\n"),
    );
    assert_eq!(rest.status(), 206);
    assert!(rest.body == data[200_000..]);
    let beyond = ask(
        &host,
        &format!("GET {path} HTTP/1.1\r\nRange: bytes=500000-\r\n\r\n"),
    );
    assert_eq!(beyond.status(), 416);

    // Potongan pertama belum "terkirim"; sisanya sampai ujung file baru ya.
    let mut delivered = Vec::new();
    while let Ok(Event::Status(s)) = rx.recv_timeout(Duration::from_millis(500)) {
        delivered.push((s.sending.is_some(), s.delivered));
    }
    assert_eq!(delivered.last(), Some(&(false, 1)), "{delivered:?}");
    assert_eq!(
        delivered.iter().filter(|d| !d.0 && d.1 == 0).count(),
        1,
        "{delivered:?}"
    );
}

#[test]
fn several_files_and_folders_as_one_zip() {
    let files = Files::new("banyak");
    let big = sample(700_000);
    let a = files.write("a/catatan.txt", b"satu");
    let b = files.write("b/catatan.txt", b"dua");
    files.write("Foto Liburan/pantai é.bin", &big);
    files.write("Foto Liburan/hari 2/kosong.txt", b"");
    let folder = files.0.join("Foto Liburan");
    let (_session, rx) = start(vec![a, b, folder], |_| {});
    let link = ready(&rx);
    let (host, token) = split(&link.url);
    let page = String::from_utf8(get(&host, &format!("/{token}")).body).unwrap();
    assert!(page.contains("3 file") && page.contains("Foto Liburan.zip") && page.contains("catatan (2).txt"));
    assert!(
        !page.contains("<script"),
        "beberapa file: pemilik HP yang memilih"
    );

    let zip = get(&host, &format!("/{token}/2/Foto%20Liburan.zip"));
    assert_eq!(zip.header("content-type"), Some("application/zip"));
    let out = files.0.join("hasil-folder");
    unzip(&zip.body, &out);
    assert!(std::fs::read(out.join("Foto Liburan/pantai é.bin")).unwrap() == big);
    assert_eq!(
        std::fs::read(out.join("Foto Liburan/hari 2/kosong.txt")).unwrap(),
        b""
    );
    wait_for(
        &rx,
        "satu dari tiga",
        |e| matches!(e, Event::Status(s) if s.delivered == 1 && s.sending.is_none() && !s.complete()),
    );

    let all = get(&host, &format!("/{token}/zip/Island.zip"));
    let out = files.0.join("hasil-semua");
    unzip(&all.body, &out);
    assert_eq!(std::fs::read(out.join("catatan.txt")).unwrap(), b"satu");
    assert_eq!(std::fs::read(out.join("catatan (2).txt")).unwrap(), b"dua");
    assert!(std::fs::read(out.join("Foto Liburan/pantai é.bin")).unwrap() == big);
    wait_for(
        &rx,
        "semua terkirim",
        |e| matches!(e, Event::Status(s) if s.complete()),
    );
}

#[test]
fn dropping_the_session_cuts_everything_off() {
    let files = Files::new("putus");
    let (session, rx) = start(vec![files.write("besar.bin", &sample(40_000_000))], |_| {});
    let (host, token) = split(&ready(&rx).url);
    // HP yang menahan unduhan (belum mengetuk "Unduh").
    let mut phone = TcpStream::connect(&host).unwrap();
    phone
        .write_all(format!("GET /{token}/0/x HTTP/1.1\r\n\r\n").as_bytes())
        .unwrap();
    let mut first = [0u8; 1000];
    phone.read_exact(&mut first).unwrap();
    wait_for(&rx, "mengirim", |e| {
        matches!(
            e,
            Event::Status(Status {
                sending: Some((_, 40_000_000)),
                ..
            })
        )
    });
    drop(session);
    let mut rest = Vec::new();
    let _ = phone.read_to_end(&mut rest);
    assert!(
        rest.len() < 39_000_000,
        "unduhan terputus, diterima {}",
        rest.len()
    );
    let gone = Instant::now() + WAIT;
    while TcpStream::connect(&host).is_ok() {
        assert!(Instant::now() < gone, "port masih terbuka");
        std::thread::sleep(Duration::from_millis(20));
    }
    // Sesi yang dihentikan pemiliknya tidak melapor lagi.
    std::thread::sleep(Duration::from_millis(200));
    assert!(
        !rx.try_iter()
            .any(|e| matches!(e, Event::Ended | Event::Failed(_)))
    );
}

#[test]
fn a_cancelled_download_is_not_reported_as_sent() {
    let files = Files::new("batal");
    let (_session, rx) = start(vec![files.write("besar.bin", &sample(40_000_000))], |_| {});
    let (host, token) = split(&ready(&rx).url);
    let mut phone = TcpStream::connect(&host).unwrap();
    phone
        .write_all(format!("GET /{token}/0/x HTTP/1.1\r\n\r\n").as_bytes())
        .unwrap();
    phone.read_exact(&mut [0u8; 1000]).unwrap();
    wait_for(
        &rx,
        "mengirim",
        |e| matches!(e, Event::Status(s) if s.sending.is_some()),
    );
    drop(phone);
    let after = wait_for(
        &rx,
        "berhenti",
        |e| matches!(e, Event::Status(s) if s.sending.is_none()),
    );
    assert!(matches!(after, Event::Status(s) if s.delivered == 0), "{after:?}");
}

#[test]
fn stops_by_itself() {
    let files = Files::new("waktu");
    let path = files.write("a.txt", b"isi");
    // Tidak pernah dipakai.
    let (_a, rx) = start(vec![path.clone()], |o| o.idle = Duration::from_millis(200));
    ready(&rx);
    wait_for(&rx, "berakhir", |e| *e == Event::Ended);
    // Semua terkirim: berhenti setelah jeda, bukan menunggu batas diam.
    let (_b, rx) = start(vec![path], |o| o.linger = Duration::from_millis(300));
    let (host, token) = split(&ready(&rx).url);
    assert_eq!(get(&host, &format!("/{token}/0/a.txt")).body, b"isi");
    // Masih bisa diminta ulang selama jeda.
    assert_eq!(get(&host, &format!("/{token}/0/a.txt")).body, b"isi");
    wait_for(&rx, "berakhir", |e| *e == Event::Ended);
}

#[test]
fn problems_are_told_instead_of_a_dead_code() {
    let files = Files::new("masalah");
    let (_s, rx) = start(vec![files.0.join("tidak-ada.pdf")], |_| {});
    assert_eq!(rx.recv_timeout(WAIT).unwrap(), Event::Failed(Problem::Unreadable));
    let (_s, rx) = start(Vec::new(), |_| {});
    assert_eq!(rx.recv_timeout(WAIT).unwrap(), Event::Failed(Problem::Unreadable));
}

#[test]
fn empty_files_and_shrunken_files() {
    let files = Files::new("susut");
    let empty = files.write("kosong.txt", b"");
    let (_session, rx) = start(vec![empty], |_| {});
    let (host, token) = split(&ready(&rx).url);
    let r = get(&host, &format!("/{token}/0/kosong.txt"));
    assert_eq!((r.status(), r.body.len()), (200, 0));
    wait_for(&rx, "terkirim", |e| matches!(e, Event::Status(s) if s.complete()));

    // File di dalam folder menyusut setelah QR dibuat: ZIP-nya gagal, bukan rusak diam-diam.
    let inner = files.write("map/data.bin", &sample(5_000));
    let (_session, rx) = start(vec![files.0.join("map")], |_| {});
    let (host, token) = split(&ready(&rx).url);
    std::fs::write(inner, b"pendek").unwrap();
    let mut s = TcpStream::connect(&host).unwrap();
    s.write_all(format!("GET /{token}/0/map.zip HTTP/1.1\r\n\r\n").as_bytes())
        .unwrap();
    let mut data = Vec::new();
    let _ = s.read_to_end(&mut data);
    assert!(data.len() < 5_000);
    std::thread::sleep(Duration::from_millis(200));
    assert!(
        !rx.try_iter()
            .any(|e| matches!(e, Event::Status(s) if s.complete()))
    );
}

#[test]
fn many_downloads_at_once() {
    let files = Files::new("ramai");
    let data = sample(2_000_000);
    let (_session, rx) = start(vec![files.write("a.bin", &data)], |_| {});
    let (host, token) = split(&ready(&rx).url);
    let path = format!("/{token}/0/a.bin");
    std::thread::scope(|s| {
        for _ in 0..8 {
            s.spawn(|| assert!(get(&host, &path).body == data));
        }
    });
}
