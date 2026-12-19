//! Sesi Focus Windows 11 (Jam → Sesi fokus) lewat `FocusSessionManager`.
//!
//! API ini tersedia untuk app Win32 tanpa identity (dicek di Fase 5: `IsSupported = True`).
//! Event `IsFocusActiveChanged` dipakai bila bisa; bila mendaftar handler gagal, status
//! diperiksa tiap 2 dtk.

use std::sync::Arc;
use std::time::Duration;

use anyhow::{Result, bail};
use windows::Foundation::TypedEventHandler;
use windows::UI::Shell::FocusSessionManager;
use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx};

pub struct FocusProvider;

impl FocusProvider {
    /// `notify(active)` dipanggil saat status berubah, juga sekali di awal.
    pub fn spawn(notify: impl Fn(bool) + Send + Sync + 'static) -> Self {
        std::thread::Builder::new()
            .name("island-focus".into())
            .spawn(move || {
                if let Err(e) = run(Arc::new(notify)) {
                    eprintln!("[focus] tidak tersedia: {e:#}");
                }
            })
            .expect("thread focus");
        Self
    }
}

fn run(notify: Arc<dyn Fn(bool) + Send + Sync>) -> Result<()> {
    unsafe { CoInitializeEx(None, COINIT_MULTITHREADED).ok()? };
    if !FocusSessionManager::IsSupported()? {
        bail!("FocusSessionManager tidak didukung");
    }
    let manager = FocusSessionManager::GetDefault()?;
    let mut last = manager.IsFocusActive()?;
    notify(last);
    let handler = {
        let notify = notify.clone();
        TypedEventHandler::<FocusSessionManager, windows_core::IInspectable>::new(move |m, _| {
            if let Some(m) = m.as_ref() {
                notify(m.IsFocusActive()?);
            }
            Ok(())
        })
    };
    if manager.IsFocusActiveChanged(&handler).is_ok() {
        // Event aktif: thread cukup tetap hidup agar manager & handler tidak dilepas.
        loop {
            std::thread::park();
        }
    }
    loop {
        std::thread::sleep(Duration::from_secs(2));
        let now = manager.IsFocusActive()?;
        if now != last {
            notify(now);
            last = now;
        }
    }
}
