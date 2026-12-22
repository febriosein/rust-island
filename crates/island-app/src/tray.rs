//! Ikon di system tray (`Shell_NotifyIconW`). Ikonnya digambar sendiri — pil kecil — putih di
//! taskbar gelap, hitam di taskbar terang — sehingga tidak butuh file .ico.

use anyhow::Result;
use windows::Win32::Foundation::HWND;
use windows::Win32::Graphics::Gdi::{
    BI_RGB, BITMAPINFO, BITMAPINFOHEADER, CreateBitmap, CreateDIBSection, DIB_RGB_COLORS, DeleteObject,
    HGDIOBJ,
};
use windows::Win32::UI::HiDpi::{GetDpiForWindow, GetSystemMetricsForDpi};
use windows::Win32::UI::Shell::{
    NIF_ICON, NIF_MESSAGE, NIF_SHOWTIP, NIF_TIP, NIM_ADD, NIM_DELETE, NIM_MODIFY, NIM_SETVERSION,
    NOTIFYICON_VERSION_4, NOTIFYICONDATAW, Shell_NotifyIconW,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateIconIndirect, DestroyIcon, HICON, ICONINFO, SM_CXSMICON,
};

use crate::system;
use crate::window::WM_APP_TRAY;

pub struct Tray {
    hwnd: HWND,
    icon: HICON,
    light: bool,
    /// Island disembunyikan: ikonnya redup.
    pub dim: bool,
    tip: String,
}

impl Tray {
    pub fn add(hwnd: HWND, tip: &str) -> Result<Self> {
        let light = system::light_taskbar();
        let mut tray = Self {
            hwnd,
            icon: make_icon(hwnd, light, false)?,
            light,
            dim: false,
            tip: tip.to_string(),
        };
        tray.notify(NIM_ADD)?;
        Ok(tray)
    }

    fn data(&self) -> NOTIFYICONDATAW {
        let mut nid = NOTIFYICONDATAW {
            cbSize: size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: self.hwnd,
            uID: 1,
            uFlags: NIF_ICON | NIF_MESSAGE | NIF_TIP | NIF_SHOWTIP,
            uCallbackMessage: WM_APP_TRAY,
            hIcon: self.icon,
            ..Default::default()
        };
        nid.Anonymous.uVersion = NOTIFYICON_VERSION_4;
        for (dst, src) in nid.szTip.iter_mut().zip(self.tip.encode_utf16().take(127)) {
            *dst = src;
        }
        nid
    }

    fn notify(&mut self, action: windows::Win32::UI::Shell::NOTIFY_ICON_MESSAGE) -> Result<()> {
        let nid = self.data();
        unsafe {
            Shell_NotifyIconW(action, &nid).ok()?;
            if action == NIM_ADD {
                let _ = Shell_NotifyIconW(NIM_SETVERSION, &nid);
            }
        }
        Ok(())
    }

    /// Explorer dimulai ulang → ikon hilang; pasang lagi.
    pub fn readd(&mut self) {
        let _ = self.notify(NIM_ADD);
    }

    /// Tema taskbar atau keadaan island berubah → gambar ulang ikon. Juga memperbarui tooltip.
    pub fn refresh(&mut self, tip: &str, dim: bool) {
        let light = system::light_taskbar();
        if (light != self.light || dim != self.dim)
            && let Ok(icon) = make_icon(self.hwnd, light, dim)
        {
            unsafe {
                let _ = DestroyIcon(self.icon);
            }
            self.icon = icon;
            self.light = light;
            self.dim = dim;
        }
        self.tip = tip.to_string();
        let _ = self.notify(NIM_MODIFY);
    }
}

impl Drop for Tray {
    fn drop(&mut self) {
        let nid = self.data();
        unsafe {
            let _ = Shell_NotifyIconW(NIM_DELETE, &nid);
            let _ = DestroyIcon(self.icon);
        }
    }
}

/// Alpha (0..1) pil + titik kecil di ukuran `n`×`n` (anti-aliasing analitik).
pub fn icon_alpha(n: u32) -> Vec<f32> {
    let s = n as f32;
    let (cx, cy) = (s * 0.4, s * 0.5);
    let (hw, hh) = (s * 0.33, s * 0.19);
    let dot = (s * 0.87, s * 0.5, s * 0.08);
    let mut out = Vec::with_capacity((n * n) as usize);
    for y in 0..n {
        for x in 0..n {
            let (px, py) = (x as f32 + 0.5, y as f32 + 0.5);
            // Kapsul horizontal: jarak ke segmen tengah dikurangi jari-jari.
            let qx = ((px - cx).abs() - (hw - hh)).max(0.0);
            let d_pill = (qx * qx + (py - cy) * (py - cy)).sqrt() - hh;
            let d_dot = ((px - dot.0).powi(2) + (py - dot.1).powi(2)).sqrt() - dot.2;
            let d = d_pill.min(d_dot);
            out.push((0.5 - d).clamp(0.0, 1.0));
        }
    }
    out
}

fn make_icon(hwnd: HWND, light: bool, dim: bool) -> Result<HICON> {
    unsafe {
        let dpi = GetDpiForWindow(hwnd).max(96);
        let n = GetSystemMetricsForDpi(SM_CXSMICON, dpi).clamp(16, 64) as u32;
        let rgb = if light { 0u8 } else { 255u8 };
        let full = if dim { 255.0 * 0.45 } else { 255.0 };
        let bmi = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: n as i32,
                biHeight: -(n as i32),
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut bits = std::ptr::null_mut();
        let color = CreateDIBSection(None, &bmi, DIB_RGB_COLORS, &mut bits, None, 0)?;
        let px = std::slice::from_raw_parts_mut(bits as *mut u8, (n * n * 4) as usize);
        for (i, a) in icon_alpha(n).into_iter().enumerate() {
            // Ikon 32-bit memakai alpha tidak-premultiplied.
            px[i * 4..i * 4 + 4].copy_from_slice(&[rgb, rgb, rgb, (a * full).round() as u8]);
        }
        let mask = CreateBitmap(n as i32, n as i32, 1, 1, None);
        let info = ICONINFO {
            fIcon: true.into(),
            xHotspot: 0,
            yHotspot: 0,
            hbmMask: mask,
            hbmColor: color,
        };
        let icon = CreateIconIndirect(&info);
        let _ = DeleteObject(HGDIOBJ(color.0));
        let _ = DeleteObject(HGDIOBJ(mask.0));
        Ok(icon?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn icon_shape_has_pill_and_gap() {
        let n = 32;
        let a = icon_alpha(n);
        let at = |x: u32, y: u32| a[(y * n + x) as usize];
        assert!(at(13, 16) > 0.99, "tengah pil penuh");
        assert!(at(1, 1) < 0.01, "sudut kosong");
        assert!(at(27, 16) > 0.9, "titik di kanan");
        assert!(at(24, 16) < 0.1, "celah antara pil & titik");
    }
}
