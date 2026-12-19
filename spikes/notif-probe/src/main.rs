//! Spike S4: apakah island bisa membaca notifikasi Windows lewat `UserNotificationListener`?
//! Dicoba sebagai exe biasa dan (nanti) sebagai paket dengan identity.
//!
//! Demi privasi, probe ini hanya mencetak nama aplikasi dan jumlah notifikasi, bukan isinya.
//!
//! Pemakaian: `notif-probe [--request] [--watch <detik>]`

use std::collections::BTreeMap;
use std::time::{Duration, Instant};

use anyhow::Result;
use windows::Foundation::TypedEventHandler;
use windows::UI::Notifications::Management::UserNotificationListener;
use windows::UI::Notifications::{
    NotificationKinds, UserNotificationChangedEventArgs, UserNotificationChangedKind,
};
use windows::Win32::Foundation::{APPMODEL_ERROR_NO_PACKAGE, ERROR_INSUFFICIENT_BUFFER};
use windows::Win32::Storage::Packaging::Appx::GetCurrentPackageFullName;
use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx};
use windows::core::PWSTR;
use windows::core::Ref;

fn package_identity() -> Option<String> {
    let mut len = 0u32;
    let rc = unsafe { GetCurrentPackageFullName(&mut len, None) };
    if rc == APPMODEL_ERROR_NO_PACKAGE {
        return None;
    }
    if rc != ERROR_INSUFFICIENT_BUFFER {
        return Some(format!("(tidak diketahui: kode {})", rc.0));
    }
    let mut buf = vec![0u16; len as usize];
    let rc = unsafe { GetCurrentPackageFullName(&mut len, Some(PWSTR(buf.as_mut_ptr()))) };
    if rc.0 != 0 {
        return Some(format!("(gagal membaca nama: kode {})", rc.0));
    }
    Some(String::from_utf16_lossy(&buf[..len.saturating_sub(1) as usize]))
}

fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().collect();
    let request = args.iter().any(|a| a == "--request");
    let watch = args
        .iter()
        .position(|a| a == "--watch")
        .and_then(|i| args.get(i + 1))
        .and_then(|v| v.parse::<u64>().ok());
    if let Some(secs) = args
        .iter()
        .position(|a| a == "--hook")
        .and_then(|i| args.get(i + 1))
        .and_then(|v| v.parse().ok())
    {
        hook(secs);
        return Ok(());
    }
    unsafe { CoInitializeEx(None, COINIT_MULTITHREADED).ok()? };

    match package_identity() {
        Some(name) => println!("Package identity : ADA ({name})"),
        None => println!("Package identity : TIDAK ADA (exe biasa)"),
    }

    let listener = match UserNotificationListener::Current() {
        Ok(l) => l,
        Err(e) => {
            println!(
                "UserNotificationListener::Current gagal: {e} (HRESULT 0x{:08X})",
                e.code().0
            );
            return Ok(());
        }
    };

    match listener.GetAccessStatus() {
        Ok(status) => println!("Status akses     : {status:?}"),
        Err(e) => println!("GetAccessStatus gagal: {e} (HRESULT 0x{:08X})", e.code().0),
    }

    // `--bench`: biaya satu GetNotificationsAsync vs GetNotification(id) (Fase 5).
    if args.iter().any(|a| a == "--bench") {
        let t = std::time::Instant::now();
        let mut count = 0;
        let mut max_id = 0;
        for _ in 0..10 {
            let list = listener.GetNotificationsAsync(NotificationKinds::Toast)?.join()?;
            count = list.Size()?;
            for n in &list {
                max_id = max_id.max(n.Id()?);
            }
        }
        println!(
            "GetNotificationsAsync: {count} notifikasi, {:.2} ms/panggilan",
            t.elapsed().as_secs_f64() * 100.0
        );
        let t = std::time::Instant::now();
        for i in 1..=10 {
            let _ = listener.GetNotification(max_id + i);
        }
        println!(
            "GetNotification(id baru): {:.3} ms/panggilan (id maks {max_id})",
            t.elapsed().as_secs_f64() * 100.0
        );
        let t = std::time::Instant::now();
        for _ in 0..10 {
            let _ = listener.GetNotification(max_id);
        }
        println!(
            "GetNotification(id ada): {:.3} ms/panggilan",
            t.elapsed().as_secs_f64() * 100.0
        );
        let ids: Vec<u32> = listener
            .GetNotificationsAsync(NotificationKinds::Toast)?
            .join()?
            .into_iter()
            .filter_map(|n| n.Id().ok())
            .collect();
        let mut sorted = ids.clone();
        sorted.sort();
        println!(
            "urutan id (sesuai daftar): {:?}",
            &ids[ids.len().saturating_sub(8)..]
        );
        println!(
            "id terurut (8 terakhir): {:?}",
            &sorted[sorted.len().saturating_sub(8)..]
        );
        return Ok(());
    }

    if request {
        match listener.RequestAccessAsync().and_then(|op| op.join()) {
            Ok(status) => println!("RequestAccess    : {status:?}"),
            Err(e) => println!("RequestAccessAsync gagal: {e} (HRESULT 0x{:08X})", e.code().0),
        }
    }

    match listener
        .GetNotificationsAsync(NotificationKinds::Toast)
        .and_then(|op| op.join())
    {
        Ok(list) => {
            let mut per_app: BTreeMap<String, usize> = BTreeMap::new();
            for n in &list {
                let name = n
                    .AppInfo()
                    .and_then(|a| a.DisplayInfo())
                    .and_then(|d| d.DisplayName())
                    .map(|s| s.to_string_lossy())
                    .unwrap_or_else(|_| "(tanpa nama)".into());
                *per_app.entry(name).or_default() += 1;
            }
            println!("Notifikasi aktif : {} buah", list.Size()?);
            for (app, count) in per_app {
                println!("  - {app}: {count}");
            }
        }
        Err(e) => println!("GetNotificationsAsync gagal: {e} (HRESULT 0x{:08X})", e.code().0),
    }

    if let Some(secs) = watch {
        // Event real-time (tanpa polling). Untuk UWP event ini hanya lewat background task;
        // di sini diuji apakah exe desktop biasa bisa berlangganan langsung.
        let t0 = Instant::now();
        let l = listener.clone();
        let subscribed = listener.NotificationChanged(&TypedEventHandler::new(
            move |_, args: Ref<UserNotificationChangedEventArgs>| {
                let args = args.ok()?;
                let id = args.UserNotificationId()?;
                let kind = args.ChangeKind()?;
                let app = if kind == UserNotificationChangedKind::Added {
                    l.GetNotification(id)
                        .and_then(|n| n.AppInfo())
                        .and_then(|a| a.DisplayInfo())
                        .and_then(|d| d.DisplayName())
                        .map(|s| s.to_string_lossy())
                        .unwrap_or_else(|_| "?".into())
                } else {
                    String::new()
                };
                println!(
                    "[{:6.2}s] event {kind:?} id={id} {app}",
                    t0.elapsed().as_secs_f64()
                );
                Ok(())
            },
        ));
        match subscribed {
            Ok(_) => {
                println!("Berlangganan NotificationChanged: OK, memantau {secs} detik...");
                std::thread::sleep(Duration::from_secs(secs));
            }
            Err(e) => println!(
                "Berlangganan NotificationChanged gagal: {e} (HRESULT 0x{:08X}) → perlu polling",
                e.code().0
            ),
        }
    }
    Ok(())
}

