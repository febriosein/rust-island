//! Pengaturan Windows yang dibaca island: bahasa tampilan, tema taskbar, ukuran teks, dan
//! autostart (`HKCU\Software\Microsoft\Windows\CurrentVersion\Run`).

use std::path::Path;

use island_config::Language;
use island_core::i18n::Lang;
use windows::Win32::Foundation::ERROR_SUCCESS;
use windows::Win32::Globalization::{GetUserDefaultGeoName, GetUserDefaultUILanguage};
use windows::Win32::System::Registry::{
    HKEY, HKEY_CURRENT_USER, KEY_SET_VALUE, REG_OPTION_NON_VOLATILE, REG_SZ, RRF_RT_REG_DWORD, RRF_RT_REG_SZ,
    RegCloseKey, RegCreateKeyExW, RegDeleteKeyValueW, RegGetValueW, RegSetValueExW,
};
use windows::core::{HSTRING, PCWSTR, w};

/// Milidetik sejak proses ini dibuat (untuk mengukur waktu startup).
pub fn ms_since_process_start() -> f64 {
    use windows::Win32::Foundation::FILETIME;
    use windows::Win32::System::SystemInformation::GetSystemTimeAsFileTime;
    use windows::Win32::System::Threading::{GetCurrentProcess, GetProcessTimes};
    let (mut created, mut exit, mut kernel, mut user) = (
        FILETIME::default(),
        FILETIME::default(),
        FILETIME::default(),
        FILETIME::default(),
    );
    let ticks = |f: FILETIME| ((f.dwHighDateTime as u64) << 32 | f.dwLowDateTime as u64) as f64;
    unsafe {
        if GetProcessTimes(
            GetCurrentProcess(),
            &mut created,
            &mut exit,
            &mut kernel,
            &mut user,
        )
        .is_err()
        {
            return 0.0;
        }
        (ticks(GetSystemTimeAsFileTime()) - ticks(created)) / 10_000.0
    }
}

/// Region Windows (Pengaturan → Waktu & bahasa → Region), mis. "ID".
pub fn home_region() -> String {
    let mut buf = [0u16; 16];
    let n = unsafe { GetUserDefaultGeoName(&mut buf) }.max(1) as usize;
    String::from_utf16_lossy(&buf[..n - 1])
}

/// Bahasa island dari config (`auto` → bahasa tampilan atau region Windows).
pub fn resolve_language(language: Language) -> Lang {
    match language.resolve(unsafe { GetUserDefaultUILanguage() }, &home_region()) {
        Language::Id => Lang::Id,
        _ => Lang::En,
    }
}

/// `true` jika taskbar memakai tema terang (ikon tray perlu gelap).
pub fn light_taskbar() -> bool {
    read_dword(
        w!(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize"),
        w!("SystemUsesLightTheme"),
    )
    .is_some_and(|v| v != 0)
}

/// Faktor "Text size" Windows (Aksesibilitas → Ukuran teks), 1.0–2.25.
pub fn text_scale_factor() -> f64 {
    windows::UI::ViewManagement::UISettings::new()
        .and_then(|s| s.TextScaleFactor())
        .unwrap_or(1.0)
}

fn read_dword(subkey: PCWSTR, name: PCWSTR) -> Option<u32> {
    let mut value = 0u32;
    let mut size = 4u32;
    let rc = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            subkey,
            name,
            RRF_RT_REG_DWORD,
            None,
            Some(&mut value as *mut u32 as *mut _),
            Some(&mut size),
        )
    };
    (rc == ERROR_SUCCESS).then_some(value)
}

