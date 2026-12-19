//! Lapisan platform Win32: jendela visual (tembus klik) + jendela hit (menerima klik),
//! input mouse, hotkey, deteksi fullscreen, perubahan layar/DPI, dan menu konteks.

use std::cell::{Cell, RefCell};

use anyhow::{Context, Result};
use island_config::HotkeySpec;
use island_core::shape::{CANVAS_H, CANVAS_W};
use island_core::{LockKey, Rect};
use windows::Win32::Foundation::{COLORREF, HANDLE, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Gdi::{
    CombineRgn, CreateEllipticRgn, CreateRoundRectRgn, DeleteObject, GetMonitorInfoW, HMONITOR,
    MONITOR_DEFAULTTOPRIMARY, MONITORINFO, MonitorFromPoint, MonitorFromWindow, RGN_OR, SetWindowRgn,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Power::{
    GetSystemPowerStatus, HPOWERNOTIFY, POWERBROADCAST_SETTING, RegisterPowerSettingNotification,
    SYSTEM_POWER_STATUS, UnregisterPowerSettingNotification,
};
use windows::Win32::System::RemoteDesktop::{
    NOTIFY_FOR_THIS_SESSION, WTSRegisterSessionNotification, WTSUnRegisterSessionNotification,
};
use windows::Win32::System::SystemServices::{
    GUID_ACDC_POWER_SOURCE, GUID_BATTERY_PERCENTAGE_REMAINING, GUID_POWER_SAVING_STATUS,
    GUID_VIDEO_CURRENT_MONITOR_BRIGHTNESS,
};
use windows::Win32::UI::Accessibility::{
    HCF_HIGHCONTRASTON, HIGHCONTRASTW, HWINEVENTHOOK, SetWinEventHook, UnhookWinEvent,
};
use windows::Win32::UI::HiDpi::{
    DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, GetDpiForMonitor, MDT_EFFECTIVE_DPI,
    SetProcessDpiAwarenessContext,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyState, MOD_ALT, MOD_CONTROL, MOD_NOREPEAT, MOD_SHIFT, MOD_WIN, RegisterHotKey, ReleaseCapture,
    SetCapture, TME_LEAVE, TRACKMOUSEEVENT, TrackMouseEvent, UnregisterHotKey, VK_CAPITAL, VK_NUMLOCK,
};
use windows::Win32::UI::Input::{
    GetRawInputData, HRAWINPUT, RAWINPUT, RAWINPUTDEVICE, RAWINPUTHEADER, RID_INPUT, RIDEV_INPUTSINK,
    RIM_TYPEKEYBOARD, RegisterRawInputDevices,
};
use windows::Win32::UI::Shell::{
    ABM_NEW, ABM_REMOVE, APPBARDATA, NIN_SELECT, QUNS_PRESENTATION_MODE, QUNS_RUNNING_D3D_FULL_SCREEN,
    SHAppBarMessage, SHQueryUserNotificationState,
};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{HSTRING, PCWSTR, w};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Button {
    Left,
    Right,
    Middle,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hotkey {
    Quit,
    Stopwatch,
    Expand,
    Debug,
    Timer,
}

#[derive(Clone, Debug, PartialEq)]
pub enum UiEvent {
    /// Koordinat klien jendela hit (px).
    Down(Button, i32, i32),
    Up(Button, i32, i32),
    Move(i32, i32),
    Leave,
    Hotkey(Hotkey),
    /// Jendela aktif berganti / app fullscreen dibuka/ditutup → periksa ulang fullscreen.
    Foreground,
    DisplayChanged,
    SettingsChanged,
    /// Provider mengirim data (lihat antrean di main).
    Wake,
    /// Roda mouse di atas island (kelipatan 120 per notch).
    Wheel(i32),
    /// Status daya berubah (charger, persen baterai, penghemat energi).
    Power,
    /// Brightness layar internal (0..100) dari power setting.
    Brightness(u32),
    /// Sesi Windows dibuka (setelah lock screen).
    Unlocked,
    KeyLock(LockKey, bool),
    /// File sedang diseret di atas island (masuk/keluar).
    DropHover(bool),
    /// File dilepas di island.
    DropFiles(Vec<std::path::PathBuf>),
    /// Ikon tray diklik.
    Tray(Button),
    /// Explorer dimulai ulang: pasang ikon tray lagi.
    TaskbarCreated,
    /// Instance kedua dijalankan → buka Settings.
    OpenSettings,
}

/// Item menu konteks; `id` 0 = pemisah.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MenuItem {
    pub id: u32,
    pub text: String,
    pub checked: bool,
}

impl MenuItem {
    pub fn new(id: u32, text: impl Into<String>) -> Self {
        Self {
            id,
            text: text.into(),
            checked: false,
        }
    }

    pub fn checked(mut self, on: bool) -> Self {
        self.checked = on;
        self
    }

    pub fn separator() -> Self {
        Self::new(0, "")
    }
}

pub const WM_APP_WAKE: u32 = WM_APP + 1;
const WM_APP_APPBAR: u32 = WM_APP + 2;
pub const WM_APP_TRAY: u32 = WM_APP + 3;
/// NIN_SELECT | NINF_KEY (Enter/Spasi pada ikon tray).
const NIN_KEYSELECT: u32 = NIN_SELECT | 1;
const WM_APP_SHOW_SETTINGS: u32 = WM_APP + 4;
// Didefinisikan di Win32_UI_Controls; disalin agar tidak menarik seluruh fitur itu.
const WM_MOUSELEAVE: u32 = 0x02A3;
const ABN_FULLSCREENAPP: usize = 2;
const WM_WTSSESSION_CHANGE: u32 = 0x02B1;
const WTS_SESSION_UNLOCK: usize = 8;
const WM_INPUT: u32 = 0x00FF;
/// GUID_ENERGY_SAVER_STATUS (Windows 11); belum ada di crate `windows`.
const GUID_ENERGY_SAVER_STATUS: windows::core::GUID =
    windows::core::GUID::from_u128(0x550e8400_e29b_41d4_a716_446655440000);

thread_local! {
    // Window procedure tidak menyentuh state aplikasi secara langsung (hindari re-entrancy
    // saat SetWindowPos/SetWindowRgn mengirim pesan sinkron); ia hanya mengantre event.
    static EVENTS: RefCell<Vec<UiEvent>> = const { RefCell::new(Vec::new()) };
    static TRACKING: Cell<bool> = const { Cell::new(false) };
    // Hotkey terdaftar: (id RegisterHotKey, aksi).
    static HOTKEY_IDS: RefCell<Vec<(i32, Hotkey)>> = const { RefCell::new(Vec::new()) };
    // Pesan "TaskbarCreated" (Explorer restart → ikon tray dipasang lagi).
    static TASKBAR_CREATED: Cell<u32> = const { Cell::new(0) };
    // Status Caps/Num Lock dilacak sendiri: GetKeyState dari thread latar tidak andal.
    static CAPS: Cell<bool> = const { Cell::new(false) };
    static NUM: Cell<bool> = const { Cell::new(false) };
    static CAPS_DOWN: Cell<bool> = const { Cell::new(false) };
    static NUM_DOWN: Cell<bool> = const { Cell::new(false) };
}

/// Status daya saat ini.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PowerStatus {
    pub battery: bool,
    pub ac: bool,
    pub percent: Option<u8>,
    pub saver: bool,
}

pub fn power_status() -> PowerStatus {
    let mut s = SYSTEM_POWER_STATUS::default();
    if unsafe { GetSystemPowerStatus(&mut s) }.is_err() {
        return PowerStatus {
            battery: false,
            ac: true,
            percent: None,
            saver: false,
        };
    }
    PowerStatus {
        // BatteryFlag 128 = tidak ada baterai, 255 = tidak diketahui.
        battery: s.BatteryFlag != 128 && s.BatteryFlag != 255,
        ac: s.ACLineStatus == 1,
        percent: (s.BatteryLifePercent <= 100).then_some(s.BatteryLifePercent),
        saver: s.SystemStatusFlag == 1,
    }
}

/// Toggle Caps/Num Lock dari event Raw Input (abaikan auto-repeat saat ditahan).
fn handle_raw_input(lparam: LPARAM) {
    unsafe {
        let mut raw: RAWINPUT = std::mem::zeroed();
        let mut size = size_of::<RAWINPUT>() as u32;
        let n = GetRawInputData(
            HRAWINPUT(lparam.0 as *mut _),
            RID_INPUT,
            Some(&mut raw as *mut _ as *mut _),
            &mut size,
            size_of::<RAWINPUTHEADER>() as u32,
        );
        if n == u32::MAX || raw.header.dwType != RIM_TYPEKEYBOARD.0 {
            return;
        }
        let kb = raw.data.keyboard;
        let (key, on, down) = match kb.VKey {
            v if v == VK_CAPITAL.0 => (LockKey::Caps, &CAPS, &CAPS_DOWN),
            v if v == VK_NUMLOCK.0 => (LockKey::Num, &NUM, &NUM_DOWN),
            _ => return,
        };
        let pressed = (kb.Flags as u32 & RI_KEY_BREAK) == 0;
        let was_down = down.with(|d| d.replace(pressed));
        if pressed && !was_down {
            let state = on.with(|s| {
                s.set(!s.get());
                s.get()
            });
            push(UiEvent::KeyLock(key, state));
        }
    }
}

pub fn take_events() -> Vec<UiEvent> {
    EVENTS.with(|e| std::mem::take(&mut *e.borrow_mut()))
}

fn push(event: UiEvent) {
    EVENTS.with(|e| e.borrow_mut().push(event));
}

/// Untuk callback COM (drop target) yang berjalan di UI thread.
pub fn push_event(event: UiEvent) {
    push(event);
}

pub fn init_dpi_awareness() {
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    }
}

