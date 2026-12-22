//! Membuka / memunculkan aplikasi sumber media (klik album art di island).

use windows::Win32::Foundation::{CloseHandle, ERROR_SUCCESS, HWND, LPARAM, PROPERTYKEY, RECT};
use windows::Win32::Graphics::Dwm::{DWMWA_CLOAKED, DwmGetWindowAttribute};
use windows::Win32::Storage::Packaging::Appx::GetApplicationUserModelId;
use windows::Win32::System::Threading::{
    OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW,
};
use windows::Win32::UI::Shell::PropertiesSystem::{IPropertyStore, SHGetPropertyStoreForWindow};
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GW_OWNER, GWL_EXSTYLE, GetWindow, GetWindowLongW, GetWindowRect, GetWindowTextLengthW,
    GetWindowThreadProcessId, IsIconic, IsWindowVisible, SW_RESTORE, SW_SHOWNORMAL, SetForegroundWindow,
    ShowWindow, WS_EX_TOOLWINDOW,
};
use windows::core::{BOOL, GUID, HSTRING, PCWSTR, PWSTR, w};

/// Nama yang ramah dari AppUserModelId GSMTC.
pub fn display_name(app_id: &str) -> String {
    let base = app_id.rsplit('!').next().unwrap_or(app_id);
    let base = base.rsplit('\\').next().unwrap_or(base);
    let base = base
        .strip_suffix(".exe")
        .or_else(|| base.strip_suffix(".EXE"))
        .unwrap_or(base);
    let lower = base.to_ascii_lowercase();
    let known = [
        ("msedge", "Microsoft Edge"),
        ("chrome", "Chrome"),
        ("firefox", "Firefox"),
        ("spotify", "Spotify"),
        ("microsoft.zunemusic", "Media Player"),
        ("vlc", "VLC"),
    ];
    for (k, v) in known {
        if lower.contains(k) {
            return v.to_string();
        }
    }
    base.split('.').next_back().unwrap_or(base).to_string()
}

fn exe_name(app_id: &str) -> Option<String> {
    if app_id.contains('!') {
        return None; // aplikasi terpaket → lewat shell:AppsFolder
    }
    let base = app_id.rsplit('\\').next().unwrap_or(app_id);
    Some(if base.to_ascii_lowercase().ends_with(".exe") {
        base.to_string()
    } else {
        format!("{base}.exe")
    })
}

struct Search {
    exe: String,
    found: Option<HWND>,
}

fn process_exe(hwnd: HWND) -> Option<String> {
    unsafe {
        let mut pid = 0;
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let mut buf = [0u16; 520];
        let mut len = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(process, PROCESS_NAME_WIN32, PWSTR(buf.as_mut_ptr()), &mut len);
        let _ = CloseHandle(process);
        ok.ok()?;
        let path = String::from_utf16_lossy(&buf[..len as usize]);
        path.rsplit('\\').next().map(str::to_string)
    }
}

unsafe extern "system" fn enum_proc(hwnd: HWND, lparam: LPARAM) -> BOOL {
    unsafe {
        let search = &mut *(lparam.0 as *mut Search);
        let usable = IsWindowVisible(hwnd).as_bool()
            && GetWindow(hwnd, GW_OWNER).is_err()
            && GetWindowTextLengthW(hwnd) > 0
            && (GetWindowLongW(hwnd, GWL_EXSTYLE) as u32 & WS_EX_TOOLWINDOW.0) == 0;
        if usable && process_exe(hwnd).is_some_and(|e| e.eq_ignore_ascii_case(&search.exe)) {
            search.found = Some(hwnd);
            return BOOL(0); // berhenti: EnumWindows berurutan dari yang paling atas
        }
        BOOL(1)
    }
}

/// Id app milik jendela: dari jendelanya sendiri (app Store, PWA) atau dari paket prosesnya.
fn window_app_id(hwnd: HWND) -> Option<String> {
    // PKEY_AppUserModel_ID
    const APP_ID: PROPERTYKEY = PROPERTYKEY {
        fmtid: GUID::from_u128(0x9F4C2855_9F79_4B39_A8D0_E1D42DE1D5F3),
        pid: 5,
    };
    unsafe {
        let own = SHGetPropertyStoreForWindow::<IPropertyStore>(hwnd)
            .and_then(|store| store.GetValue(&APP_ID))
            .map(|v| v.to_string())
            .ok()
            .filter(|id| !id.is_empty());
        own.or_else(|| {
            let mut pid = 0;
            GetWindowThreadProcessId(hwnd, Some(&mut pid));
            let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
            let mut buf = [0u16; 256];
            let mut len = buf.len() as u32;
            let result = GetApplicationUserModelId(process, &mut len, Some(PWSTR(buf.as_mut_ptr())));
            let _ = CloseHandle(process);
            // `len` termasuk nol penutup.
            (result == ERROR_SUCCESS).then(|| String::from_utf16_lossy(&buf[..(len as usize).max(1) - 1]))
        })
    }
}

