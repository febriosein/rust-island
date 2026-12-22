//! Mirror notifikasi Windows ke island.
//!
//! Tanpa package identity, event `NotificationChanged` tidak tersedia (ADR 0004). Membaca
//! daftar notifikasi mahal (±17 ms per panggilan, tetap walau isinya sedikit), jadi daftar
//! hanya dibaca saat jendela toast Windows (`CoreWindow` "New notification" milik
//! ShellExperienceHost) muncul atau berubah — dipantau dengan WinEvent hook yang dibatasi ke
//! proses itu. Toast yang datang selagi toast lain masih tampil tidak memicu event apa pun:
//! Windows mengantrekannya, kadang puluhan detik. Karena itu, selama jendela toast terlihat,
//! daftar dibaca berkala. Hanya notifikasi baru (belum pernah terlihat, dibuat < 15 dtk lalu)
//! yang diteruskan; notifikasi yang masuk diam-diam (banner dimatikan, Focus/DND) tidak dibuat
//! banner. Tanpa ShellExperienceHost, fallback ke polling tiap 3 dtk.
//! Privasi: isi notifikasi hanya ditampilkan, tidak disimpan atau dicatat di log.

use std::cell::Cell;
use std::collections::{HashMap, HashSet};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::time::{Duration, Instant};

use anyhow::{Result, bail};
use island_core::Artwork;
use windows::Foundation::Size;
use windows::Storage::Streams::DataReader;
use windows::UI::Notifications::Management::{
    UserNotificationListener, UserNotificationListenerAccessStatus,
};
use windows::UI::Notifications::{KnownNotificationBindings, NotificationKinds, UserNotification};
use windows::Win32::Foundation::{CloseHandle, HANDLE, HWND, WAIT_OBJECT_0};
use windows::Win32::Graphics::Dwm::{DWMWA_CLOAKED, DwmGetWindowAttribute};
use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx};
use windows::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS,
};
use windows::Win32::System::SystemInformation::GetSystemTimeAsFileTime;
use windows::Win32::System::Threading::{OpenProcess, PROCESS_SYNCHRONIZE, WaitForSingleObject};
use windows::Win32::UI::Accessibility::{HWINEVENTHOOK, SetWinEventHook, UnhookWinEvent};
use windows::Win32::UI::WindowsAndMessaging::{
    DispatchMessageW, EVENT_OBJECT_LOCATIONCHANGE, EVENT_OBJECT_UNCLOAKED, GetClassNameW, MSG,
    MWMO_INPUTAVAILABLE, MsgWaitForMultipleObjectsEx, PM_REMOVE, PeekMessageW, QS_ALLINPUT,
    WINEVENT_OUTOFCONTEXT,
};

use crate::{artwork, files};

/// Toast muncul → tunggu sebentar agar notifikasinya sudah tercatat, lalu baca daftar.
const SETTLE: Duration = Duration::from_millis(250);
/// Jeda baca selama jendela toast terlihat; dijarangkan bila toast bertahan lama di layar.
const VISIBLE_POLL: Duration = Duration::from_secs(1);
const VISIBLE_POLL_SLOW: Duration = Duration::from_secs(5);
const VISIBLE_SLOW_AFTER: Duration = Duration::from_secs(30);
/// Fallback tanpa ShellExperienceHost.
const FALLBACK_POLL: Duration = Duration::from_secs(3);
/// Periksa ulang proses ShellExperienceHost (bisa di-restart Windows).
const RECHECK_HOST: Duration = Duration::from_secs(30);
/// Notifikasi lebih tua dari ini dianggap bukan "baru masuk".
const MAX_AGE_SECS: f64 = 15.0;

thread_local! {
    /// Waktu WinEvent toast terakhir (diset callback hook, dibaca loop di thread yang sama).
    static TOAST_AT: Cell<Option<Instant>> = const { Cell::new(None) };
    /// Jendela dari WinEvent toast terakhir.
    static TOAST_WINDOW: Cell<HWND> = const { Cell::new(HWND(std::ptr::null_mut())) };
}

