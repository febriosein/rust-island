//! HUD sistem: volume & mute, mikrofon, perangkat output audio, jaringan.
//! (Brightness dan daya datang lewat notifikasi power setting di jendela island.)
//!
//! Semua event-driven (callback COM / event WinRT); tidak ada polling.
//! Nilai awal saat startup tidak memicu alert — hanya perubahan.

use std::sync::Arc;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::time::{Duration, Instant};

use anyhow::{Context, Result};
use island_core::alert::friendly_device_name;
use windows::Networking::Connectivity::{
    NetworkConnectivityLevel, NetworkInformation, NetworkStatusChangedEventHandler,
};
use windows::Win32::Devices::FunctionDiscovery::PKEY_Device_FriendlyName;
use windows::Win32::Foundation::PROPERTYKEY;
use windows::Win32::Media::Audio::Endpoints::{
    IAudioEndpointVolume, IAudioEndpointVolumeCallback, IAudioEndpointVolumeCallback_Impl,
};
use windows::Win32::Media::Audio::{
    AUDIO_VOLUME_NOTIFICATION_DATA, DEVICE_STATE, EDataFlow, ERole, IMMDevice, IMMDeviceEnumerator,
    IMMNotificationClient, IMMNotificationClient_Impl, MMDeviceEnumerator, PKEY_AudioEndpoint_FormFactor,
    eCapture, eConsole, eRender,
};
use windows::Win32::System::Com::{
    CLSCTX_ALL, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, STGM_READ,
};
use windows::core::{PCWSTR, implement};

#[derive(Clone, Debug, PartialEq)]
pub enum SystemEvent {
    Volume {
        level: f32,
        muted: bool,
    },
    Mic {
        muted: bool,
    },
    OutputDevice {
        name: String,
        headphones: bool,
    },
    Network {
        connected: bool,
        wifi: bool,
        name: String,
    },
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum SystemCommand {
    /// Ubah volume relatif (mis. +0.02 per notch scroll).
    VolumeStep(f32),
}

enum Msg {
    Command(SystemCommand),
    RenderChanged,
    CaptureChanged,
    Volume(f32, bool),
    Mic(bool),
    Network,
}

type Notify = Arc<dyn Fn(SystemEvent) + Send + Sync>;

pub struct SystemProvider {
    tx: Sender<Msg>,
}

impl SystemProvider {
    pub fn spawn(notify: impl Fn(SystemEvent) + Send + Sync + 'static) -> Self {
        let notify: Notify = Arc::new(notify);
        let (tx, rx) = channel();
        let tx_events = tx.clone();
        std::thread::Builder::new()
            .name("island-system".into())
            .spawn(move || {
                if let Err(e) = run(rx, tx_events, notify) {
                    eprintln!("[system] provider berhenti: {e:#}");
                }
            })
            .expect("thread system");
        Self { tx }
    }

