//! Server API eksternal: named pipe `\\.\pipe\dynamic-island-<USERNAME>` (lihat `island-ipc`).
//!
//! - Keamanan: DACL hanya untuk SID user saat ini, `PIPE_REJECT_REMOTE_CLIENTS`, instance
//!   pertama memakai `FILE_FLAG_FIRST_PIPE_INSTANCE` (proses lain tidak bisa "menyerobot" nama
//!   pipe sebelum island). Maksimal 8 koneksi, 512 KB per pesan, 30 pesan/dtk per koneksi.
//! - Satu thread per koneksi dengan overlapped I/O: membaca permintaan sambil bisa menulis event
//!   (`subscribe`) kapan saja.
//! - Pekerjaan berat (validasi, gabung update, decode base64 + gambar WIC) dilakukan di thread
//!   koneksi; UI thread hanya menerima aktivitas yang sudah jadi dan menjawab diterima/ditolak.

use std::collections::{HashMap, VecDeque};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicUsize, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use anyhow::{Result, bail};
use island_core::view::{ExternalView, Glyph, SlotView};
use island_core::{AlertKind, Artwork, Color};
use island_ipc::{
    Activity, ActivitySpec, ApiError, ErrorCode, Event, MAX_ACTIVITIES, MAX_CONNECTIONS, MAX_LINE, PROTOCOL,
    RateLimiter, Request, Response, Rgb, Slot,
};
use serde_json::{Value, json};
use windows::Win32::Foundation::{
    CloseHandle, ERROR_IO_PENDING, ERROR_PIPE_CONNECTED, HANDLE, HLOCAL, LocalFree, WAIT_OBJECT_0,
};
use windows::Win32::Security::Authorization::{
    ConvertSidToStringSidW, ConvertStringSecurityDescriptorToSecurityDescriptorW, SDDL_REVISION_1,
};
use windows::Win32::Security::{
    GetTokenInformation, PSECURITY_DESCRIPTOR, SECURITY_ATTRIBUTES, TOKEN_QUERY, TOKEN_USER, TokenUser,
};
use windows::Win32::Storage::FileSystem::{
    FILE_FLAG_FIRST_PIPE_INSTANCE, FILE_FLAG_OVERLAPPED, PIPE_ACCESS_DUPLEX, ReadFile, WriteFile,
};
use windows::Win32::System::IO::{CancelIoEx, GetOverlappedResult, OVERLAPPED};
use windows::Win32::System::Pipes::{
    ConnectNamedPipe, CreateNamedPipeW, DisconnectNamedPipe, PIPE_READMODE_BYTE, PIPE_REJECT_REMOTE_CLIENTS,
    PIPE_TYPE_BYTE, PIPE_UNLIMITED_INSTANCES, PIPE_WAIT,
};
use windows::Win32::System::Threading::{
    CreateEventW, GetCurrentProcess, INFINITE, OpenProcessToken, SetEvent, WaitForMultipleObjects,
    WaitForSingleObject,
};
use windows::core::{HSTRING, PWSTR};

/// Batas waktu menunggu UI thread menjawab.
const UI_TIMEOUT: Duration = Duration::from_secs(2);

/// Perintah ke UI thread (sudah divalidasi).
pub enum UiCommand {
    /// Mulai/perbarui aktivitas. `images` = gambar yang dipakai view (sudah di-decode).
    Upsert {
        id: String,
        view: Box<ExternalView>,
        buttons: Vec<String>,
        priority: island_ipc::Priority,
        ttl: f64,
        images: Vec<Artwork>,
        reply: Sender<Result<(), ApiError>>,
    },
    End {
        id: String,
        dismiss_after: f64,
        reply: Sender<Result<(), ApiError>>,
    },
    Alert {
        kind: AlertKind,
        duration: f64,
        images: Vec<Artwork>,
        reply: Sender<Result<(), ApiError>>,
    },
}

struct Outbox {
    lines: Mutex<VecDeque<String>>,
    signal: HANDLE,
}

// HANDLE event Win32 aman dipakai lintas thread.
unsafe impl Send for Outbox {}
unsafe impl Sync for Outbox {}

