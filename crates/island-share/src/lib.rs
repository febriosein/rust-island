//! Kirim file ke HP di jaringan yang sama, tanpa internet, akun, atau aplikasi tambahan di HP.
//!
//! [`Session::start`] membuka server HTTP kecil di alamat Wi-Fi laptop dan memberi alamatnya sebagai
//! QR. Alamat itu memuat teks acak 96 bit; tanpa itu server hanya menjawab 404. Yang bisa diunduh
//! hanya file yang disebut saat sesi dibuat. Server berhenti begitu [`Session`] dibuang, saat semua
//! file sudah terkirim (setelah jeda singkat), atau saat lama tidak dipakai.

mod http;
mod net;
mod page;
mod qr;
mod zip;

use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::net::{Ipv4Addr, Shutdown, SocketAddr, TcpListener, TcpStream};
use std::os::windows::fs::MetadataExt;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx};
use windows::Win32::System::Power::{ES_SYSTEM_REQUIRED, SetThreadExecutionState};

pub use net::Network;
pub use page::{Lang, format_size};
pub use qr::Qr;

/// Huruf acak di alamat (6 bit per huruf).
const TOKEN_LEN: usize = 16;
/// Browser HP membuka beberapa koneksi; lebih dari ini ditolak.
const MAX_CONNECTIONS: usize = 16;
/// Browser menahan data selagi menunggu pemilik HP mengetuk "Unduh".
const WRITE_TIMEOUT: Duration = Duration::from_secs(300);
/// Menunggu HP menutup koneksi sebagai tanda semuanya sudah diterima.
const CLOSE_WAIT: Duration = Duration::from_secs(3);
const ACCEPT_POLL: Duration = Duration::from_millis(40);
/// Jarak pemeriksaan firewall dan jaringan.
const ENVIRONMENT_POLL: Duration = Duration::from_secs(3);
/// Kabar kemajuan ke UI paling sering tiap ini.
const PROGRESS_EVERY: Duration = Duration::from_millis(100);