    pub fn send(&self, cmd: SystemCommand) {
        let _ = self.tx.send(Msg::Command(cmd));
    }
}

// ------------------------------------------------------------------ callback COM

#[implement(IAudioEndpointVolumeCallback)]
struct VolumeCallback {
    tx: Sender<Msg>,
    capture: bool,
}

impl IAudioEndpointVolumeCallback_Impl for VolumeCallback_Impl {
    fn OnNotify(&self, data: *mut AUDIO_VOLUME_NOTIFICATION_DATA) -> windows::core::Result<()> {
        if let Some(d) = unsafe { data.as_ref() } {
            let muted = d.bMuted.as_bool();
            let _ = self.tx.send(if self.capture {
                Msg::Mic(muted)
            } else {
                Msg::Volume(d.fMasterVolume, muted)
            });
        }
        Ok(())
    }
}

#[implement(IMMNotificationClient)]
struct DeviceWatcher {
    tx: Sender<Msg>,
}

impl IMMNotificationClient_Impl for DeviceWatcher_Impl {
    fn OnDeviceStateChanged(&self, _id: &PCWSTR, _state: DEVICE_STATE) -> windows::core::Result<()> {
        Ok(())
    }
    fn OnDeviceAdded(&self, _id: &PCWSTR) -> windows::core::Result<()> {
        Ok(())
    }
    fn OnDeviceRemoved(&self, _id: &PCWSTR) -> windows::core::Result<()> {
        Ok(())
    }
    fn OnDefaultDeviceChanged(
        &self,
        flow: EDataFlow,
        role: ERole,
        _id: &PCWSTR,
    ) -> windows::core::Result<()> {
        // Dikirim sekali per peran; cukup tanggapi peran "console".
        if role == eConsole {
            let _ = self.tx.send(if flow == eRender {
                Msg::RenderChanged
            } else if flow == eCapture {
                Msg::CaptureChanged
            } else {
                return Ok(());
            });
        }
        Ok(())
    }
    fn OnPropertyValueChanged(&self, _id: &PCWSTR, _key: &PROPERTYKEY) -> windows::core::Result<()> {
        Ok(())
    }
}

// ------------------------------------------------------------------ endpoint audio

struct Endpoint {
    volume: IAudioEndpointVolume,
    callback: IAudioEndpointVolumeCallback,
    level: f32,
    muted: bool,
}

impl Drop for Endpoint {
    fn drop(&mut self) {
        unsafe {
            let _ = self.volume.UnregisterControlChangeNotify(&self.callback);
        }
    }
}

fn device_info(device: &IMMDevice) -> (String, bool) {
    unsafe {
        let Ok(store) = device.OpenPropertyStore(STGM_READ) else {
            return (String::new(), false);
        };
        let name = store
            .GetValue(&PKEY_Device_FriendlyName)
            .map(|v| v.to_string())
            .unwrap_or_default();
        // EndpointFormFactor: Headphones = 3, Headset = 5.
        let form = store
            .GetValue(&PKEY_AudioEndpoint_FormFactor)
            .ok()
            .and_then(|v| u32::try_from(&v).ok());
        (friendly_device_name(&name), matches!(form, Some(3) | Some(5)))
    }
}

fn open_endpoint(
    enumerator: &IMMDeviceEnumerator,
    flow: EDataFlow,
    tx: &Sender<Msg>,
) -> Result<(Endpoint, String, bool)> {
    unsafe {
        let device = enumerator.GetDefaultAudioEndpoint(flow, eConsole)?;
        let (name, headphones) = device_info(&device);
        let volume: IAudioEndpointVolume = device.Activate(CLSCTX_ALL, None)?;
        let callback: IAudioEndpointVolumeCallback = VolumeCallback {
            tx: tx.clone(),
            capture: flow == eCapture,
        }
        .into();
        volume.RegisterControlChangeNotify(&callback)?;
        let level = volume.GetMasterVolumeLevelScalar()?;
        let muted = volume.GetMute()?.as_bool();
        Ok((
            Endpoint {
                volume,
                callback,
                level,
                muted,
            },
            name,
            headphones,
        ))
    }
}

// ------------------------------------------------------------------ jaringan

#[derive(Clone, Debug, PartialEq)]
struct NetState {
    connected: bool,
    wifi: bool,
    name: String,
}

/// Nama Wi-Fi yang sedang dipakai; kosong bila tidak lewat Wi-Fi atau tidak diketahui.
pub fn wifi_name() -> String {
    Some(network_state())
        .filter(|n| n.wifi)
        .map_or_else(String::new, |n| n.name)
}

fn network_state() -> NetState {
    let Ok(profile) = NetworkInformation::GetInternetConnectionProfile() else {
        return NetState {
            connected: false,
            wifi: false,
            name: String::new(),
        };
    };
    let level = profile
        .GetNetworkConnectivityLevel()
        .unwrap_or(NetworkConnectivityLevel::None);
    let connected = level == NetworkConnectivityLevel::InternetAccess
        || level == NetworkConnectivityLevel::ConstrainedInternetAccess;
    let wifi = profile.IsWlanConnectionProfile().unwrap_or(false);
    // SSID bisa butuh izin lokasi (Windows 11 24H2+); nama profil biasanya sama.
    let ssid = wifi
        .then(|| {
            profile
                .WlanConnectionProfileDetails()
                .and_then(|d| d.GetConnectedSsid())
                .ok()
        })
        .flatten()
        .map(|s| s.to_string_lossy())
        .filter(|s| !s.is_empty());
    let name = ssid.unwrap_or_else(|| {
        profile
            .ProfileName()
            .map(|s| s.to_string_lossy())
            .unwrap_or_default()
    });
    NetState {
        connected,
        wifi,
        name,
    }
}

// ------------------------------------------------------------------ loop utama

fn run(rx: Receiver<Msg>, tx: Sender<Msg>, notify: Notify) -> Result<()> {
    unsafe { CoInitializeEx(None, COINIT_MULTITHREADED).ok()? };
    let enumerator: IMMDeviceEnumerator = unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)? };
    let watcher: IMMNotificationClient = DeviceWatcher { tx: tx.clone() }.into();
    unsafe { enumerator.RegisterEndpointNotificationCallback(&watcher)? };

    let mut render = open_endpoint(&enumerator, eRender, &tx).ok();
    let mut capture = open_endpoint(&enumerator, eCapture, &tx).ok();

    let t = tx.clone();
    let _net_token =
        NetworkInformation::NetworkStatusChanged(&NetworkStatusChangedEventHandler::new(move |_| {
            let _ = t.send(Msg::Network);
            Ok(())
        }))
        .context("NetworkStatusChanged")?;
    let mut net_last = network_state();
    let mut net_due: Option<Instant> = None;

    loop {
        let timeout = net_due.map_or(Duration::from_secs(3600), |d| {
            d.saturating_duration_since(Instant::now())
        });
        let msg = match rx.recv_timeout(timeout) {
            Ok(m) => Some(m),
            Err(RecvTimeoutError::Timeout) => None,
            Err(RecvTimeoutError::Disconnected) => return Ok(()),
        };
        match msg {
            Some(Msg::Command(SystemCommand::VolumeStep(delta))) => {
                if let Some((ep, _, _)) = &render {
                    unsafe {
                        let current = ep.volume.GetMasterVolumeLevelScalar().unwrap_or(ep.level);
                        if delta > 0.0 && ep.volume.GetMute().map(|m| m.as_bool()).unwrap_or(false) {
                            let _ = ep.volume.SetMute(false, std::ptr::null());
                        }
                        let _ = ep
                            .volume
                            .SetMasterVolumeLevelScalar((current + delta).clamp(0.0, 1.0), std::ptr::null());
                    }
                }
            }
            Some(Msg::RenderChanged) => {
                render = open_endpoint(&enumerator, eRender, &tx).ok();
                if let Some((_, name, headphones)) = &render {
                    notify(SystemEvent::OutputDevice {
                        name: name.clone(),
                        headphones: *headphones,
                    });
                }
            }
            Some(Msg::CaptureChanged) => capture = open_endpoint(&enumerator, eCapture, &tx).ok(),
            Some(Msg::Volume(level, muted)) => {
                if let Some((ep, _, _)) = &mut render
                    && ((ep.level - level).abs() > 0.004 || ep.muted != muted)
                {
                    ep.level = level;
                    ep.muted = muted;
                    notify(SystemEvent::Volume { level, muted });
                }
            }
            Some(Msg::Mic(muted)) => {
                if let Some((ep, _, _)) = &mut capture
                    && ep.muted != muted
                {
                    ep.muted = muted;
                    notify(SystemEvent::Mic { muted });
                }
            }
            // Status jaringan sering "berkedip" saat berpindah; tunggu stabil dulu.
            Some(Msg::Network) => net_due = Some(Instant::now() + Duration::from_millis(1200)),
            None => {}
        }
        if net_due.is_some_and(|d| Instant::now() >= d) {
            net_due = None;
            let state = network_state();
            if state != net_last {
                notify(SystemEvent::Network {
                    connected: state.connected,
                    wifi: state.wifi,
                    name: state.name.clone(),
                });
                net_last = state;
            }
        }
    }
}