#[derive(Clone, Debug)]
pub struct NotificationEvent {
    pub id: u32,
    /// AppUserModelId app pengirim (untuk membukanya saat banner diklik).
    pub app_id: String,
    pub app_name: String,
    pub title: String,
    pub body: String,
    pub icon: Option<Artwork>,
    pub is_call: bool,
}

pub struct NotificationProvider;

impl NotificationProvider {
    pub fn spawn(notify: impl Fn(NotificationEvent) + Send + 'static) -> Self {
        std::thread::Builder::new()
            .name("island-notifications".into())
            .spawn(move || {
                if let Err(e) = run(&notify) {
                    eprintln!("[notifikasi] tidak tersedia: {e:#}");
                }
            })
            .expect("thread notifikasi");
        Self
    }
}

/// Heuristik panggilan masuk (Teams, WhatsApp, Discord, Phone Link, …): toast panggilan
/// tidak bisa dibedakan dari API, jadi dikenali dari teksnya.
pub fn looks_like_call(texts: &[String]) -> bool {
    const WORDS: [&str; 8] = [
        "incoming call",
        "incoming video call",
        "is calling",
        "calling you",
        "panggilan masuk",
        "panggilan video masuk",
        "memanggil",
        "sedang menelepon",
    ];
    texts.iter().any(|t| {
        let t = t.to_lowercase();
        WORDS.iter().any(|w| t.contains(w))
    })
}

fn run(notify: &dyn Fn(NotificationEvent)) -> Result<()> {
    unsafe { CoInitializeEx(None, COINIT_MULTITHREADED).ok()? };
    let listener = UserNotificationListener::Current()?;
    let mut status = listener.GetAccessStatus()?;
    if status != UserNotificationListenerAccessStatus::Allowed {
        status = listener.RequestAccessAsync()?.join()?;
    }
    if status != UserNotificationListenerAccessStatus::Allowed {
        bail!("akses notifikasi tidak diizinkan ({status:?})");
    }

    let mut seen: HashSet<u32> = list_ids(&listener).unwrap_or_default();
    let mut icons: HashMap<String, Option<Artwork>> = HashMap::new();
    let mut host = ToastHost::find();
    if host.is_none() {
        eprintln!("[notifikasi] ShellExperienceHost tidak ditemukan; polling tiap 3 dtk");
    }
    let mut next_check = Instant::now() + RECHECK_HOST;
    let mut next_poll = Instant::now() + FALLBACK_POLL;
    // Selama jendela toast terlihat: (sejak kapan, baca berikutnya).
    let mut visible: Option<(Instant, Instant)> = None;
    loop {
        // Tidur sampai ada WinEvent (pesan), jadwal baca daftar, atau cek ulang host.
        let now = Instant::now();
        let mut until = next_check;
        if host.is_none() {
            until = until.min(next_poll);
        }
        if let Some(t) = TOAST_AT.get() {
            until = until.min(t + SETTLE);
        }
        if let Some((_, next)) = visible {
            until = until.min(next);
        }
        let timeout = until
            .saturating_duration_since(now)
            .as_millis()
            .min(u32::MAX as u128) as u32;
        unsafe {
            MsgWaitForMultipleObjectsEx(None, timeout, QS_ALLINPUT, MWMO_INPUTAVAILABLE);
            let mut msg = MSG::default();
            while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                DispatchMessageW(&msg);
            }
        }
        let now = Instant::now();
        let due_toast = TOAST_AT.get().is_some_and(|t| now >= t + SETTLE);
        let due_poll = host.is_none() && now >= next_poll;
        let due_visible = visible.is_some_and(|(_, next)| now >= next);
        if due_toast || due_poll || due_visible {
            TOAST_AT.set(None);
            next_poll = now + FALLBACK_POLL;
            check_new(&listener, &mut seen, &mut icons, notify);
            visible = toast_visible().then(|| {
                let since = visible.map_or(now, |(since, _)| since);
                (since, now + visible_poll(now - since))
            });
        }
        if now >= next_check {
            next_check = now + RECHECK_HOST;
            if !host.as_ref().is_some_and(ToastHost::alive) {
                host = ToastHost::find();
            }
        }
    }
}

