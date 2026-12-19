//! Indikator privasi: app yang sedang memakai kamera, mikrofon, atau merekam layar.
//!
//! Sumber: `HKCU\...\CapabilityAccessManager\ConsentStore\{webcam,microphone,
//! graphicsCaptureWithoutBorder}`. Tiap app punya subkey dengan `LastUsedTimeStart` /
//! `LastUsedTimeStop` (FILETIME); `Stop == 0` berarti sedang dipakai. Perubahan dipantau dengan
//! `RegNotifyChangeKeyValue` (event-driven). API ini tidak resmi — jika berubah di update
//! Windows, provider diam saja.

use std::time::Duration;

use anyhow::{Result, bail};
use island_core::PrivacyKind;
use windows::Win32::Foundation::{ERROR_SUCCESS, HANDLE, WAIT_FAILED};
use windows::Win32::System::Registry::{
    HKEY, HKEY_CURRENT_USER, KEY_NOTIFY, KEY_READ, REG_NOTIFY_CHANGE_LAST_SET, REG_NOTIFY_CHANGE_NAME,
    RegCloseKey, RegEnumKeyExW, RegNotifyChangeKeyValue, RegOpenKeyExW, RegQueryValueExW,
};
use windows::Win32::System::Threading::{CreateEventW, INFINITE, WaitForMultipleObjects};
use windows::core::{HSTRING, PWSTR, w};

const BASE: &str = r"Software\Microsoft\Windows\CurrentVersion\CapabilityAccessManager\ConsentStore";
const KINDS: [(PrivacyKind, &str); 4] = [
    (PrivacyKind::Camera, "webcam"),
    (PrivacyKind::Microphone, "microphone"),
    // Perekaman layar lewat Windows.Graphics.Capture (tanpa bingkai kuning / terprogram).
    (PrivacyKind::Screen, "graphicsCaptureWithoutBorder"),
    (PrivacyKind::Screen, "graphicsCaptureProgrammatic"),
];

/// App yang sedang memakai tiap kemampuan (kosong = tidak dipakai).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PrivacyState {
    pub camera: Vec<String>,
    pub microphone: Vec<String>,
    pub screen: Vec<String>,
}

impl PrivacyState {
    pub fn apps(&self, kind: PrivacyKind) -> &[String] {
        match kind {
            PrivacyKind::Camera => &self.camera,
            PrivacyKind::Microphone => &self.microphone,
            PrivacyKind::Screen => &self.screen,
        }
    }

    /// Indikator yang paling penting: kamera > layar > mikrofon.
    pub fn strongest(&self) -> Option<PrivacyKind> {
        [PrivacyKind::Camera, PrivacyKind::Screen, PrivacyKind::Microphone]
            .into_iter()
            .find(|k| !self.apps(*k).is_empty())
    }
}

pub struct PrivacyProvider;

impl PrivacyProvider {
    pub fn spawn(notify: impl Fn(PrivacyState) + Send + 'static) -> Self {
        std::thread::Builder::new()
            .name("island-privacy".into())
            .spawn(move || {
                if let Err(e) = run(&notify) {
                    eprintln!("[privasi] indikator tidak tersedia: {e:#}");
                }
            })
            .expect("thread privasi");
        Self
    }
}

/// Nama ramah dari nama subkey: `C:#Program Files#Zoom#bin#Zoom.exe` → `Zoom`,
/// `Microsoft.WindowsCamera_8wekyb3d8bbwe` → `WindowsCamera`.
pub fn app_name(subkey: &str) -> String {
    let last = subkey.rsplit('#').next().unwrap_or(subkey);
    let last = last
        .strip_suffix(".exe")
        .or_else(|| last.strip_suffix(".EXE"))
        .unwrap_or(last);
    let last = last.split('_').next().unwrap_or(last);
    last.rsplit('.').next().unwrap_or(last).to_string()
}

fn open(parent: HKEY, path: &str, access: windows::Win32::System::Registry::REG_SAM_FLAGS) -> Option<HKEY> {
    let mut key = HKEY::default();
    let rc = unsafe { RegOpenKeyExW(parent, &HSTRING::from(path), None, access, &mut key) };
    (rc == ERROR_SUCCESS).then_some(key)
}

fn read_u64(key: HKEY, name: windows::core::PCWSTR) -> Option<u64> {
    let mut value = 0u64;
    let mut size = 8u32;
    let rc = unsafe {
        RegQueryValueExW(
            key,
            name,
            None,
            None,
            Some(&mut value as *mut u64 as *mut u8),
            Some(&mut size),
        )
    };
    (rc == ERROR_SUCCESS).then_some(value)
}