/// `true` jika tema kontras tinggi Windows aktif.
pub fn high_contrast() -> bool {
    let mut hc = HIGHCONTRASTW {
        cbSize: size_of::<HIGHCONTRASTW>() as u32,
        ..Default::default()
    };
    unsafe {
        let _ = SystemParametersInfoW(
            SPI_GETHIGHCONTRAST,
            hc.cbSize,
            Some(&mut hc as *mut _ as *mut _),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        );
    }
    hc.dwFlags.contains(HCF_HIGHCONTRASTON)
}

/// Island lain sudah berjalan: minta ia membuka Settings. `true` jika pesan terkirim.
pub fn signal_running_instance() -> bool {
    unsafe {
        match FindWindowW(VISUAL_CLASS, None) {
            Ok(hwnd) if !hwnd.is_invalid() => {
                PostMessageW(Some(hwnd), WM_APP_SHOW_SETTINGS, WPARAM(0), LPARAM(0)).is_ok()
            }
            _ => false,
        }
    }
}

/// `true` jika "Animation effects" Windows dimatikan (aksesibilitas).
pub fn reduced_motion() -> bool {
    let mut enabled = windows::core::BOOL(1);
    unsafe {
        let _ = SystemParametersInfoW(
            SPI_GETCLIENTAREAANIMATION,
            0,
            Some(&mut enabled as *mut _ as *mut _),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        );
    }
    !enabled.as_bool()
}