struct Shared {
    /// Spesifikasi terakhir per id (untuk menggabungkan `activity.update`).
    specs: Mutex<HashMap<String, ActivitySpec>>,
    /// Menyerialkan start/update/end agar gabungan update tidak saling menimpa.
    order: Mutex<()>,
    subscribers: Mutex<Vec<(u32, Arc<Outbox>)>>,
    /// Gambar yang sudah di-decode, per hash base64 (update progress tidak decode ulang).
    images: Mutex<HashMap<u64, Artwork>>,
    enabled: AtomicBool,
    connections: AtomicUsize,
    next_conn: AtomicU32,
    to_ui: Mutex<Sender<UiCommand>>,
    wake: Box<dyn Fn() + Send + Sync>,
}

/// Pegangan server di UI thread.
pub struct IpcServer {
    shared: Arc<Shared>,
    pub name: String,
}

impl IpcServer {
    /// Mulai server. `wake` membangunkan UI thread setelah perintah dikirim ke `Receiver`.
    pub fn start(wake: impl Fn() + Send + Sync + 'static) -> Result<(Self, Receiver<UiCommand>)> {
        let user = std::env::var("USERNAME").unwrap_or_else(|_| "user".into());
        let name = island_ipc::pipe_name(&user);
        let (tx, rx) = mpsc::channel();
        let shared = Arc::new(Shared {
            specs: Mutex::new(HashMap::new()),
            order: Mutex::new(()),
            subscribers: Mutex::new(Vec::new()),
            images: Mutex::new(HashMap::new()),
            enabled: AtomicBool::new(true),
            connections: AtomicUsize::new(0),
            next_conn: AtomicU32::new(1),
            to_ui: Mutex::new(tx),
            wake: Box::new(wake),
        });
        let security = Security::current_user()?;
        // Instance pertama dibuat di sini agar kegagalan (nama sudah dipakai) langsung terlihat.
        let first = create_instance(&name, &security, true)?;
        // HANDLE bukan Send; kirim sebagai angka ke thread.
        let first = first.0 as usize;
        let accept = {
            let (shared, name) = (shared.clone(), name.clone());
            move || accept_loop(HANDLE(first as *mut _), name, security, shared)
        };
        std::thread::Builder::new()
            .name("island-ipc".into())
            .spawn(accept)?;
        Ok((Self { shared, name }, rx))
    }

    /// API dimatikan di Settings: permintaan ditolak (koneksi tetap bisa `hello`).
    pub fn set_enabled(&self, on: bool) {
        self.shared.enabled.store(on, Ordering::Relaxed);
    }

    /// Kirim event ke semua koneksi yang `subscribe`.
    pub fn broadcast(&self, event: &Event) {
        let line = event.to_line();
        for (_, out) in self.shared.subscribers.lock().unwrap().iter() {
            out.lines.lock().unwrap().push_back(line.clone());
            unsafe {
                let _ = SetEvent(out.signal);
            }
        }
    }

    /// Aktivitas berakhir dari sisi island (TTL, dimatikan): lupakan spesifikasinya.
    pub fn forget(&self, id: &str) {
        self.shared.specs.lock().unwrap().remove(id);
    }
}

// ------------------------------------------------------------------ keamanan pipe

struct Security {
    descriptor: PSECURITY_DESCRIPTOR,
}

unsafe impl Send for Security {}