fn read_string(subkey: &str, name: &str) -> Option<String> {
    let (subkey, name) = (HSTRING::from(subkey), HSTRING::from(name));
    let mut size = 0u32;
    unsafe {
        if RegGetValueW(
            HKEY_CURRENT_USER,
            &subkey,
            &name,
            RRF_RT_REG_SZ,
            None,
            None,
            Some(&mut size),
        ) != ERROR_SUCCESS
        {
            return None;
        }
        let mut buf = vec![0u16; (size as usize).div_ceil(2)];
        if RegGetValueW(
            HKEY_CURRENT_USER,
            &subkey,
            &name,
            RRF_RT_REG_SZ,
            None,
            Some(buf.as_mut_ptr() as *mut _),
            Some(&mut size),
        ) != ERROR_SUCCESS
        {
            return None;
        }
        let len = buf.iter().position(|c| *c == 0).unwrap_or(buf.len());
        Some(String::from_utf16_lossy(&buf[..len]))
    }
}

/// Rilis berjalan tanpa konsol: tulis output ke konsol induk (dijalankan dari terminal) atau
/// ke `%LOCALAPPDATA%\DynamicIsland\island.log`. Tidak mengubah apa pun bila stdout sudah
/// ada (build debug, atau dialihkan ke file oleh skrip).
pub fn setup_output() {
    use std::os::windows::io::IntoRawHandle;
    use windows::Win32::Foundation::{GENERIC_READ, GENERIC_WRITE, HANDLE};
    use windows::Win32::Storage::FileSystem::{
        CreateFileW, FILE_FLAGS_AND_ATTRIBUTES, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING,
    };
    use windows::Win32::System::Console::{
        ATTACH_PARENT_PROCESS, AttachConsole, GetStdHandle, STD_ERROR_HANDLE, STD_OUTPUT_HANDLE, SetStdHandle,
    };
    unsafe {
        if GetStdHandle(STD_OUTPUT_HANDLE).is_ok_and(|h| !h.is_invalid() && !h.0.is_null()) {
            return;
        }
        let handle: Option<HANDLE> = if AttachConsole(ATTACH_PARENT_PROCESS).is_ok() {
            CreateFileW(
                w!("CONOUT$"),
                (GENERIC_READ | GENERIC_WRITE).0,
                FILE_SHARE_READ | FILE_SHARE_WRITE,
                None,
                OPEN_EXISTING,
                FILE_FLAGS_AND_ATTRIBUTES(0),
                None,
            )
            .ok()
        } else {
            log_file().map(|f| HANDLE(f.into_raw_handle()))
        };
        if let Some(h) = handle {
            let _ = SetStdHandle(STD_OUTPUT_HANDLE, h);
            let _ = SetStdHandle(STD_ERROR_HANDLE, h);
        }
    }
}

/// File log (dipotong: lebih dari 512 KB → `island.old.log`).
fn log_file() -> Option<std::fs::File> {
    let dir = std::path::PathBuf::from(std::env::var_os("LOCALAPPDATA")?).join("DynamicIsland");
    std::fs::create_dir_all(&dir).ok()?;
    let path = dir.join("island.log");
    if std::fs::metadata(&path).is_ok_and(|m| m.len() > 512 * 1024) {
        let _ = std::fs::rename(&path, dir.join("island.old.log"));
    }
    let mut file = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
        .ok()?;
    use std::io::Write;
    let _ = writeln!(
        file,
        "--- island dimulai (unix {:.0}) ---",
        island_providers::unix_now()
    );
    Some(file)
}

/// Buka file dengan app bawaannya; tanpa asosiasi (.toml) → Notepad.
pub fn open_in_editor(path: &Path) {
    use windows::Win32::UI::Shell::ShellExecuteW;
    use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
    let file = HSTRING::from(path.as_os_str());
    unsafe {
        let r = ShellExecuteW(None, w!("open"), &file, None, None, SW_SHOWNORMAL);
        if r.0 as isize <= 32 {
            ShellExecuteW(None, w!("open"), w!("notepad.exe"), &file, None, SW_SHOWNORMAL);
        }
    }
}