struct SourceSearch {
    app_id: String,
    exe: Option<String>,
    found: Option<RECT>,
}

unsafe extern "system" fn enum_source(hwnd: HWND, lparam: LPARAM) -> BOOL {
    unsafe {
        let search = &mut *(lparam.0 as *mut SourceSearch);
        let next = BOOL(1);
        if !IsWindowVisible(hwnd).as_bool()
            || IsIconic(hwnd).as_bool()
            || GetWindow(hwnd, GW_OWNER).is_ok()
            || GetWindowTextLengthW(hwnd) == 0
            || (GetWindowLongW(hwnd, GWL_EXSTYLE) as u32 & WS_EX_TOOLWINDOW.0) != 0
        {
            return next;
        }
        // Di desktop virtual lain atau ditangguhkan: ada, tetapi tidak terlihat.
        let mut cloaked = 0u32;
        let _ = DwmGetWindowAttribute(hwnd, DWMWA_CLOAKED, &mut cloaked as *mut _ as *mut _, 4);
        if cloaked != 0 {
            return next;
        }
        let same_exe = |exe: &String| process_exe(hwnd).is_some_and(|e| e.eq_ignore_ascii_case(exe));
        let matches = search.exe.as_ref().is_some_and(same_exe)
            || window_app_id(hwnd).is_some_and(|id| id.eq_ignore_ascii_case(&search.app_id));
        let mut r = RECT::default();
        if matches && GetWindowRect(hwnd, &mut r).is_ok() && r.right > r.left && r.bottom > r.top {
            search.found = Some(r);
            return BOOL(0);
        }
        next
    }
}

/// Persegi (kiri, atas, kanan, bawah; piksel layar) jendela app sumber media yang sedang terlihat.
/// `None` bila app diminimalkan, tersembunyi di tray, atau di desktop virtual lain.
pub fn window_rect(app_id: &str) -> Option<(i32, i32, i32, i32)> {
    let mut search = SourceSearch {
        app_id: app_id.to_string(),
        exe: exe_name(app_id),
        found: None,
    };
    unsafe {
        let _ = EnumWindows(
            Some(enum_source),
            LPARAM(&mut search as *mut SourceSearch as isize),
        );
    }
    search.found.map(|r| (r.left, r.top, r.right, r.bottom))
}

/// Munculkan jendela aplikasi sumber; jika tidak ketemu, buka lewat shell.
/// Harus dipanggil dari proses yang baru menerima input (klik) agar boleh mengambil fokus.
pub fn activate(app_id: &str) {
    if let Some(exe) = exe_name(app_id) {
        let mut search = Search { exe, found: None };
        unsafe {
            let _ = EnumWindows(Some(enum_proc), LPARAM(&mut search as *mut Search as isize));
            if let Some(hwnd) = search.found {
                if IsIconic(hwnd).as_bool() {
                    let _ = ShowWindow(hwnd, SW_RESTORE);
                }
                let _ = SetForegroundWindow(hwnd);
                return;
            }
        }
    }
    shell_open(&HSTRING::from(format!("shell:AppsFolder\\{app_id}")), "app");
}

/// Buka URI Windows (mis. `ms-settings:network-mobilehotspot`).
pub fn open_uri(uri: &str) {
    shell_open(&HSTRING::from(uri), "alamat");
}

/// Buka lewat shell Windows. Kegagalan (hasil ≤ 32) dicatat tanpa menyebut targetnya.
pub(crate) fn shell_open(target: &HSTRING, what: &str) {
    let code = unsafe {
        ShellExecuteW(
            None,
            w!("open"),
            target,
            PCWSTR::null(),
            PCWSTR::null(),
            SW_SHOWNORMAL,
        )
    }
    .0 as isize;
    if code <= 32 {
        eprintln!("[buka] {what} tidak bisa dibuka (kode {code})");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn friendly_names() {
        assert_eq!(display_name("Spotify.exe"), "Spotify");
        assert_eq!(display_name("Chrome"), "Chrome");
        assert_eq!(display_name("MSEdge"), "Microsoft Edge");
        assert_eq!(
            display_name("SpotifyAB.SpotifyMusic_zpdnekdrzrea0!Spotify"),
            "Spotify"
        );
        assert_eq!(
            display_name("Microsoft.ZuneMusic_8wekyb3d8bbwe!Microsoft.ZuneMusic"),
            "Media Player"
        );
        assert_eq!(display_name("foobar2000.exe"), "foobar2000");
    }

    #[test]
    fn exe_guess() {
        assert_eq!(exe_name("Chrome").as_deref(), Some("Chrome.exe"));
        assert_eq!(exe_name("Spotify.exe").as_deref(), Some("Spotify.exe"));
        assert_eq!(exe_name("X.Y_abc!App"), None);
    }
}