impl Security {
    /// DACL: akses penuh hanya untuk user yang menjalankan island.
    fn current_user() -> Result<Self> {
        unsafe {
            let mut token = HANDLE::default();
            OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token)?;
            let mut len = 0u32;
            let _ = GetTokenInformation(token, TokenUser, None, 0, &mut len);
            let mut buf = vec![0u8; len as usize];
            let info = GetTokenInformation(token, TokenUser, Some(buf.as_mut_ptr() as *mut _), len, &mut len);
            let _ = CloseHandle(token);
            info?;
            let user = &*(buf.as_ptr() as *const TOKEN_USER);
            let mut sid = PWSTR::null();
            ConvertSidToStringSidW(user.User.Sid, &mut sid)?;
            let sid_text = sid.to_string()?;
            let _ = LocalFree(Some(HLOCAL(sid.0 as *mut _)));
            let sddl = HSTRING::from(format!("D:P(A;;GA;;;{sid_text})"));
            let mut descriptor = PSECURITY_DESCRIPTOR::default();
            ConvertStringSecurityDescriptorToSecurityDescriptorW(
                &sddl,
                SDDL_REVISION_1,
                &mut descriptor,
                None,
            )?;
            Ok(Self { descriptor })
        }
    }

    fn attributes(&self) -> SECURITY_ATTRIBUTES {
        SECURITY_ATTRIBUTES {
            nLength: size_of::<SECURITY_ATTRIBUTES>() as u32,
            lpSecurityDescriptor: self.descriptor.0,
            bInheritHandle: false.into(),
        }
    }
}

fn create_instance(name: &str, security: &Security, first: bool) -> Result<HANDLE> {
    let mut mode = PIPE_ACCESS_DUPLEX | FILE_FLAG_OVERLAPPED;
    if first {
        mode |= FILE_FLAG_FIRST_PIPE_INSTANCE;
    }
    let sa = security.attributes();
    let pipe = unsafe {
        CreateNamedPipeW(
            &HSTRING::from(name),
            mode,
            PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT | PIPE_REJECT_REMOTE_CLIENTS,
            PIPE_UNLIMITED_INSTANCES,
            64 * 1024,
            64 * 1024,
            0,
            Some(&sa),
        )
    };
    if pipe.is_invalid() {
        bail!(
            "CreateNamedPipeW {name} gagal: {}",
            windows::core::Error::from_thread()
        );
    }
    Ok(pipe)
}

// ------------------------------------------------------------------ koneksi

struct Event32(HANDLE);

impl Event32 {
    fn new(manual: bool) -> Result<Self> {
        Ok(Self(unsafe { CreateEventW(None, manual, false, None)? }))
    }
}

impl Drop for Event32 {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseHandle(self.0);
        }
    }
}

fn accept_loop(mut pipe: HANDLE, name: String, security: Security, shared: Arc<Shared>) {
    let Ok(connected) = Event32::new(true) else { return };
    loop {
        let mut ov = OVERLAPPED {
            hEvent: connected.0,
            ..Default::default()
        };
        let ok = match unsafe { ConnectNamedPipe(pipe, Some(&mut ov)) } {
            Ok(()) => true,
            Err(e) if e.code() == ERROR_PIPE_CONNECTED.to_hresult() => true,
            Err(e) if e.code() == ERROR_IO_PENDING.to_hresult() => unsafe {
                WaitForSingleObject(connected.0, INFINITE);
                let mut n = 0;
                GetOverlappedResult(pipe, &ov, &mut n, false).is_ok()
            },
            Err(_) => false,
        };
        if ok {
            let shared = shared.clone();
            let raw = pipe.0 as usize;
            let _ = std::thread::Builder::new()
                .name("island-ipc-conn".into())
                .spawn(move || serve(HANDLE(raw as *mut _), shared));
        } else {
            unsafe {
                let _ = CloseHandle(pipe);
            }
        }
        pipe = match create_instance(&name, &security, false) {
            Ok(p) => p,
            Err(e) => {
                eprintln!("[api] {e:#}");
                return;
            }
        };
    }
}

fn write_all(pipe: HANDLE, data: &[u8], event: HANDLE) -> bool {
    let mut ov = OVERLAPPED {
        hEvent: event,
        ..Default::default()
    };
    unsafe {
        match WriteFile(pipe, Some(data), None, Some(&mut ov)) {
            Ok(()) => {}
            Err(e) if e.code() == ERROR_IO_PENDING.to_hresult() => {}
            Err(_) => return false,
        }
        let mut n = 0;
        GetOverlappedResult(pipe, &ov, &mut n, true).is_ok() && n as usize == data.len()
    }
}