#[derive(Clone, Copy, Debug)]
pub struct Options {
    /// Hanya terima koneksi dari PC ini (pengembangan & test: tidak memicu Windows Firewall).
    pub loopback: bool,
    /// Ada perangkat yang tersambung ke hotspot seluler laptop ini.
    pub hotspot_first: bool,
    /// Bahasa halaman bila browser HP tidak menyebutkannya.
    pub lang: Lang,
    /// Berhenti bila selama ini tidak ada yang mengunduh.
    pub idle: Duration,
    /// Tetap melayani selama ini setelah semua terkirim: browser bisa meminta ulang file kecil
    /// sesudah pemilik HP mengetuk "Unduh".
    pub linger: Duration,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            loopback: false,
            hotspot_first: false,
            lang: Lang::Id,
            idle: Duration::from_secs(10 * 60),
            linger: Duration::from_secs(60),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Link {
    pub url: String,
    pub qr: Qr,
    pub network: Network,
    /// Ukuran semua file (folder = ZIP-nya).
    pub size: u64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Problem {
    /// Laptop tidak tersambung ke Wi-Fi atau kabel.
    NoNetwork,
    /// File sudah tidak ada, folder kosong, atau tidak boleh dibaca.
    Unreadable,
    /// Folder lebih dari 4 GB.
    TooBig,
    Other,
}

/// Keadaan sesi sekarang.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Status {
    /// HP sudah membuka alamatnya.
    pub opened: bool,
    /// Windows Firewall menolak koneksi masuk ke island.
    pub blocked: bool,
    /// (byte terkirim, total) dari unduhan yang sedang berjalan.
    pub sending: Option<(u64, u64)>,
    /// File yang sudah utuh terkirim, dari `items`.
    pub delivered: usize,
    pub items: usize,
}

impl Status {
    pub fn complete(&self) -> bool {
        self.items > 0 && self.delivered == self.items && self.sending.is_none()
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Event {
    Ready(Link),
    Status(Status),
    /// Sesi gagal atau terputus; server sudah berhenti.
    Failed(Problem),
    /// Berhenti sendiri: semua terkirim, atau terlalu lama tidak dipakai.
    Ended,
}

type Notify = Arc<dyn Fn(Event) + Send + Sync>;

// ------------------------------------------------------------------ sesi

/// Server yang sedang berjalan; membuangnya menghentikan server dan unduhan yang berjalan.
pub struct Session {
    stop: Arc<Stop>,
}

impl Session {
    /// Kembali seketika; semua pekerjaan (termasuk membaca isi folder) di thread sendiri.
    pub fn start(
        paths: Vec<PathBuf>,
        options: Options,
        notify: impl Fn(Event) + Send + Sync + 'static,
    ) -> Self {
        let stop = Arc::new(Stop::default());
        let notify: Notify = Arc::new(notify);
        let session = Self { stop: stop.clone() };
        let spawned = std::thread::Builder::new().name("share".into()).spawn({
            let notify = notify.clone();
            move || {
                let end = match serve(paths, options, &notify, &stop) {
                    Ok(()) => Event::Ended,
                    Err(problem) => Event::Failed(problem),
                };
                let stopped = stop.requested();
                stop.now();
                if !stopped {
                    notify(end);
                }
            }
        });
        if spawned.is_err() {
            notify(Event::Failed(Problem::Other));
        }
        session
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        self.stop.now();
    }
}

#[derive(Default)]
struct Stop {
    flag: AtomicBool,
    open: Mutex<Vec<(u64, TcpStream)>>,
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

impl Stop {
    fn requested(&self) -> bool {
        self.flag.load(Ordering::Acquire)
    }

    fn now(&self) {
        self.flag.store(true, Ordering::Release);
        for (_, s) in lock(&self.open).drain(..) {
            let _ = s.shutdown(Shutdown::Both);
        }
    }

    /// Catat koneksi agar bisa diputus. `false` = penuh atau sesi sudah berhenti.
    fn admit(&self, id: u64, stream: &TcpStream) -> bool {
        let mut open = lock(&self.open);
        if self.requested() || open.len() >= MAX_CONNECTIONS {
            return false;
        }
        match stream.try_clone() {
            Ok(s) => open.push((id, s)),
            Err(_) => return false,
        }
        true
    }

    fn release(&self, id: u64) {
        lock(&self.open).retain(|(i, _)| *i != id);
    }

    fn connections(&self) -> usize {
        lock(&self.open).len()
    }
}

// ------------------------------------------------------------------ isi yang dibagikan

enum Source {
    File(PathBuf),
    /// Folder dikirim sebagai ZIP.
    Folder(Vec<zip::Entry>),
}

struct Item {
    name: String,
    size: u64,
    source: Source,
}

impl From<zip::Problem> for Problem {
    fn from(p: zip::Problem) -> Self {
        match p {
            zip::Problem::TooBig => Self::TooBig,
            zip::Problem::Unreadable => Self::Unreadable,
        }
    }
}

struct Content {
    items: Vec<Item>,
    /// Semua file dalam satu ZIP dan ukurannya, bila lebih dari satu dan tidak melebihi batas ZIP.
    all: Option<(Vec<zip::Entry>, u64)>,
}

/// "foto.jpg" yang kedua menjadi "foto (2).jpg".
fn unique(name: &str, taken: &[String]) -> String {
    let same = |n: &str| taken.iter().any(|t| t.eq_ignore_ascii_case(n));
    if !same(name) {
        return name.to_string();
    }
    let (stem, ext) = match name.rsplit_once('.') {
        Some((s, e)) if !s.is_empty() => (s, format!(".{e}")),
        _ => (name, String::new()),
    };
    (2..)
        .map(|n| format!("{stem} ({n}){ext}"))
        .find(|n| !same(n))
        .unwrap_or_default()
}

impl Content {
    fn read(paths: &[PathBuf]) -> Result<Self, Problem> {
        let mut items = Vec::new();
        let mut names = Vec::new();
        for path in paths {
            let meta = std::fs::metadata(path).map_err(|_| Problem::Unreadable)?;
            let name = path.file_name().map_or_else(
                || path.to_string_lossy().replace([':', '\\', '/'], ""), // akar drive
                |n| n.to_string_lossy().into_owned(),
            );
            let name = unique(&name, &names);
            names.push(name.clone());
            items.push(if meta.is_dir() {
                let mut entries = Vec::new();
                zip::collect(path, &name, &mut entries)?;
                Item {
                    size: zip::size(&entries)?,
                    name: format!("{name}.zip"),
                    source: Source::Folder(entries),
                }
            } else {
                Item {
                    name,
                    size: meta.len(),
                    source: Source::File(path.clone()),
                }
            });
        }
        if items.is_empty() {
            return Err(Problem::Unreadable);
        }
        let all = if items.len() > 1 {
            Self::everything(paths, &names)
        } else {
            None
        };
        Ok(Self { items, all })
    }

    fn everything(paths: &[PathBuf], names: &[String]) -> Option<(Vec<zip::Entry>, u64)> {
        let mut entries = Vec::new();
        for (path, name) in paths.iter().zip(names) {
            zip::collect(path, name, &mut entries).ok()?;
        }
        let size = zip::size(&entries).ok()?;
        Some((entries, size))
    }
}

// ------------------------------------------------------------------ kemajuan

struct Board {
    status: Status,
    delivered: Vec<bool>,
    /// (koneksi, terkirim, total) unduhan yang sedang berjalan.
    active: Vec<(u64, u64, u64)>,
    last_use: Instant,
    /// Kabar terakhir ke UI dan waktunya.
    told: Option<Status>,
    told_at: Option<Instant>,
}

struct Shared {
    content: Content,
    token: String,
    lang: Lang,
    stop: Arc<Stop>,
    notify: Notify,
    board: Mutex<Board>,
}

impl Shared {
    /// Ada pemakaian: ubah papan lalu kabari UI. Kemajuan biasa (`steady`) dijarangkan.
    fn update(&self, steady: bool, change: impl FnOnce(&mut Board)) {
        let mut b = lock(&self.board);
        change(&mut b);
        b.last_use = Instant::now();
        self.tell(&mut b, steady);
    }

    /// Koneksi selesai. Bila unduhannya belum tuntas, unduhan itu batal.
    fn cut_short(&self, id: u64) {
        if lock(&self.board).active.iter().any(|a| a.0 == id) {
            self.update(false, |b| b.active.retain(|a| a.0 != id));
        }
    }

    /// Hasil pemeriksaan firewall; bukan pemakaian, jadi batas waktu diam tidak diperpanjang.
    fn set_blocked(&self, blocked: bool) {
        let mut b = lock(&self.board);
        b.status.blocked = blocked && !b.status.opened;
        self.tell(&mut b, false);
    }

    fn tell(&self, b: &mut Board, steady: bool) {
        let sum = b.active.iter().fold((0, 0), |s, a| (s.0 + a.1, s.1 + a.2));
        b.status.sending = (!b.active.is_empty()).then_some(sum);
        b.status.delivered = b.delivered.iter().filter(|d| **d).count();
        let now = Instant::now();
        let recent = b.told_at.is_some_and(|t| now - t < PROGRESS_EVERY);
        if b.told == Some(b.status) || (steady && recent) {
            return;
        }
        b.told = Some(b.status);
        b.told_at = Some(now);
        // Dikirim selagi terkunci agar urutannya sampai ke UI sesuai kejadian.
        if !self.stop.requested() {
            (self.notify)(Event::Status(b.status));
        }
    }
}

/// Aliran ke HP yang menghitung byte dan berhenti saat sesi dihentikan.
struct Counted<'a> {
    stream: &'a mut TcpStream,
    shared: &'a Shared,
    id: u64,
}

impl Write for Counted<'_> {
    fn write(&mut self, data: &[u8]) -> io::Result<usize> {
        if self.shared.stop.requested() {
            return Err(io::ErrorKind::ConnectionAborted.into());
        }
        let n = self.stream.write(data)?;
        self.shared.update(true, |b| {
            if let Some(a) = b.active.iter_mut().find(|a| a.0 == self.id) {
                a.1 += n as u64;
            }
        });
        Ok(n)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.stream.flush()
    }
}

// ------------------------------------------------------------------ server

fn serve(paths: Vec<PathBuf>, options: Options, notify: &Notify, stop: &Arc<Stop>) -> Result<(), Problem> {
    let other = |e: &dyn std::fmt::Display| {
        eprintln!("[bagikan] {e}");
        Problem::Other
    };
    // Untuk membaca status firewall; tidak masalah bila gagal.
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
    }
    let content = Content::read(&paths)?;
    let (ip, network) = if options.loopback {
        (Ipv4Addr::LOCALHOST, Network::Loopback)
    } else {
        let list = net::adapters().map_err(|e| other(&e))?;
        let a = net::choose(&list, options.hotspot_first).ok_or(Problem::NoNetwork)?;
        (a.ip, a.network)
    };
    // Terikat ke satu alamat itu saja, bukan ke semua kartu jaringan.
    let listener = TcpListener::bind(SocketAddr::from((ip, 0))).map_err(|e| other(&e))?;
    listener.set_nonblocking(true).map_err(|e| other(&e))?;
    let port = listener.local_addr().map_err(|e| other(&e))?.port();
    let token = net::random_text(TOKEN_LEN).map_err(|e| other(&e))?;
    let url = format!("http://{ip}:{port}/{token}");
    let link = Link {
        qr: Qr::new(&url).ok_or(Problem::Other)?,
        url,
        network,
        size: content.items.iter().map(|i| i.size).sum(),
    };
    let items = content.items.len();
    let shared = Arc::new(Shared {
        content,
        token,
        lang: options.lang,
        stop: stop.clone(),
        notify: notify.clone(),
        board: Mutex::new(Board {
            status: Status {
                items,
                ..Default::default()
            },
            delivered: vec![false; items],
            active: Vec::new(),
            last_use: Instant::now(),
            told: None,
            told_at: None,
        }),
    });
    if stop.requested() {
        return Ok(());
    }
    notify(Event::Ready(link));

