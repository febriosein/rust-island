//! Daftar monitor Windows dan pilihan `[island] monitor` di config.
//!
//! Nama GDI (`\\.\DISPLAY2`) bisa tertukar setelah restart atau saat kabel dicabut-pasang, jadi
//! yang disimpan adalah *device path* monitor (model + port) tanpa awalan dan GUID, mis.
//! `GSM5B09#5&2f1a&0&UID4352`.

use windows::Win32::Devices::Display::{
    DISPLAYCONFIG_DEVICE_INFO_GET_SOURCE_NAME, DISPLAYCONFIG_DEVICE_INFO_GET_TARGET_NAME,
    DISPLAYCONFIG_DEVICE_INFO_HEADER, DISPLAYCONFIG_MODE_INFO,
    DISPLAYCONFIG_OUTPUT_TECHNOLOGY_DISPLAYPORT_EMBEDDED, DISPLAYCONFIG_OUTPUT_TECHNOLOGY_INTERNAL,
    DISPLAYCONFIG_OUTPUT_TECHNOLOGY_LVDS, DISPLAYCONFIG_PATH_INFO, DISPLAYCONFIG_SOURCE_DEVICE_NAME,
    DISPLAYCONFIG_TARGET_DEVICE_NAME, DisplayConfigGetDeviceInfo, GetDisplayConfigBufferSizes,
    QDC_ONLY_ACTIVE_PATHS, QueryDisplayConfig,
};
use windows::Win32::Foundation::{ERROR_SUCCESS, LPARAM, RECT};
use windows::Win32::Graphics::Gdi::{EnumDisplayMonitors, GetMonitorInfoW, HDC, HMONITOR, MONITORINFOEXW};
use windows::Win32::UI::WindowsAndMessaging::MONITORINFOF_PRIMARY;
use windows::core::BOOL;

/// Nilai config: monitor utama Windows (default).
pub const PRIMARY: &str = "primary";
/// Nilai config: monitor tempat app aktif berada.
pub const ACTIVE: &str = "active";

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Choice {
    Primary,
    /// Ikuti monitor app aktif.
    Active,
    /// Satu monitor tertentu (id, nama GDI, atau nama model).
    Id(String),
}