/// Melayani satu klien sampai pipe ditutup.
fn serve(pipe: HANDLE, shared: Arc<Shared>) {
    let conn = shared.next_conn.fetch_add(1, Ordering::Relaxed);
    let count = shared.connections.fetch_add(1, Ordering::Relaxed) + 1;
    let (Ok(read_ev), Ok(write_ev), Ok(signal)) =
        (Event32::new(true), Event32::new(true), Event32::new(false))
    else {
        return;
    };
    if count > MAX_CONNECTIONS {
        let r = Response::err(
            None,
            ApiError::new(ErrorCode::Limit, format!("maksimal {MAX_CONNECTIONS} koneksi")),
        );
        write_all(pipe, r.to_line().as_bytes(), write_ev.0);
    } else {
        let outbox = Arc::new(Outbox {
            lines: Mutex::new(VecDeque::new()),
            signal: signal.0,
        });
        session(pipe, conn, &shared, &outbox, &read_ev, &write_ev);
        shared.subscribers.lock().unwrap().retain(|(c, _)| *c != conn);
    }
    shared.connections.fetch_sub(1, Ordering::Relaxed);
    unsafe {
        let _ = CancelIoEx(pipe, None);
        let _ = DisconnectNamedPipe(pipe);
        let _ = CloseHandle(pipe);
    }
}

fn session(
    pipe: HANDLE,
    conn: u32,
    shared: &Shared,
    outbox: &Arc<Outbox>,
    read_ev: &Event32,
    write_ev: &Event32,
) {
    let started = Instant::now();
    let mut limiter = RateLimiter::new(0.0);
    let mut buf = vec![0u8; 16 * 1024];
    let mut pending: Vec<u8> = Vec::new();
    loop {
        let mut ov = OVERLAPPED {
            hEvent: read_ev.0,
            ..Default::default()
        };
        unsafe {
            match ReadFile(pipe, Some(&mut buf), None, Some(&mut ov)) {
                Ok(()) => {}
                Err(e) if e.code() == ERROR_IO_PENDING.to_hresult() => {}
                Err(_) => return,
            }
        }
        // Tunggu data masuk, sambil mengirim event yang mengantre.
        loop {
            let r = unsafe { WaitForMultipleObjects(&[read_ev.0, outbox.signal], false, INFINITE) };
            if r.0 == WAIT_OBJECT_0.0 + 1 {
                let lines: Vec<String> = outbox.lines.lock().unwrap().drain(..).collect();
                for line in lines {
                    if !write_all(pipe, line.as_bytes(), write_ev.0) {
                        return;
                    }
                }
                continue;
            }
            break;
        }
        let mut n = 0u32;
        if unsafe { GetOverlappedResult(pipe, &ov, &mut n, false) }.is_err() {
            return;
        }
        pending.extend_from_slice(&buf[..n as usize]);
        while let Some(pos) = pending.iter().position(|b| *b == b'\n') {
            let line: Vec<u8> = pending.drain(..=pos).collect();
            let text = String::from_utf8_lossy(&line);
            let text = text.trim();
            if text.is_empty() {
                continue;
            }
            let now = started.elapsed().as_secs_f64();
            let response = if limiter.allow(now) {
                handle_line(text, conn, shared, outbox)
            } else {
                Response::err(
                    None,
                    ApiError::new(ErrorCode::RateLimited, "terlalu banyak pesan; maks 30/dtk"),
                )
            };
            if !write_all(pipe, response.to_line().as_bytes(), write_ev.0) {
                return;
            }
        }
        if pending.len() > MAX_LINE {
            let r = Response::err(
                None,
                ApiError::new(ErrorCode::Limit, format!("pesan lebih dari {MAX_LINE} byte")),
            );
            write_all(pipe, r.to_line().as_bytes(), write_ev.0);
            return;
        }
    }
}

fn handle_line(line: &str, conn: u32, shared: &Shared, outbox: &Arc<Outbox>) -> Response {
    let envelope = match island_ipc::parse_line(line) {
        Ok(e) => e,
        Err((req, e)) => return Response::err(req, e),
    };
    let req = envelope.req.clone();
    match handle(envelope.request, conn, shared, outbox) {
        Ok(result) => Response::ok(req, result),
        Err(e) => Response::err(req, e),
    }
}