/// Jalankan aplikasi Settings (`island-settings.exe` di folder yang sama). Bila tidak ada,
/// buka config.toml.
pub fn open_settings(config: Option<&Path>) {
    let settings = std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(|d| d.join("island-settings.exe")))
        .filter(|p| p.exists());
    match settings {
        Some(exe) => {
            if let Err(e) = std::process::Command::new(exe).spawn() {
                eprintln!("[settings] gagal dijalankan: {e}");
            }
        }
        None => {
            if let Some(p) = config {
                open_in_editor(p);
            }
        }
    }
}

/// Nama keluarga paket bila island berjalan sebagai MSIX (punya package identity).
pub fn package_family() -> Option<String> {
    use windows::Win32::Foundation::ERROR_INSUFFICIENT_BUFFER;
    use windows::Win32::Storage::Packaging::Appx::GetCurrentPackageFamilyName;
    let mut len = 0u32;
    unsafe {
        if GetCurrentPackageFamilyName(&mut len, None) != ERROR_INSUFFICIENT_BUFFER {
            return None; // APPMODEL_ERROR_NO_PACKAGE: exe biasa
        }
        let mut buf = vec![0u16; len as usize];
        if GetCurrentPackageFamilyName(&mut len, Some(windows::core::PWSTR(buf.as_mut_ptr())))
            != ERROR_SUCCESS
        {
            return None;
        }
        Some(String::from_utf16_lossy(&buf[..(len as usize).saturating_sub(1)]))
    }
}

/// Autostart versi MSIX (StartupTask "IslandStartup" di manifest). Dijalankan di thread latar
/// karena memakai API async WinRT. Bila pengguna mematikannya dari Pengaturan Windows → Startup,
/// Windows tidak mengizinkan app menyalakannya lagi; hal itu dicatat di log.
pub fn sync_startup_task(enabled: bool) {
    std::thread::spawn(move || {
        use windows::ApplicationModel::{StartupTask, StartupTaskState};
        use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx};
        let result = (|| -> windows::core::Result<()> {
            unsafe { CoInitializeEx(None, COINIT_MULTITHREADED).ok()? };
            let task = StartupTask::GetAsync(&HSTRING::from("IslandStartup"))?.join()?;
            match (enabled, task.State()?) {
                (true, StartupTaskState::Disabled) => {
                    let state = task.RequestEnableAsync()?.join()?;
                    if state != StartupTaskState::Enabled {
                        eprintln!(
                            "[autostart] Windows menolak: {state:?} (aktifkan di Pengaturan → Aplikasi → Startup)"
                        );
                    }
                }
                (false, StartupTaskState::Enabled) => task.Disable()?,
                _ => {}
            }
            Ok(())
        })();
        if let Err(e) = result {
            eprintln!("[autostart] StartupTask gagal: {e}");
        }
    });
}

pub const RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
pub const RUN_VALUE: &str = "DynamicIsland";

/// Perintah autostart untuk exe ini (path dikutip; tanpa argumen).
pub fn autostart_command(exe: &Path) -> String {
    format!("\"{}\"", exe.display())
}