impl Choice {
    pub fn parse(value: &str) -> Self {
        let v = value.trim();
        if v.is_empty() || v.eq_ignore_ascii_case(PRIMARY) {
            Choice::Primary
        } else if v.eq_ignore_ascii_case(ACTIVE) {
            Choice::Active
        } else {
            Choice::Id(v.to_string())
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Monitor {
    /// Pengenal tetap yang disimpan di config.
    pub id: String,
    /// Nama GDI tanpa awalan, mis. `DISPLAY1`.
    pub device: String,
    /// Nama model dari EDID; kosong bila tidak ada (umum pada layar laptop).
    pub name: String,
    /// Layar bawaan laptop/tablet.
    pub internal: bool,
    pub primary: bool,
    /// Posisi & ukuran (px) di desktop virtual.
    pub left: i32,
    pub top: i32,
    pub width: i32,
    pub height: i32,
    /// `HMONITOR` sebagai angka; hanya berlaku sampai susunan layar berubah.
    pub handle: isize,
}

/// Cari monitor pilihan: id persis → nama GDI / nama model → model yang sama di port lain
/// (bila hanya satu). `None` = sedang tidak tersambung.
pub fn find<'a>(monitors: &'a [Monitor], wanted: &str) -> Option<&'a Monitor> {
    let eq = |a: &str| !a.is_empty() && a.eq_ignore_ascii_case(wanted);
    if let Some(m) = monitors.iter().find(|m| eq(&m.id)) {
        return Some(m);
    }
    if let Some(m) = monitors.iter().find(|m| eq(&m.device) || eq(&m.name)) {
        return Some(m);
    }
    let model = wanted.split_once('#')?.0;
    let mut same = monitors.iter().filter(|m| {
        m.id.split_once('#')
            .is_some_and(|(x, _)| x.eq_ignore_ascii_case(model))
    });
    match (same.next(), same.next()) {
        (Some(m), None) => Some(m),
        _ => None,
    }
}

/// `\\?\DISPLAY#GSM5B09#5&2f1a&0&UID4352#{guid}` → `GSM5B09#5&2f1a&0&UID4352`.
fn short_id(path: &str) -> String {
    let p = path.strip_prefix(r"\\?\").unwrap_or(path);
    let p = p.strip_prefix("DISPLAY#").unwrap_or(p);
    match p.rfind("#{") {
        Some(i) => p[..i].to_string(),
        None => p.to_string(),
    }
}

fn short_device(gdi: &str) -> &str {
    gdi.strip_prefix(r"\\.\").unwrap_or(gdi)
}

fn wide(s: &[u16]) -> String {
    let n = s.iter().position(|c| *c == 0).unwrap_or(s.len());
    String::from_utf16_lossy(&s[..n])
}

struct Target {
    /// Nama GDI lengkap sumbernya.
    source: String,
    id: String,
    name: String,
    internal: bool,
}

/// Nama & device path monitor yang aktif. Kosong bila Windows menolak (mis. sesi remote).
fn targets() -> Vec<Target> {
    let mut out = Vec::new();
    unsafe {
        let (mut np, mut nm) = (0u32, 0u32);
        if GetDisplayConfigBufferSizes(QDC_ONLY_ACTIVE_PATHS, &mut np, &mut nm) != ERROR_SUCCESS {
            return out;
        }
        let mut paths = vec![DISPLAYCONFIG_PATH_INFO::default(); np as usize];
        let mut modes = vec![DISPLAYCONFIG_MODE_INFO::default(); nm as usize];
        // Susunan layar bisa berubah di antara dua panggilan → gagal → daftar tanpa nama saja.
        if QueryDisplayConfig(
            QDC_ONLY_ACTIVE_PATHS,
            &mut np,
            paths.as_mut_ptr(),
            &mut nm,
            modes.as_mut_ptr(),
            None,
        ) != ERROR_SUCCESS
        {
            return out;
        }
        for p in &paths[..np as usize] {
            let mut source = DISPLAYCONFIG_SOURCE_DEVICE_NAME {
                header: DISPLAYCONFIG_DEVICE_INFO_HEADER {
                    r#type: DISPLAYCONFIG_DEVICE_INFO_GET_SOURCE_NAME,
                    size: size_of::<DISPLAYCONFIG_SOURCE_DEVICE_NAME>() as u32,
                    adapterId: p.sourceInfo.adapterId,
                    id: p.sourceInfo.id,
                },
                ..Default::default()
            };
            let mut target = DISPLAYCONFIG_TARGET_DEVICE_NAME {
                header: DISPLAYCONFIG_DEVICE_INFO_HEADER {
                    r#type: DISPLAYCONFIG_DEVICE_INFO_GET_TARGET_NAME,
                    size: size_of::<DISPLAYCONFIG_TARGET_DEVICE_NAME>() as u32,
                    adapterId: p.targetInfo.adapterId,
                    id: p.targetInfo.id,
                },
                ..Default::default()
            };
            if DisplayConfigGetDeviceInfo(&mut source.header) != 0
                || DisplayConfigGetDeviceInfo(&mut target.header) != 0
            {
                continue;
            }
            out.push(Target {
                source: wide(&source.viewGdiDeviceName),
                id: short_id(&wide(&target.monitorDevicePath)),
                name: wide(&target.monitorFriendlyDeviceName).trim().to_string(),
                internal: [
                    DISPLAYCONFIG_OUTPUT_TECHNOLOGY_INTERNAL,
                    DISPLAYCONFIG_OUTPUT_TECHNOLOGY_DISPLAYPORT_EMBEDDED,
                    DISPLAYCONFIG_OUTPUT_TECHNOLOGY_LVDS,
                ]
                .contains(&target.outputTechnology),
            });
        }
    }
    out
}

unsafe extern "system" fn collect(monitor: HMONITOR, _: HDC, _: *mut RECT, data: LPARAM) -> BOOL {
    unsafe { (*(data.0 as *mut Vec<HMONITOR>)).push(monitor) };
    true.into()
}

/// Monitor yang tersambung, dari kiri ke kanan.
pub fn list() -> Vec<Monitor> {
    let mut handles: Vec<HMONITOR> = Vec::new();
    unsafe {
        let _ = EnumDisplayMonitors(None, None, Some(collect), LPARAM(&mut handles as *mut _ as isize));
    }
    let targets = targets();
    let mut out: Vec<Monitor> = handles
        .into_iter()
        .filter_map(|handle| {
            let mut info = MONITORINFOEXW::default();
            info.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
            if !unsafe { GetMonitorInfoW(handle, &mut info.monitorInfo) }.as_bool() {
                return None;
            }
            let gdi = wide(&info.szDevice);
            let device = short_device(&gdi).to_string();
            let target = targets.iter().find(|t| t.source == gdi);
            let rc = info.monitorInfo.rcMonitor;
            Some(Monitor {
                id: target
                    .map(|t| t.id.clone())
                    .filter(|id| !id.is_empty())
                    .unwrap_or_else(|| device.clone()),
                name: target.map(|t| t.name.clone()).unwrap_or_default(),
                internal: target.is_some_and(|t| t.internal),
                primary: info.monitorInfo.dwFlags & MONITORINFOF_PRIMARY != 0,
                left: rc.left,
                top: rc.top,
                width: rc.right - rc.left,
                height: rc.bottom - rc.top,
                handle: handle.0 as isize,
                device,
            })
        })
        .collect();
    out.sort_by_key(|m| (m.left, m.top));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn monitor(id: &str, device: &str, name: &str) -> Monitor {
        Monitor {
            id: id.into(),
            device: device.into(),
            name: name.into(),
            internal: false,
            primary: false,
            left: 0,
            top: 0,
            width: 1920,
            height: 1080,
            handle: 0,
        }
    }

    #[test]
    fn parse_choice() {
        assert_eq!(Choice::parse(""), Choice::Primary);
        assert_eq!(Choice::parse(" Primary "), Choice::Primary);
        assert_eq!(Choice::parse("ACTIVE"), Choice::Active);
        assert_eq!(Choice::parse("DISPLAY2"), Choice::Id("DISPLAY2".into()));
    }

    #[test]
    fn short_id_drops_prefix_and_guid() {
        assert_eq!(
            short_id(r"\\?\DISPLAY#GSM5B09#5&2f1a&0&UID4352#{e6f07b5f-ee97-4a90-b076-33f57bf4eaa7}"),
            "GSM5B09#5&2f1a&0&UID4352"
        );
        assert_eq!(short_id(""), "");
        assert_eq!(short_device(r"\\.\DISPLAY1"), "DISPLAY1");
    }

    #[test]
    fn find_prefers_exact_id_then_names() {
        let list = [
            monitor("BOE0A1C#4&1&0&UID1", "DISPLAY1", ""),
            monitor("GSM5B09#5&2&0&UID2", "DISPLAY2", "LG ULTRAGEAR"),
        ];
        let id = |w: &str| find(&list, w).map(|m| m.device.as_str());
        assert_eq!(id("gsm5b09#5&2&0&uid2"), Some("DISPLAY2"));
        assert_eq!(id("DISPLAY1"), Some("DISPLAY1"));
        assert_eq!(id("lg ultragear"), Some("DISPLAY2"));
        // Nama kosong (layar laptop) tidak boleh cocok dengan apa pun.
        assert_eq!(id(""), None);
        assert_eq!(id("DEL4123#x"), None, "tidak tersambung");
    }

    #[test]
    fn same_model_on_another_port_only_when_unambiguous() {
        let one = [
            monitor("BOE0A1C#4&1&0&UID1", "DISPLAY1", ""),
            monitor("GSM5B09#5&2&0&UID2", "DISPLAY2", ""),
        ];
        assert_eq!(
            find(&one, "GSM5B09#9&9&0&UID9").map(|m| m.device.as_str()),
            Some("DISPLAY2")
        );
        // Dua monitor kembar: jangan menebak.
        let twins = [
            monitor("GSM5B09#5&2&0&UID2", "DISPLAY1", ""),
            monitor("GSM5B09#5&2&0&UID3", "DISPLAY2", ""),
        ];
        assert_eq!(find(&twins, "GSM5B09#9&9&0&UID9"), None);
        assert_eq!(
            find(&twins, "GSM5B09#5&2&0&UID3").map(|m| m.device.as_str()),
            Some("DISPLAY2")
        );
    }

    /// Di mesin mana pun yang punya layar: tepat satu monitor utama dan id tidak kosong.
    #[test]
    fn list_on_this_machine() {
        let list = list();
        if list.is_empty() {
            return; // CI tanpa layar
        }
        assert_eq!(list.iter().filter(|m| m.primary).count(), 1);
        assert!(list.iter().all(|m| !m.id.is_empty() && m.width > 0));
    }
}