fn handle(
    request: Request,
    conn: u32,
    shared: &Shared,
    outbox: &Arc<Outbox>,
) -> Result<Option<Value>, ApiError> {
    if let Request::Hello = request {
        return Ok(Some(json!({
            "server": "dynamic-island",
            "version": env!("CARGO_PKG_VERSION"),
            "protocol": PROTOCOL,
            "enabled": shared.enabled.load(Ordering::Relaxed),
            "icons": island_ipc::ICONS,
            "limits": {
                "activities": MAX_ACTIVITIES,
                "line_bytes": MAX_LINE,
                "image_bytes": island_ipc::MAX_IMAGE_BYTES,
                "buttons": island_ipc::MAX_BUTTONS,
                "messages_per_sec": island_ipc::RATE_PER_SEC,
            },
        })));
    }
    if !shared.enabled.load(Ordering::Relaxed) {
        return Err(ApiError::new(
            ErrorCode::Disabled,
            "API dimatikan di Settings island",
        ));
    }
    match request {
        Request::Hello => unreachable!(),
        Request::Subscribe => {
            let mut subs = shared.subscribers.lock().unwrap();
            if !subs.iter().any(|(c, _)| *c == conn) {
                subs.push((conn, outbox.clone()));
            }
            Ok(None)
        }
        Request::List => {
            let mut ids: Vec<String> = shared.specs.lock().unwrap().keys().cloned().collect();
            ids.sort();
            Ok(Some(json!({ "ids": ids })))
        }
        Request::Start(spec) => {
            let _order = shared.order.lock().unwrap();
            let activity = spec.validate_start()?;
            upsert(shared, activity)?;
            shared.specs.lock().unwrap().insert(spec.id.clone(), spec);
            Ok(None)
        }
        Request::Update(patch) => {
            let _order = shared.order.lock().unwrap();
            patch.validate_patch()?;
            let mut spec = shared
                .specs
                .lock()
                .unwrap()
                .get(&patch.id)
                .cloned()
                .ok_or_else(|| {
                    ApiError::new(ErrorCode::NotFound, format!("aktivitas {} tidak ada", patch.id))
                })?;
            spec.merge(patch);
            let activity = spec.validate_start()?;
            upsert(shared, activity)?;
            shared.specs.lock().unwrap().insert(spec.id.clone(), spec);
            Ok(None)
        }
        Request::End { id, dismiss_after } => {
            let _order = shared.order.lock().unwrap();
            let (reply, answer) = mpsc::channel();
            let dismiss_after = if dismiss_after.is_finite() {
                dismiss_after.clamp(0.0, 10.0)
            } else {
                0.0
            };
            send(
                shared,
                UiCommand::End {
                    id: id.clone(),
                    dismiss_after,
                    reply,
                },
                answer,
            )?;
            shared.specs.lock().unwrap().remove(&id);
            Ok(None)
        }
        Request::Alert(spec) => {
            let alert = spec.validate()?;
            let mut images = Vec::new();
            let image = alert
                .image
                .as_ref()
                .map(|bytes| image_id(shared, bytes, &mut images))
                .transpose()?;
            let kind = AlertKind::Custom {
                title: alert.title,
                text: alert.text,
                icon: alert.icon.map(glyph),
                image,
                tint: alert.tint.map_or(Color::WHITE, rgb),
            };
            let (reply, answer) = mpsc::channel();
            send(
                shared,
                UiCommand::Alert {
                    kind,
                    duration: alert.duration,
                    images,
                    reply,
                },
                answer,
            )?;
            Ok(None)
        }
    }
}

fn send(shared: &Shared, command: UiCommand, answer: Receiver<Result<(), ApiError>>) -> Result<(), ApiError> {
    shared
        .to_ui
        .lock()
        .unwrap()
        .send(command)
        .map_err(|_| ApiError::new(ErrorCode::Busy, "island sedang berhenti"))?;
    (shared.wake)();
    answer
        .recv_timeout(UI_TIMEOUT)
        .map_err(|_| ApiError::new(ErrorCode::Busy, "island tidak menjawab"))?
}