/// Samakan entri autostart dengan `enabled`. Hanya menulis bila berbeda. `key` dapat diganti
/// untuk pengujian. Mengembalikan `true` jika registry diubah.
pub fn sync_autostart(key: &str, value: &str, enabled: bool, exe: &Path) -> windows::core::Result<bool> {
    let wanted = autostart_command(exe);
    let current = read_string(key, value);
    match (enabled, current) {
        (true, Some(c)) if c.eq_ignore_ascii_case(&wanted) => Ok(false),
        (true, _) => unsafe {
            let mut hkey = HKEY::default();
            RegCreateKeyExW(
                HKEY_CURRENT_USER,
                &HSTRING::from(key),
                None,
                None,
                REG_OPTION_NON_VOLATILE,
                KEY_SET_VALUE,
                None,
                &mut hkey,
                None,
            )
            .ok()?;
            let data: Vec<u16> = wanted.encode_utf16().chain(Some(0)).collect();
            let bytes = std::slice::from_raw_parts(data.as_ptr() as *const u8, data.len() * 2);
            let rc = RegSetValueExW(hkey, &HSTRING::from(value), None, REG_SZ, Some(bytes));
            let _ = RegCloseKey(hkey);
            rc.ok()?;
            Ok(true)
        },
        (false, Some(_)) => unsafe {
            RegDeleteKeyValueW(HKEY_CURRENT_USER, &HSTRING::from(key), &HSTRING::from(value)).ok()?;
            Ok(true)
        },
        (false, None) => Ok(false),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Memakai kunci uji sendiri di HKCU, bukan kunci Run sungguhan.
    #[test]
    fn autostart_roundtrip_on_test_key() {
        let key = r"Software\dynamicrust-test\Run";
        let exe = Path::new(r"C:\Program Files\Island\island.exe");
        let _ = sync_autostart(key, RUN_VALUE, false, exe);
        assert!(sync_autostart(key, RUN_VALUE, true, exe).unwrap());
        assert_eq!(
            read_string(key, RUN_VALUE).as_deref(),
            Some(r#""C:\Program Files\Island\island.exe""#)
        );
        assert!(
            !sync_autostart(key, RUN_VALUE, true, exe).unwrap(),
            "sudah sama → tidak ditulis"
        );
        assert!(sync_autostart(key, RUN_VALUE, false, exe).unwrap());
        assert_eq!(read_string(key, RUN_VALUE), None);
        unsafe {
            let _ = windows::Win32::System::Registry::RegDeleteTreeW(
                HKEY_CURRENT_USER,
                w!(r"Software\dynamicrust-test"),
            );
        }
    }

    #[test]
    fn explicit_language_wins() {
        assert_eq!(resolve_language(Language::En), Lang::En);
        assert_eq!(resolve_language(Language::Id), Lang::Id);
    }
}

/// Argumen internal: island baru menunggu proses lama ini selesai sebelum mulai.
pub const RESTART_ARG: &str = "--restart-from";

/// Jalankan island baru dengan argumen yang sama; ia menunggu proses ini selesai, sehingga
/// state (timer, stopwatch) sudah tersimpan dan pengunci satu-instance sudah lepas.
pub fn spawn_replacement() -> std::io::Result<()> {
    let args = restart_args(std::env::args().skip(1), std::process::id());
    std::process::Command::new(std::env::current_exe()?)
        .args(args)
        .spawn()
        .map(drop)
}

fn restart_args(current: impl Iterator<Item = String>, pid: u32) -> Vec<String> {
    let mut out = Vec::new();
    let mut current = current;
    while let Some(a) = current.next() {
        if a == RESTART_ARG {
            current.next(); // PID dari mulai ulang sebelumnya
        } else {
            out.push(a);
        }
    }
    out.push(RESTART_ARG.into());
    out.push(pid.to_string());
    out
}

/// Tunggu proses island lama selesai (paling lama 10 dtk).
pub fn wait_for_exit(pid: u32) {
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::System::Threading::{OpenProcess, PROCESS_SYNCHRONIZE, WaitForSingleObject};
    unsafe {
        // Gagal dibuka = sudah selesai.
        if let Ok(process) = OpenProcess(PROCESS_SYNCHRONIZE, false, pid) {
            WaitForSingleObject(process, 10_000);
            let _ = CloseHandle(process);
        }
    }
}

#[cfg(test)]
mod restart_tests {
    use super::*;

    #[test]
    fn restart_keeps_arguments_and_replaces_the_old_pid() {
        let args = ["--no-notifications", RESTART_ARG, "12", "--debug"].map(String::from);
        assert_eq!(
            restart_args(args.into_iter(), 34),
            ["--no-notifications", "--debug", RESTART_ARG, "34"]
        );
    }
}