/// Jeda sampai daftar dibaca lagi, bila toast sudah terlihat selama `shown`.
fn visible_poll(shown: Duration) -> Duration {
    if shown < VISIBLE_SLOW_AFTER {
        VISIBLE_POLL
    } else {
        VISIBLE_POLL_SLOW
    }
}

/// Apakah jendela toast terakhir masih di layar (Windows menyembunyikannya dengan cloak).
fn toast_visible() -> bool {
    let hwnd = TOAST_WINDOW.get();
    let mut cloaked = 0u32;
    !hwnd.is_invalid()
        && unsafe {
            DwmGetWindowAttribute(
                hwnd,
                DWMWA_CLOAKED,
                (&raw mut cloaked).cast(),
                size_of::<u32>() as u32,
            )
        }
        .is_ok()
        && cloaked == 0
}

fn list_ids(listener: &UserNotificationListener) -> Result<HashSet<u32>> {
    let list = listener.GetNotificationsAsync(NotificationKinds::Toast)?.join()?;
    Ok(list.into_iter().filter_map(|n| n.Id().ok()).collect())
}

/// Baca daftar notifikasi; teruskan yang baru dan masih segar.
fn check_new(
    listener: &UserNotificationListener,
    seen: &mut HashSet<u32>,
    icons: &mut HashMap<String, Option<Artwork>>,
    notify: &dyn Fn(NotificationEvent),
) {
    let Ok(list) = listener
        .GetNotificationsAsync(NotificationKinds::Toast)
        .and_then(|op| op.join())
    else {
        return;
    };
    let now = filetime_now();
    let mut current = HashSet::new();
    for n in &list {
        let Ok(id) = n.Id() else { continue };
        current.insert(id);
        if seen.contains(&id) {
            continue;
        }
        let age = n
            .CreationTime()
            .map_or(0.0, |t| (now - t.universal_time) as f64 / 1e7);
        if age <= MAX_AGE_SECS
            && let Ok(event) = build(&n, id, icons)
        {
            notify(event);
        }
    }
    *seen = current;
}

/// Waktu sekarang dalam satuan FILETIME (100 ns sejak 1601), sama dengan `DateTime`.
fn filetime_now() -> i64 {
    let ft = unsafe { GetSystemTimeAsFileTime() };
    ((ft.dwHighDateTime as i64) << 32) | ft.dwLowDateTime as i64
}

/// Hook WinEvent pada proses ShellExperienceHost (penampil toast).
struct ToastHost {
    hooks: [HWINEVENTHOOK; 2],
    process: HANDLE,
}

impl ToastHost {
    fn find() -> Option<Self> {
        let pid = process_id("ShellExperienceHost.exe")?;
        unsafe {
            let process = OpenProcess(PROCESS_SYNCHRONIZE, false, pid).ok()?;
            // Dua event saja: toast muncul (uncloak) dan tumpukan toast berubah (lokasi).
            let hook = |event: u32| {
                SetWinEventHook(event, event, None, Some(on_event), pid, 0, WINEVENT_OUTOFCONTEXT)
            };
            let hooks = [hook(EVENT_OBJECT_UNCLOAKED), hook(EVENT_OBJECT_LOCATIONCHANGE)];
            if hooks.iter().any(|h| h.is_invalid()) {
                for h in hooks {
                    let _ = UnhookWinEvent(h);
                }
                let _ = CloseHandle(process);
                return None;
            }
            Some(Self { hooks, process })
        }
    }

    fn alive(&self) -> bool {
        unsafe { WaitForSingleObject(self.process, 0) != WAIT_OBJECT_0 }
    }
}

impl Drop for ToastHost {
    fn drop(&mut self) {
        unsafe {
            for h in self.hooks {
                let _ = UnhookWinEvent(h);
            }
            let _ = CloseHandle(self.process);
        }
    }
}