const VISUAL_CLASS: PCWSTR = w!("DynamicIsland.Visual");
const HIT_CLASS: PCWSTR = w!("DynamicIsland.Hit");

struct Placement {
    monitor: HMONITOR,
    monitor_rect: RECT,
    origin: (i32, i32),
    size: (u32, u32),
    scale: f32,
}

fn primary_placement() -> Result<Placement> {
    unsafe {
        let monitor = MonitorFromPoint(POINT { x: 0, y: 0 }, MONITOR_DEFAULTTOPRIMARY);
        let mut info = MONITORINFO {
            cbSize: size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        GetMonitorInfoW(monitor, &mut info)
            .ok()
            .context("GetMonitorInfoW")?;
        let (mut dpi_x, mut dpi_y) = (96, 96);
        GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dpi_x, &mut dpi_y)?;
        let scale = dpi_x as f32 / 96.0;
        let size = (
            (CANVAS_W * scale).round() as u32,
            (CANVAS_H * scale).round() as u32,
        );
        let rc = info.rcMonitor;
        let origin = (rc.left + ((rc.right - rc.left) - size.0 as i32) / 2, rc.top);
        Ok(Placement {
            monitor,
            monitor_rect: rc,
            origin,
            size,
            scale,
        })
    }
}

/// Bentuk area klik dalam DIP kanvas.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HitShape {
    pub pill: Rect,
    pub radius: f32,
    pub bubble: Option<Rect>,
}