    let mut next_id = 0u64;
    let mut next_check = Instant::now();
    let mut missing = 0;
    while !stop.requested() {
        match listener.accept() {
            Ok((stream, _)) => {
                next_id += 1;
                let id = next_id;
                if stop.admit(id, &stream) {
                    let shared = shared.clone();
                    let spawned = std::thread::Builder::new()
                        .name("share-conn".into())
                        .spawn(move || {
                            // Koneksi yang putus di tengah jalan adalah hal biasa (HP batal, pindah app).
                            let _ = answer(stream, id, &shared);
                            shared.stop.release(id);
                            shared.cut_short(id);
                        });
                    if spawned.is_err() {
                        stop.release(id);
                    }
                }
                continue;
            }
            Err(e) if e.kind() == io::ErrorKind::WouldBlock => {}
            // Mis. koneksi dibatalkan HP sebelum sempat diterima.
            Err(_) => {}
        }
        std::thread::sleep(ACCEPT_POLL);
        let now = Instant::now();
        {
            let b = lock(&shared.board);
            let limit = if b.status.complete() {
                options.linger
            } else {
                options.idle
            };
            if stop.connections() == 0 && now - b.last_use >= limit {
                return Ok(());
            }
        }
        if now < next_check {
            continue;
        }
        next_check = now + ENVIRONMENT_POLL;
        // File besar butuh beberapa menit; laptop tidak boleh tertidur di tengah jalan.
        if !lock(&shared.board).active.is_empty() {
            unsafe {
                SetThreadExecutionState(ES_SYSTEM_REQUIRED);
            }
        }
        if options.loopback {
            continue;
        }
        // Laptop pindah Wi-Fi: alamat di QR tidak berlaku lagi. Dua kali agar kedipan sesaat lewat.
        let here = net::adapters().map_or(true, |list| list.iter().any(|a| a.ip == ip));
        missing = if here { 0 } else { missing + 1 };
        if missing >= 2 {
            return Err(Problem::NoNetwork);
        }
        if !lock(&shared.board).status.opened {
            shared.set_blocked(net::inbound_allowed() == Some(false));
        }
    }
    Ok(())
}

fn answer(mut stream: TcpStream, id: u64, shared: &Shared) -> io::Result<()> {
    // Soket hasil accept mewarisi mode non-blocking di Windows.
    stream.set_nonblocking(false)?;
    stream.set_write_timeout(Some(WRITE_TIMEOUT))?;
    let _ = stream.set_nodelay(true);
    let Some(request) = http::read_request(&mut stream)? else {
        http::error(&mut stream, "400 Bad Request", "")?;
        return finish(&mut stream).map(|_| ());
    };
    let done = respond(&mut stream, id, &request, shared)?;
    if finish(&mut stream)? && !done.is_empty() {
        shared.update(false, |b| {
            b.active.retain(|a| a.0 != id);
            for i in done {
                b.delivered[i] = true;
            }
        });
    }
    Ok(())
}

/// Tutup sisi kita, lalu tunggu HP menutup sisinya: tanda semua byte sudah diterima. `false` = HP
/// memutus koneksi. Sisa permintaan yang belum terbaca dibuang agar jawaban kita tidak ikut hilang.
fn finish(stream: &mut TcpStream) -> io::Result<bool> {
    stream.shutdown(Shutdown::Write)?;
    let deadline = Instant::now() + CLOSE_WAIT;
    loop {
        let left = deadline.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return Ok(true);
        }
        stream.set_read_timeout(Some(left.max(Duration::from_millis(1))))?;
        match stream.read(&mut [0u8; 4096]) {
            Ok(0) => return Ok(true),
            Ok(_) => {}
            Err(e) if matches!(e.kind(), io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut) => {
                return Ok(true);
            }
            Err(_) => return Ok(false),
        }
    }
}

