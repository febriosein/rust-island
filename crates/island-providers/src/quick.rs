//! Pengaturan cepat Windows: mode pesawat, Bluetooth, Wi-Fi, lampu malam, hotspot seluler, dan
//! mode daya.
//!
//! Semuanya berbasis event:
//! - mode pesawat & lampu malam: `RegNotifyChangeKeyValue` pada kunci registry yang dipakai
//!   Windows sendiri untuk menyimpan statusnya;
//! - Bluetooth & Wi-Fi: event `Radio.StateChanged` (WinRT);
//! - hotspot seluler: `NetworkStatusChanged`, ditambah cek tiap 4 dtk selama hotspot menyala
//!   (jumlah perangkat berubah tanpa event) dan cek cadangan tiap 60 dtk saat mati;
//! - mode daya: `PowerRegisterForEffectivePowerModeNotifications`.
//!
//! Nilai awal juga dikirim; app memakainya sebagai acuan sehingga hanya perubahan yang memicu
//! alert.

use std::ffi::c_void;
use std::sync::Arc;

use anyhow::Result;
use windows::Devices::Radios::{Radio, RadioKind, RadioState};
use windows::Foundation::TypedEventHandler;
use windows::Networking::Connectivity::{NetworkInformation, NetworkStatusChangedEventHandler};
use windows::Networking::NetworkOperators::{NetworkOperatorTetheringManager, TetheringOperationalState};
use windows::Win32::Foundation::{ERROR_SUCCESS, HANDLE, WAIT_OBJECT_0};
use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx};
use windows::Win32::System::Power::{
    EFFECTIVE_POWER_MODE, EFFECTIVE_POWER_MODE_V2, EffectivePowerModeBalanced,
    EffectivePowerModeBatterySaver, EffectivePowerModeBetterBattery, EffectivePowerModeHighPerformance,
    EffectivePowerModeMaxPerformance, PowerRegisterForEffectivePowerModeNotifications,
};
use windows::Win32::System::Registry::{
    HKEY, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_NOTIFY, KEY_READ, REG_NOTIFY_CHANGE_LAST_SET,
    RegCloseKey, RegNotifyChangeKeyValue, RegOpenKeyExW, RegQueryValueExW,
};
use windows::Win32::System::Threading::{CreateEventW, SetEvent, WaitForMultipleObjects};
use windows::core::{PCWSTR, w};

/// Mode daya efektif Windows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EffectiveMode {
    /// Penghemat baterai/energi aktif (ditangani alert penghemat energi tersendiri).
    Saver,
    Efficiency,
    Balanced,
    Performance,
    /// Mode game / mixed reality.
    Other,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum QuickEvent {
    Airplane(bool),
    Bluetooth(bool),
    Wifi(bool),
    NightLight(bool),
    Hotspot { on: bool, clients: u32 },
    PowerMode(EffectiveMode),
}

type Notify = Arc<dyn Fn(QuickEvent) + Send + Sync>;

pub struct QuickProvider;

impl QuickProvider {
    pub fn spawn(notify: impl Fn(QuickEvent) + Send + Sync + 'static) -> Self {
        let notify: Notify = Arc::new(notify);
        register_power_mode(notify.clone());
        std::thread::Builder::new()
            .name("island-quick".into())
            .spawn(move || {
                if let Err(e) = run(notify) {
                    eprintln!("[quick] provider berhenti: {e:#}");
                }
            })
            .expect("thread quick");
        Self
    }
}

const AIRPLANE_KEY: PCWSTR = w!("SYSTEM\\CurrentControlSet\\Control\\RadioManagement\\SystemRadioState");
const NIGHT_LIGHT_KEY: PCWSTR = w!(
    "Software\\Microsoft\\Windows\\CurrentVersion\\CloudStore\\Store\\DefaultAccount\\Current\\default$windows.data.bluelightreduction.bluelightreductionstate\\windows.data.bluelightreduction.bluelightreductionstate"
);

/// Kunci registry yang diawasi: event diberi sinyal saat nilainya berubah (sekali pakai, lalu
/// dipasang lagi).
struct Watch {
    key: HKEY,
    event: HANDLE,
}

impl Watch {
    fn open(root: HKEY, path: PCWSTR) -> Option<Self> {
        let mut key = HKEY::default();
        unsafe {
            if RegOpenKeyExW(root, path, None, KEY_READ | KEY_NOTIFY, &mut key) != ERROR_SUCCESS {
                return None;
            }
            let event = CreateEventW(None, false, false, None).ok()?;
            let w = Self { key, event };
            w.arm();
            Some(w)
        }
    }