pub struct IslandWindows {
    pub visual: HWND,
    hit: HWND,
    placement: Placement,
    hit_origin: (i32, i32),
    last_hit: Option<[i32; 9]>,
    hook: HWINEVENTHOOK,
    power: Vec<HPOWERNOTIFY>,
    hidden: bool,
}

impl IslandWindows {
    pub fn create() -> Result<Self> {
        unsafe {
            let instance = GetModuleHandleW(None)?.into();
            for class in [VISUAL_CLASS, HIT_CLASS] {
                let wc = WNDCLASSEXW {
                    cbSize: size_of::<WNDCLASSEXW>() as u32,
                    lpfnWndProc: Some(wndproc),
                    hInstance: instance,
                    hCursor: LoadCursorW(None, IDC_ARROW)?,
                    lpszClassName: class,
                    ..Default::default()
                };
                if RegisterClassExW(&wc) == 0 {
                    anyhow::bail!("RegisterClassExW gagal");
                }
            }
            let placement = primary_placement()?;
            let (x, y) = placement.origin;
            let (cw, ch) = placement.size;

            // Jendela visual: tembus klik total; isinya dari DirectComposition.
            let visual = CreateWindowExW(
                WS_EX_TOPMOST
                    | WS_EX_TOOLWINDOW
                    | WS_EX_NOACTIVATE
                    | WS_EX_NOREDIRECTIONBITMAP
                    | WS_EX_LAYERED
                    | WS_EX_TRANSPARENT,
                VISUAL_CLASS,
                w!("Dynamic Island"),
                WS_POPUP,
                x,
                y,
                cw as i32,
                ch as i32,
                None,
                None,
                Some(instance),
                None,
            )
            .context("CreateWindowExW (visual)")?;
            SetLayeredWindowAttributes(visual, COLORREF(0), 255, LWA_ALPHA)
                .context("SetLayeredWindowAttributes")?;

            // Jendela hit: tak terlihat, mengikuti bentuk pil, menerima mouse.
            let hit = CreateWindowExW(
                WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_NOREDIRECTIONBITMAP,
                HIT_CLASS,
                w!("Dynamic Island Hit"),
                WS_POPUP,
                x,
                y,
                1,
                1,
                None,
                None,
                Some(instance),
                None,
            )
            .context("CreateWindowExW (hit)")?;

            TASKBAR_CREATED.set(RegisterWindowMessageW(w!("TaskbarCreated")));

            // Notifikasi app fullscreen dari shell (tanpa memesan ruang layar).
            let mut abd = APPBARDATA {
                cbSize: size_of::<APPBARDATA>() as u32,
                hWnd: visual,
                uCallbackMessage: WM_APP_APPBAR,
                ..Default::default()
            };
            SHAppBarMessage(ABM_NEW, &mut abd);

            // Jendela aktif berganti → cek fullscreen & tegaskan ulang topmost.
            let hook = SetWinEventHook(
                EVENT_SYSTEM_FOREGROUND,
                EVENT_SYSTEM_FOREGROUND,
                None,
                Some(foreground_hook),
                0,
                0,
                WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS,
            );

            // Notifikasi daya: charger, persen baterai, battery saver, energy saver (Win11).
            let power = [
                GUID_ACDC_POWER_SOURCE,
                GUID_BATTERY_PERCENTAGE_REMAINING,
                GUID_POWER_SAVING_STATUS,
                GUID_ENERGY_SAVER_STATUS,
                GUID_VIDEO_CURRENT_MONITOR_BRIGHTNESS,
            ]
            .iter()
            .filter_map(|g| {
                RegisterPowerSettingNotification(HANDLE(visual.0), g, DEVICE_NOTIFY_WINDOW_HANDLE).ok()
            })
            .collect();

            // Unlock sesi (animasi gembok ala Face ID).
            let _ = WTSRegisterSessionNotification(visual, NOTIFY_FOR_THIS_SESSION);

            // Caps/Num Lock lewat Raw Input (pasif, tanpa hook). Privasi: hanya tombol
            // Caps Lock & Num Lock yang diperiksa; tombol lain langsung diabaikan.
            let keyboard = RAWINPUTDEVICE {
                usUsagePage: 0x01,
                usUsage: 0x06,
                dwFlags: RIDEV_INPUTSINK,
                hwndTarget: visual,
            };
            let _ = RegisterRawInputDevices(&[keyboard], size_of::<RAWINPUTDEVICE>() as u32);
            CAPS.set((GetKeyState(VK_CAPITAL.0 as i32) & 1) != 0);
            NUM.set((GetKeyState(VK_NUMLOCK.0 as i32) & 1) != 0);

            Ok(Self {
                visual,
                hit,
                placement,
                hit_origin: (0, 0),
                last_hit: None,
                hook,
                power,
                hidden: true,
            })
        }
    }