unsafe extern "system" fn on_event(
    _: HWINEVENTHOOK,
    _: u32,
    hwnd: HWND,
    id_object: i32,
    _: i32,
    _: u32,
    _: u32,
) {
    // Hanya jendela itu sendiri (OBJID_WINDOW = 0) berkelas CoreWindow.
    if id_object != 0 || hwnd.is_invalid() {
        return;
    }
    let mut class = [0u16; 64];
    let n = unsafe { GetClassNameW(hwnd, &mut class) } as usize;
    if String::from_utf16_lossy(&class[..n]) == "Windows.UI.Core.CoreWindow" {
        TOAST_AT.set(Some(Instant::now()));
        TOAST_WINDOW.set(hwnd);
    }
}

fn process_id(exe: &str) -> Option<u32> {
    unsafe {
        let snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0).ok()?;
        let mut entry = PROCESSENTRY32W {
            dwSize: size_of::<PROCESSENTRY32W>() as u32,
            ..Default::default()
        };
        let mut found = None;
        if Process32FirstW(snap, &mut entry).is_ok() {
            loop {
                let len = entry
                    .szExeFile
                    .iter()
                    .position(|c| *c == 0)
                    .unwrap_or(entry.szExeFile.len());
                if String::from_utf16_lossy(&entry.szExeFile[..len]).eq_ignore_ascii_case(exe) {
                    found = Some(entry.th32ProcessID);
                    break;
                }
                if Process32NextW(snap, &mut entry).is_err() {
                    break;
                }
            }
        }
        let _ = CloseHandle(snap);
        found
    }
}

fn build(
    n: &UserNotification,
    id: u32,
    icons: &mut HashMap<String, Option<Artwork>>,
) -> Result<NotificationEvent> {
    let info = n.AppInfo()?;
    let app_id = info.AppUserModelId()?.to_string_lossy();
    let display = info.DisplayInfo()?;
    let app_name = display.DisplayName()?.to_string_lossy();
    let texts: Vec<String> = n
        .Notification()
        .and_then(|x| x.Visual())
        .and_then(|v| v.GetBinding(&KnownNotificationBindings::ToastGeneric()?))
        .and_then(|b| b.GetTextElements())
        .map(|list| {
            list.into_iter()
                .filter_map(|t| t.Text().ok().map(|s| s.to_string_lossy()))
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty())
                .collect()
        })
        .unwrap_or_default();
    let title = texts.first().cloned().unwrap_or_else(|| app_name.clone());
    let body = texts.iter().skip(1).cloned().collect::<Vec<_>>().join(" · ");
    let icon = icons
        .entry(app_id.clone())
        .or_insert_with(|| {
            let mut h = DefaultHasher::new();
            ("notif-icon", &app_id).hash(&mut h);
            let id = h.finish();
            files::app_icon(&app_id, id).or_else(|| load_logo(&display, id).map(files::trim))
        })
        .clone();
    Ok(NotificationEvent {
        id,
        is_call: looks_like_call(&texts),
        app_id,
        app_name,
        title,
        body,
        icon,
    })
}

/// Logo paket, cadangan bila app tidak ada di menu Start. App biasa tidak punya, dan logo app Store
/// sering berupa ubin dengan ruang kosong lebar (ikonnya jadi sangat kecil).
fn load_logo(display: &windows::ApplicationModel::AppDisplayInfo, id: u64) -> Option<Artwork> {
    let stream = display
        .GetLogo(Size {
            Width: 96.0,
            Height: 96.0,
        })
        .ok()?
        .OpenReadAsync()
        .ok()?
        .join()
        .ok()?;
    let size = stream.Size().ok()? as u32;
    if size == 0 || size > 4 * 1024 * 1024 {
        return None;
    }
    let reader = DataReader::CreateDataReader(&stream).ok()?;
    reader.LoadAsync(size).ok()?.join().ok()?;
    let mut bytes = vec![0u8; size as usize];
    reader.ReadBytes(&mut bytes).ok()?;
    artwork::decode(&bytes, id).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn call_heuristic() {
        assert!(looks_like_call(&["Budi".into(), "Panggilan masuk".into()]));
        assert!(looks_like_call(&["Andi is calling you".into()]));
        assert!(!looks_like_call(&["Rapat jam 3".into(), "Jangan lupa".into()]));
    }
}