/// Perbandingan yang lamanya tidak bergantung pada letak huruf yang salah.
fn same_token(a: &str, b: &str) -> bool {
    a.len() == b.len() && a.bytes().zip(b.bytes()).fold(0, |acc, (x, y)| acc | (x ^ y)) == 0
}

/// Kirim jawabannya; hasilnya nomor file yang ikut terkirim utuh.
fn respond(
    stream: &mut TcpStream,
    id: u64,
    request: &http::Request,
    shared: &Shared,
) -> io::Result<Vec<usize>> {
    let nothing = Ok(Vec::new());
    let get = match request.method.as_str() {
        "GET" => true,
        "HEAD" => false,
        _ => {
            http::error(stream, "405 Method Not Allowed", "Allow: GET, HEAD\r\n")?;
            return nothing;
        }
    };
    let mut parts = request.path[1..].splitn(3, '/');
    let token = parts.next().unwrap_or("");
    let (what, name) = (parts.next().unwrap_or(""), parts.next());
    if !same_token(token, &shared.token) {
        http::error(stream, "404 Not Found", "")?;
        return nothing;
    }
    let content = &shared.content;
    let open = |b: &mut Board| {
        b.status.opened = true;
        b.status.blocked = false;
    };
    if what.is_empty() && name.is_none() {
        if get {
            shared.update(false, open);
        }
        let rows: Vec<page::Row> = content
            .items
            .iter()
            .map(|i| page::Row {
                name: &i.name,
                size: i.size,
            })
            .collect();
        let nonce = net::random_text(TOKEN_LEN).map_err(io::Error::other)?;
        let lang = Lang::from_header(request.language.as_deref(), shared.lang);
        let all = content.all.as_ref().map(|(_, size)| *size);
        http::html(
            stream,
            &page::render(token, &rows, all, lang, &nonce),
            &nonce,
            get,
        )?;
        return nothing;
    }

    // Nama di alamat hanya hiasan; file dipilih lewat nomornya, jadi tidak ada path dari luar.
    let index = what.parse::<usize>().ok().filter(|i| *i < content.items.len());
    let whole = |len| http::Slice {
        start: 0,
        len,
        partial: false,
    };
    let start = |sent, total| {
        shared.update(false, |b| {
            open(b);
            b.active.push((id, sent, total));
        })
    };
    let send_zip = |stream: &mut TcpStream, name: &str, entries: &[zip::Entry], size, done: Vec<usize>| {
        stream.write_all(http::file_head(name, size, whole(size), "").as_bytes())?;
        if !get {
            return Ok(Vec::new());
        }
        start(0, size);
        zip::write(entries, &mut Counted { stream, shared, id })?;
        Ok(done)
    };
    match (index.map(|i| (i, &content.items[i])), &content.all) {
        (None, Some((entries, size))) if what == "zip" => send_zip(
            stream,
            page::ALL_NAME,
            entries,
            *size,
            (0..content.items.len()).collect(),
        ),
        (Some((i, item)), _) => match &item.source {
            Source::Folder(entries) => send_zip(stream, &item.name, entries, item.size, vec![i]),
            Source::File(path) => {
                let Ok(mut file) = File::open(path) else {
                    http::error(stream, "404 Not Found", "")?;
                    return nothing;
                };
                let meta = file.metadata()?;
                let len = meta.len();
                let etag = format!("\"{len:x}-{:x}\"", meta.last_write_time());
                let Ok(slice) = request.slice(len, &etag) else {
                    let range = format!("Content-Range: bytes */{len}\r\n");
                    http::error(stream, "416 Range Not Satisfiable", &range)?;
                    return nothing;
                };
                stream.write_all(http::file_head(&item.name, len, slice, &etag).as_bytes())?;
                if !get {
                    return nothing;
                }
                start(slice.start, len);
                file.seek(SeekFrom::Start(slice.start))?;
                zip::copy_exact(&mut file, &mut Counted { stream, shared, id }, slice.len)?;
                // Potongan yang tidak sampai ujung file belum berarti file itu diterima.
                let whole = slice.start + slice.len == len;
                Ok(if whole { vec![i] } else { Vec::new() })
            }
        },
        _ => {
            http::error(stream, "404 Not Found", "")?;
            nothing
        }
    }
}

#[cfg(test)]
mod tests;