    pub fn size(&self) -> (u32, u32) {
        self.placement.size
    }

    /// Jendela tak terlihat yang menerima input (juga drop target & pemilik panel Bagikan).
    pub fn hit_hwnd(&self) -> HWND {
        self.hit
    }

    /// Daftarkan ulang hotkey global. Mengembalikan teks hotkey yang gagal (dipakai app lain).
    pub fn set_hotkeys(&self, list: &[(Hotkey, HotkeySpec)]) -> Vec<String> {
        let mut failed = Vec::new();
        HOTKEY_IDS.with(|ids| {
            let mut ids = ids.borrow_mut();
            for (id, _) in ids.drain(..) {
                unsafe {
                    let _ = UnregisterHotKey(Some(self.visual), id);
                }
            }
            for (i, (key, spec)) in list.iter().enumerate() {
                let id = i as i32 + 1;
                let mut mods = MOD_NOREPEAT;
                if spec.ctrl {
                    mods |= MOD_CONTROL;
                }
                if spec.alt {
                    mods |= MOD_ALT;
                }
                if spec.shift {
                    mods |= MOD_SHIFT;
                }
                if spec.win {
                    mods |= MOD_WIN;
                }
                if unsafe { RegisterHotKey(Some(self.visual), id, mods, spec.vk) }.is_ok() {
                    ids.push((id, *key));
                } else {
                    failed.push(spec.to_string());
                }
            }
        });
        failed
    }

    pub fn scale(&self) -> f32 {
        self.placement.scale
    }

    /// Tampilkan/sembunyikan semua jendela (disembunyikan saat app fullscreen).
    pub fn set_visible(&mut self, visible: bool) {
        if self.hidden == !visible {
            return;
        }
        self.hidden = !visible;
        let cmd = if visible { SW_SHOWNOACTIVATE } else { SW_HIDE };
        unsafe {
            let _ = ShowWindow(self.visual, cmd);
            let _ = ShowWindow(self.hit, cmd);
        }
        if visible {
            self.raise();
        }
    }