/// `--hook <detik>`: cetak jendela yang muncul (EVENT_OBJECT_SHOW) untuk mencari jendela toast.
pub fn hook(secs: u64) {
    thread_local! { static START: std::time::Instant = std::time::Instant::now(); }
    use windows::Win32::Foundation::HWND;
    use windows::Win32::System::Threading::{
        OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW,
    };
    use windows::Win32::UI::Accessibility::{HWINEVENTHOOK, SetWinEventHook, UnhookWinEvent};
    use windows::Win32::UI::WindowsAndMessaging::*;
    unsafe extern "system" fn cb(_: HWINEVENTHOOK, event: u32, hwnd: HWND, id: i32, _: i32, _: u32, _: u32) {
        if hwnd.is_invalid() {
            return;
        }
        unsafe {
            let mut class = [0u16; 128];
            let n = GetClassNameW(hwnd, &mut class);
            let mut title = [0u16; 128];
            let t = GetWindowTextW(hwnd, &mut title);
            let mut pid = 0;
            GetWindowThreadProcessId(hwnd, Some(&mut pid));
            let mut exe = String::new();
            if let Ok(h) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) {
                let mut buf = [0u16; 260];
                let mut len = buf.len() as u32;
                if QueryFullProcessImageNameW(
                    h,
                    PROCESS_NAME_WIN32,
                    windows::core::PWSTR(buf.as_mut_ptr()),
                    &mut len,
                )
                .is_ok()
                {
                    exe = String::from_utf16_lossy(&buf[..len as usize]);
                    exe = exe.rsplit('\\').next().unwrap_or("").to_string();
                }
            }
            let class = String::from_utf16_lossy(&class[..n as usize]);
            let lower = exe.to_lowercase();
            if !(lower.contains("shell") || lower.contains("explorer") || lower.contains("notif")) {
                return;
            }
            let line = format!(
                "event 0x{event:04X} id={id} kelas={class} judul={} proses={exe}",
                String::from_utf16_lossy(&title[..t as usize])
            );
            thread_local! { static SEEN: std::cell::RefCell<std::collections::HashSet<String>> = Default::default(); }
            if SEEN.with(|s| s.borrow_mut().insert(line.clone())) {
                println!("{:.2} {line}", START.with(|s| s.elapsed().as_secs_f64()));
            }
        }
    }
    unsafe {
        START.with(|_| ());
        let h = SetWinEventHook(EVENT_MIN, EVENT_MAX, None, Some(cb), 0, 0, WINEVENT_OUTOFCONTEXT);
        let h2 = h;
        let end = std::time::Instant::now() + std::time::Duration::from_secs(secs);
        let mut msg = MSG::default();
        while std::time::Instant::now() < end {
            while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                DispatchMessageW(&msg);
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        let _ = UnhookWinEvent(h);
        let _ = UnhookWinEvent(h2);
    }
}