fn upsert(shared: &Shared, a: Activity) -> Result<(), ApiError> {
    let mut images = Vec::new();
    let tint = a.tint.map_or(Color::new(0.04, 0.52, 1.0, 1.0), rgb);
    let mut slot = |s: &Slot| -> Result<SlotView, ApiError> {
        Ok(SlotView {
            glyph: s.icon.map(glyph),
            image: s
                .image
                .as_ref()
                .map(|b| image_id(shared, b, &mut images))
                .transpose()?,
            text: s.text.clone(),
            ring: s.progress,
            color: s.color.map(rgb),
        })
    };
    let view = ExternalView {
        handle: 0,
        tint,
        compact_leading: slot(&a.compact_leading)?,
        compact_trailing: slot(&a.compact_trailing)?,
        minimal: slot(&a.minimal)?,
        leading: slot(&a.leading)?,
        trailing: slot(&a.trailing)?,
        title: a.title.clone(),
        subtitle: a.subtitle.clone(),
        bottom_text: a.bottom_text.clone(),
        progress: a.progress,
        buttons: a.buttons.iter().map(|b| b.label.clone()).collect(),
    };
    let (reply, answer) = mpsc::channel();
    send(
        shared,
        UiCommand::Upsert {
            id: a.id.clone(),
            view: Box::new(view),
            buttons: a.buttons.iter().map(|b| b.id.clone()).collect(),
            priority: a.priority,
            ttl: a.ttl,
            images,
            reply,
        },
        answer,
    )
}

/// Decode gambar (dengan cache) dan kembalikan id-nya.
fn image_id(shared: &Shared, bytes: &[u8], out: &mut Vec<Artwork>) -> Result<u64, ApiError> {
    let mut h = DefaultHasher::new();
    ("api-image", bytes).hash(&mut h);
    let id = h.finish();
    let cached = shared.images.lock().unwrap().get(&id).cloned();
    let art = match cached {
        Some(a) => a,
        None => {
            let a = island_providers::artwork::decode(bytes, id)
                .map_err(|e| ApiError::new(ErrorCode::Invalid, format!("gambar tidak bisa dibaca: {e}")))?;
            let mut cache = shared.images.lock().unwrap();
            if cache.len() > 32 {
                cache.clear();
            }
            cache.insert(id, a.clone());
            a
        }
    };
    out.push(art);
    Ok(id)
}

fn rgb(c: Rgb) -> Color {
    Color::new(c.0 as f32 / 255.0, c.1 as f32 / 255.0, c.2 as f32 / 255.0, 1.0)
}

/// Nama ikon protokol → glyph island.
pub fn glyph(name: &str) -> Glyph {
    match name {
        "music" => Glyph::Music,
        "play" => Glyph::Play,
        "pause" => Glyph::Pause,
        "next" => Glyph::Next,
        "previous" => Glyph::Previous,
        "stop" => Glyph::Stop,
        "timer" | "stopwatch" => Glyph::Stopwatch,
        "bell" => Glyph::Bell,
        "phone" => Glyph::Phone,
        "download" => Glyph::Tray,
        "share" => Glyph::Share,
        "camera" => Glyph::Camera,
        "mic" => Glyph::Mic,
        "screen" => Glyph::Screen,
        "moon" => Glyph::Moon,
        "bolt" => Glyph::Bolt,
        "leaf" => Glyph::Leaf,
        "wifi" => Glyph::Wifi,
        "lock" => Glyph::LockClosed,
        "unlock" => Glyph::LockOpen,
        "document" => Glyph::Document,
        "close" => Glyph::Close,
        "repeat" => Glyph::Repeat,
        "sun" => Glyph::Sun,
        "headphones" => Glyph::Headphones,
        "check" => Glyph::Check,
        "warning" => Glyph::Warning,
        _ => Glyph::Dot,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_protocol_icon_has_a_glyph() {
        for name in island_ipc::ICONS {
            if *name != "dot" {
                assert_ne!(glyph(name), Glyph::Dot, "{name}");
            }
        }
    }
}