    /// Tegaskan ulang posisi paling atas (window topmost lain bisa menimpa).
    pub fn raise(&self) {
        unsafe {
            let flags = SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE;
            let _ = SetWindowPos(self.visual, Some(HWND_TOPMOST), 0, 0, 0, 0, flags);
            let _ = SetWindowPos(self.hit, Some(HWND_TOPMOST), 0, 0, 0, 0, flags);
        }
    }

    /// Ubah koordinat klien jendela hit (px) menjadi DIP kanvas.
    pub fn to_canvas(&self, x: i32, y: i32) -> (f32, f32) {
        let s = self.placement.scale;
        (
            (self.hit_origin.0 + x) as f32 / s,
            (self.hit_origin.1 + y) as f32 / s,
        )
    }

    /// Hitung ulang monitor & skala. `true` jika ukuran kanvas (px) berubah.
    pub fn reposition(&mut self) -> Result<bool> {
        let new = primary_placement()?;
        let resized = new.size != self.placement.size;
        unsafe {
            SetWindowPos(
                self.visual,
                Some(HWND_TOPMOST),
                new.origin.0,
                new.origin.1,
                new.size.0 as i32,
                new.size.1 as i32,
                SWP_NOACTIVATE,
            )?;
        }
        self.placement = new;
        self.last_hit = None;
        Ok(resized)
    }

    /// Jendela hit mengikuti bentuk; hanya memanggil Win32 jika bentuk (px) berubah.
    pub fn set_hit_shape(&mut self, shape: HitShape) {
        let s = self.placement.scale;
        let px = |v: f32| (v * s).round() as i32;
        let bounds = shape.bubble.map_or(shape.pill, |b| shape.pill.union(&b));
        let (x0, y0) = (px(bounds.x), px(bounds.y));
        let key = [
            px(shape.pill.x),
            px(shape.pill.y),
            px(shape.pill.right()),
            px(shape.pill.bottom()),
            px(shape.radius),
            shape.bubble.map_or(0, |b| px(b.x)),
            shape.bubble.map_or(0, |b| px(b.y)),
            shape.bubble.map_or(0, |b| px(b.w)),
            px(bounds.right()),
        ];
        if self.last_hit == Some(key) {
            return;
        }
        self.last_hit = Some(key);
        self.hit_origin = (x0, y0);
        unsafe {
            let _ = SetWindowPos(
                self.hit,
                Some(HWND_TOPMOST),
                self.placement.origin.0 + x0,
                self.placement.origin.1 + y0,
                (px(bounds.right()) - x0).max(1),
                (px(bounds.bottom()) - y0).max(1),
                SWP_NOACTIVATE | SWP_NOOWNERZORDER,
            );
            let d = px(shape.radius) * 2;
            let rgn = CreateRoundRectRgn(
                px(shape.pill.x) - x0,
                px(shape.pill.y) - y0,
                px(shape.pill.right()) - x0 + 1,
                px(shape.pill.bottom()) - y0 + 1,
                d,
                d,
            );
            if let Some(b) = shape.bubble {
                let circle = CreateEllipticRgn(
                    px(b.x) - x0,
                    px(b.y) - y0,
                    px(b.right()) - x0 + 1,
                    px(b.bottom()) - y0 + 1,
                );
                CombineRgn(Some(rgn), Some(rgn), Some(circle), RGN_OR);
                let _ = DeleteObject(circle.into());
            }
            if SetWindowRgn(self.hit, Some(rgn), false) == 0 {
                let _ = DeleteObject(rgn.into());
            }
        }
    }

    /// Tangkap mouse (untuk drag progress bar).
    pub fn set_capture(&self, on: bool) {
        unsafe {
            if on {
                SetCapture(self.hit);
            } else {
                let _ = ReleaseCapture();
            }
        }
    }