    fn arm(&self) {
        unsafe {
            let _ = RegNotifyChangeKeyValue(
                self.key,
                false,
                REG_NOTIFY_CHANGE_LAST_SET,
                Some(self.event),
                true,
            );
        }
    }

    fn read(&self, name: PCWSTR) -> Option<Vec<u8>> {
        let mut len = 0u32;
        unsafe {
            if RegQueryValueExW(self.key, name, None, None, None, Some(&mut len)) != ERROR_SUCCESS {
                return None;
            }
            let mut buf = vec![0u8; len as usize];
            if RegQueryValueExW(self.key, name, None, None, Some(buf.as_mut_ptr()), Some(&mut len))
                != ERROR_SUCCESS
            {
                return None;
            }
            buf.truncate(len as usize);
            Some(buf)
        }
    }
}

impl Drop for Watch {
    fn drop(&mut self) {
        unsafe {
            let _ = RegCloseKey(self.key);
        }
    }
}

/// Mode pesawat: nilai default `SystemRadioState` = 1 saat menyala.
fn airplane(w: &Watch) -> Option<bool> {
    let data = w.read(PCWSTR::null())?;
    Some(data.first().is_some_and(|&b| b == 1))
}

/// Lampu malam: blob status `bluelightreduction`; byte ke-18 bernilai 0x15 saat menyala
/// (0x13 saat mati). Format ini tidak terdokumentasi, tapi stabil sejak Windows 10 1709.
fn night_light(w: &Watch) -> Option<bool> {
    night_light_from(&w.read(w!("Data"))?)
}

pub fn night_light_from(data: &[u8]) -> Option<bool> {
    (data.len() > 18).then(|| data[18] == 0x15)
}

fn hotspot() -> (bool, u32) {
    let state = || -> windows::core::Result<(bool, u32)> {
        let profile = NetworkInformation::GetInternetConnectionProfile()?;
        let m = NetworkOperatorTetheringManager::CreateFromConnectionProfile(&profile)?;
        let on = m.TetheringOperationalState()? == TetheringOperationalState::On;
        Ok((on, if on { m.ClientCount()? } else { 0 }))
    };
    state().unwrap_or((false, 0))
}

fn map_mode(mode: EFFECTIVE_POWER_MODE) -> EffectiveMode {
    if mode == EffectivePowerModeBatterySaver {
        EffectiveMode::Saver
    } else if mode == EffectivePowerModeBetterBattery {
        EffectiveMode::Efficiency
    } else if mode == EffectivePowerModeBalanced {
        EffectiveMode::Balanced
    } else if mode == EffectivePowerModeHighPerformance || mode == EffectivePowerModeMaxPerformance {
        EffectiveMode::Performance
    } else {
        EffectiveMode::Other
    }
}

unsafe extern "system" fn power_mode_changed(mode: EFFECTIVE_POWER_MODE, context: *const c_void) {
    // SAFETY: `context` adalah `Box<Notify>` yang sengaja dibocorkan di `register_power_mode`
    // dan hidup selama proses.
    let notify = unsafe { &*(context as *const Notify) };
    notify(QuickEvent::PowerMode(map_mode(mode)));
}

/// Callback dipanggil Windows di thread pool, sekali saat mendaftar (nilai awal) lalu tiap
/// perubahan.
fn register_power_mode(notify: Notify) {
    let context = Box::into_raw(Box::new(notify)) as *const c_void;
    let mut handle = std::ptr::null_mut();
    let result = unsafe {
        PowerRegisterForEffectivePowerModeNotifications(
            EFFECTIVE_POWER_MODE_V2,
            Some(power_mode_changed),
            Some(context),
            &mut handle,
        )
    };
    if let Err(e) = result {
        eprintln!("[quick] mode daya tidak tersedia: {e}");
    }
}

#[derive(Default, PartialEq)]
struct Snapshot {
    airplane: Option<bool>,
    night: Option<bool>,
    bluetooth: Option<bool>,
    wifi: Option<bool>,
    hotspot: (bool, u32),
}