fn subkeys(key: HKEY) -> Vec<String> {
    let mut out = Vec::new();
    for i in 0.. {
        let mut buf = [0u16; 512];
        let mut len = buf.len() as u32;
        let rc = unsafe {
            RegEnumKeyExW(
                key,
                i,
                Some(PWSTR(buf.as_mut_ptr())),
                &mut len,
                None,
                None,
                None,
                None,
            )
        };
        if rc != ERROR_SUCCESS {
            break;
        }
        out.push(String::from_utf16_lossy(&buf[..len as usize]));
    }
    out
}

fn in_use(key: HKEY) -> bool {
    let start = read_u64(key, w!("LastUsedTimeStart")).unwrap_or(0);
    let stop = read_u64(key, w!("LastUsedTimeStop")).unwrap_or(1);
    start != 0 && stop == 0
}

fn scan_kind(root: HKEY, own_exe: &str) -> Vec<String> {
    let mut apps = Vec::new();
    for name in subkeys(root) {
        let Some(key) = open(root, &name, KEY_READ) else {
            continue;
        };
        if name == "NonPackaged" {
            for exe in subkeys(key) {
                if let Some(k) = open(key, &exe, KEY_READ) {
                    if in_use(k) && !exe.eq_ignore_ascii_case(own_exe) {
                        apps.push(app_name(&exe));
                    }
                    unsafe {
                        let _ = RegCloseKey(k);
                    }
                }
            }
        } else if in_use(key) {
            apps.push(app_name(&name));
        }
        unsafe {
            let _ = RegCloseKey(key);
        }
    }
    apps.sort();
    apps.dedup();
    apps
}

fn run(notify: &dyn Fn(PrivacyState)) -> Result<()> {
    let own_exe = std::env::current_exe()
        .map(|p| p.display().to_string().replace('\\', "#"))
        .unwrap_or_default();
    let mut roots = Vec::new();
    for (kind, name) in KINDS {
        if let Some(key) = open(
            HKEY_CURRENT_USER,
            &format!("{BASE}\\{name}"),
            KEY_READ | KEY_NOTIFY,
        ) {
            let event = unsafe { CreateEventW(None, false, false, None)? };
            roots.push((kind, key, event));
        }
    }
    if roots.is_empty() {
        bail!("ConsentStore tidak ditemukan");
    }
    let scan = |roots: &[(PrivacyKind, HKEY, HANDLE)]| {
        let mut s = PrivacyState::default();
        for (kind, key, _) in roots {
            let apps = scan_kind(*key, &own_exe);
            match kind {
                PrivacyKind::Camera => s.camera = apps,
                PrivacyKind::Microphone => s.microphone = apps,
                PrivacyKind::Screen => {
                    s.screen.extend(apps);
                    s.screen.sort();
                    s.screen.dedup();
                }
            }
        }
        s
    };
    let mut last = scan(&roots);
    notify(last.clone());
    loop {
        for (_, key, event) in &roots {
            let filter = REG_NOTIFY_CHANGE_LAST_SET | REG_NOTIFY_CHANGE_NAME;
            unsafe {
                let _ = RegNotifyChangeKeyValue(*key, true, filter, Some(*event), true);
            }
        }
        let events: Vec<HANDLE> = roots.iter().map(|(_, _, e)| *e).collect();
        if unsafe { WaitForMultipleObjects(&events, false, INFINITE) } == WAIT_FAILED {
            bail!("WaitForMultipleObjects gagal");
        }
        // Satu perubahan biasanya memicu beberapa tulisan registry; tunggu sebentar.
        std::thread::sleep(Duration::from_millis(150));
        let state = scan(&roots);
        if state != last {
            notify(state.clone());
            last = state;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn friendly_names() {
        assert_eq!(app_name(r"C:#Program Files#Zoom#bin#Zoom.exe"), "Zoom");
        assert_eq!(app_name("Microsoft.WindowsCamera_8wekyb3d8bbwe"), "WindowsCamera");
        assert_eq!(app_name("MSTeams_8wekyb3d8bbwe"), "MSTeams");
    }

    #[test]
    fn strongest_indicator() {
        let mut s = PrivacyState::default();
        assert_eq!(s.strongest(), None);
        s.microphone.push("Zoom".into());
        assert_eq!(s.strongest(), Some(PrivacyKind::Microphone));
        s.camera.push("Zoom".into());
        assert_eq!(s.strongest(), Some(PrivacyKind::Camera));
    }
}