    /// `true` jika ada aplikasi fullscreen (game, video F11, presentasi) di monitor island.
    pub fn fullscreen_app_active(&self) -> bool {
        unsafe {
            if let Ok(state) = SHQueryUserNotificationState()
                && (state == QUNS_RUNNING_D3D_FULL_SCREEN || state == QUNS_PRESENTATION_MODE)
            {
                return true;
            }
            let fg = GetForegroundWindow();
            if fg.is_invalid() || fg == self.visual || fg == self.hit || IsZoomed(fg).as_bool() {
                return false;
            }
            let mut class = [0u16; 64];
            let n = GetClassNameW(fg, &mut class) as usize;
            let class = String::from_utf16_lossy(&class[..n]);
            if [
                "Progman",
                "WorkerW",
                "Shell_TrayWnd",
                "Windows.UI.Core.CoreWindow",
            ]
            .contains(&class.as_str())
            {
                return false;
            }
            if MonitorFromWindow(fg, MONITOR_DEFAULTTOPRIMARY) != self.placement.monitor {
                return false;
            }
            let mut r = RECT::default();
            if GetWindowRect(fg, &mut r).is_err() {
                return false;
            }
            let m = self.placement.monitor_rect;
            r.left <= m.left && r.top <= m.top && r.right >= m.right && r.bottom >= m.bottom
        }
    }

    /// Menu konteks di posisi kursor.
    pub fn popup_menu(&self, items: &[MenuItem]) -> Option<u32> {
        unsafe {
            let menu = CreatePopupMenu().ok()?;
            for item in items {
                if item.id == 0 {
                    let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());
                } else {
                    let flags = if item.checked {
                        MF_STRING | MF_CHECKED
                    } else {
                        MF_STRING
                    };
                    let _ = AppendMenuW(menu, flags, item.id as usize, &HSTRING::from(item.text.as_str()));
                }
            }
            let mut pt = POINT::default();
            let _ = GetCursorPos(&mut pt);
            let _ = SetForegroundWindow(self.hit);
            let cmd = TrackPopupMenu(
                menu,
                TPM_RETURNCMD | TPM_RIGHTBUTTON | TPM_NONOTIFY,
                pt.x,
                pt.y,
                None,
                self.hit,
                None,
            );
            let _ = PostMessageW(Some(self.hit), WM_NULL, WPARAM(0), LPARAM(0));
            let _ = DestroyMenu(menu);
            (cmd.0 != 0).then_some(cmd.0 as u32)
        }
    }
}

impl Drop for IslandWindows {
    fn drop(&mut self) {
        unsafe {
            let mut abd = APPBARDATA {
                cbSize: size_of::<APPBARDATA>() as u32,
                hWnd: self.visual,
                ..Default::default()
            };
            SHAppBarMessage(ABM_REMOVE, &mut abd);
            if !self.hook.is_invalid() {
                let _ = UnhookWinEvent(self.hook);
            }
            for h in self.power.drain(..) {
                let _ = UnregisterPowerSettingNotification(h);
            }
            let _ = WTSUnRegisterSessionNotification(self.visual);
        }
    }
}

unsafe extern "system" fn foreground_hook(
    _hook: HWINEVENTHOOK,
    _event: u32,
    _hwnd: HWND,
    _id_object: i32,
    _id_child: i32,
    _thread: u32,
    _time: u32,
) {
    push(UiEvent::Foreground);
}

fn mouse_xy(lparam: LPARAM) -> (i32, i32) {
    (
        (lparam.0 & 0xFFFF) as i16 as i32,
        ((lparam.0 >> 16) & 0xFFFF) as i16 as i32,
    )
}