fn run(notify: Notify) -> Result<()> {
    unsafe { CoInitializeEx(None, COINIT_MULTITHREADED).ok()? };
    let air = Watch::open(HKEY_LOCAL_MACHINE, AIRPLANE_KEY);
    let night = Watch::open(HKEY_CURRENT_USER, NIGHT_LIGHT_KEY);
    let wake = unsafe { CreateEventW(None, false, false, None)? };
    let wake_raw = wake.0 as isize;
    let ping = move || unsafe {
        let _ = SetEvent(HANDLE(wake_raw as *mut c_void));
    };

    // Radio Bluetooth & Wi-Fi: tiap perubahan membangunkan thread ini.
    let radios: Vec<(RadioKind, Radio)> = Radio::GetRadiosAsync()
        .and_then(|op| op.join())
        .map(|list| {
            list.into_iter()
                .filter_map(|r| r.Kind().ok().map(|k| (k, r)))
                .filter(|(k, _)| *k == RadioKind::Bluetooth || *k == RadioKind::WiFi)
                .collect()
        })
        .unwrap_or_default();
    for (_, r) in &radios {
        let _ = r.StateChanged(&TypedEventHandler::new(move |_, _| {
            ping();
            Ok(())
        }));
    }
    let radio_on = |kind: RadioKind| {
        radios
            .iter()
            .filter(|(k, _)| *k == kind)
            .find_map(|(_, r)| r.State().ok())
            .map(|s| s == RadioState::On)
    };
    let _net = NetworkInformation::NetworkStatusChanged(&NetworkStatusChangedEventHandler::new(move |_| {
        ping();
        Ok(())
    }));

    let snapshot = || Snapshot {
        airplane: air.as_ref().and_then(airplane),
        night: night.as_ref().and_then(night_light),
        bluetooth: radio_on(RadioKind::Bluetooth),
        wifi: radio_on(RadioKind::WiFi),
        hotspot: hotspot(),
    };
    let mut last = Snapshot::default();
    let mut first = true;
    let mut handles = vec![wake];
    handles.extend(air.iter().map(|w| w.event));
    handles.extend(night.iter().map(|w| w.event));
    loop {
        let now = snapshot();
        let changed = |a: Option<bool>, b: Option<bool>| b.is_some() && (first || a != b);
        if changed(last.airplane, now.airplane) {
            notify(QuickEvent::Airplane(now.airplane.unwrap_or(false)));
        }
        if changed(last.night, now.night) {
            notify(QuickEvent::NightLight(now.night.unwrap_or(false)));
        }
        if changed(last.bluetooth, now.bluetooth) {
            notify(QuickEvent::Bluetooth(now.bluetooth.unwrap_or(false)));
        }
        if changed(last.wifi, now.wifi) {
            notify(QuickEvent::Wifi(now.wifi.unwrap_or(false)));
        }
        if first || now.hotspot != last.hotspot {
            notify(QuickEvent::Hotspot {
                on: now.hotspot.0,
                clients: now.hotspot.1,
            });
        }
        first = false;
        let timeout = if now.hotspot.0 { 4_000 } else { 60_000 };
        last = now;
        let r = unsafe { WaitForMultipleObjects(&handles, false, timeout) };
        // Pasang lagi pengawas registry yang baru saja memberi sinyal (sekali pakai).
        let index = r.0.wrapping_sub(WAIT_OBJECT_0.0) as usize;
        if index > 0 && index < handles.len() {
            let fired = handles[index];
            for w in air.iter().chain(night.iter()) {
                if w.event == fired {
                    w.arm();
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn night_light_blob() {
        // Contoh nyata dari Windows 11 (mati): byte ke-18 = 0x13.
        let off = [
            0x43, 0x42, 0x01, 0x00, 0x0A, 0x02, 0x01, 0x00, 0x2A, 0x06, 0x81, 0xA4, 0x9B, 0xD9, 0x06, 0x2A,
            0x2B, 0x0E, 0x13, 0x43, 0x42, 0x01, 0x00, 0xD0, 0x0A,
        ];
        assert_eq!(night_light_from(&off), Some(false));
        let mut on = off;
        on[18] = 0x15;
        assert_eq!(night_light_from(&on), Some(true));
        assert_eq!(night_light_from(&off[..10]), None);
    }

    #[test]
    fn power_modes_map() {
        assert_eq!(
            map_mode(EffectivePowerModeBetterBattery),
            EffectiveMode::Efficiency
        );
        assert_eq!(
            map_mode(EffectivePowerModeMaxPerformance),
            EffectiveMode::Performance
        );
        assert_eq!(map_mode(EffectivePowerModeBatterySaver), EffectiveMode::Saver);
    }
}