extern "system" fn wndproc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    unsafe {
        match msg {
            WM_MOUSEACTIVATE => LRESULT(MA_NOACTIVATE as isize),
            WM_LBUTTONDOWN | WM_RBUTTONDOWN | WM_MBUTTONDOWN | WM_LBUTTONUP | WM_RBUTTONUP | WM_MBUTTONUP => {
                let (x, y) = mouse_xy(lparam);
                let button = match msg {
                    WM_LBUTTONDOWN | WM_LBUTTONUP => Button::Left,
                    WM_RBUTTONDOWN | WM_RBUTTONUP => Button::Right,
                    _ => Button::Middle,
                };
                let down = matches!(msg, WM_LBUTTONDOWN | WM_RBUTTONDOWN | WM_MBUTTONDOWN);
                push(if down {
                    UiEvent::Down(button, x, y)
                } else {
                    UiEvent::Up(button, x, y)
                });
                LRESULT(0)
            }
            WM_MOUSEMOVE => {
                if !TRACKING.get() {
                    let mut tme = TRACKMOUSEEVENT {
                        cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                        dwFlags: TME_LEAVE,
                        hwndTrack: hwnd,
                        dwHoverTime: 0,
                    };
                    if TrackMouseEvent(&mut tme).is_ok() {
                        TRACKING.set(true);
                    }
                }
                let (x, y) = mouse_xy(lparam);
                push(UiEvent::Move(x, y));
                LRESULT(0)
            }
            WM_MOUSELEAVE => {
                TRACKING.set(false);
                push(UiEvent::Leave);
                LRESULT(0)
            }
            WM_HOTKEY => {
                let id = wparam.0 as i32;
                if let Some(key) =
                    HOTKEY_IDS.with(|h| h.borrow().iter().find(|(i, _)| *i == id).map(|(_, k)| *k))
                {
                    push(UiEvent::Hotkey(key));
                }
                LRESULT(0)
            }
            WM_APP_TRAY => {
                // NOTIFYICON_VERSION_4: LOWORD(lparam) = event.
                match (lparam.0 & 0xFFFF) as u32 {
                    NIN_SELECT | NIN_KEYSELECT | WM_LBUTTONUP => push(UiEvent::Tray(Button::Left)),
                    WM_CONTEXTMENU => push(UiEvent::Tray(Button::Right)),
                    _ => {}
                }
                LRESULT(0)
            }
            WM_APP_SHOW_SETTINGS => {
                push(UiEvent::OpenSettings);
                LRESULT(0)
            }
            m if m != 0 && m == TASKBAR_CREATED.get() => {
                push(UiEvent::TaskbarCreated);
                LRESULT(0)
            }
            WM_APP_APPBAR if wparam.0 == ABN_FULLSCREENAPP => {
                push(UiEvent::Foreground);
                LRESULT(0)
            }
            WM_MOUSEWHEEL => {
                push(UiEvent::Wheel(((wparam.0 >> 16) & 0xFFFF) as i16 as i32));
                LRESULT(0)
            }
            WM_POWERBROADCAST => {
                if wparam.0 as u32 == PBT_POWERSETTINGCHANGE && lparam.0 != 0 {
                    let setting = &*(lparam.0 as *const POWERBROADCAST_SETTING);
                    if setting.PowerSetting == GUID_VIDEO_CURRENT_MONITOR_BRIGHTNESS
                        && setting.DataLength >= 4
                    {
                        let level = (setting.Data.as_ptr() as *const u32).read_unaligned();
                        push(UiEvent::Brightness(level));
                        return LRESULT(1);
                    }
                }
                push(UiEvent::Power);
                LRESULT(1)
            }
            WM_WTSSESSION_CHANGE => {
                if wparam.0 == WTS_SESSION_UNLOCK {
                    push(UiEvent::Unlocked);
                }
                LRESULT(0)
            }
            WM_INPUT => {
                handle_raw_input(lparam);
                DefWindowProcW(hwnd, msg, wparam, lparam)
            }
            WM_APP_WAKE => {
                push(UiEvent::Wake);
                LRESULT(0)
            }
            WM_DISPLAYCHANGE | WM_DPICHANGED => {
                push(UiEvent::DisplayChanged);
                LRESULT(0)
            }
            WM_SETTINGCHANGE => {
                push(UiEvent::SettingsChanged);
                DefWindowProcW(hwnd, msg, wparam, lparam)
            }
            WM_DESTROY => {
                PostQuitMessage(0);
                LRESULT(0)
            }
            _ => DefWindowProcW(hwnd, msg, wparam, lparam),
        }
    }
}
