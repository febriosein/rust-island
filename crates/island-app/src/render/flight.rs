//! Sampul lagu yang terbang dari jendela app ke island ("menyerap", ADR 0020).
//!
//! Jendela sementara yang tembus klik, tepat di belakang jendela island, berisi satu visual
//! DirectComposition. Posisi, skala, dan opacity-nya dianimasikan DWM: setelah dibuat, proses tidak
//! mengerjakan apa pun per frame. Di akhir lintasan sampul hilang di balik pil hitam.

use anyhow::{Context, Result};
use island_core::{Artwork, Rect};
use windows::Win32::Foundation::{COLORREF, HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::Graphics::Direct2D::Common::{D2D_RECT_F, D2D1_COLOR_F};
use windows::Win32::Graphics::Direct2D::D2D1_ANTIALIAS_MODE_ALIASED;
use windows::Win32::Graphics::DirectComposition::{
    IDCompositionAnimation, IDCompositionDevice, IDCompositionTarget, IDCompositionVisual,
};
use windows::Win32::Graphics::Dxgi::Common::{DXGI_ALPHA_MODE_PREMULTIPLIED, DXGI_FORMAT_B8G8R8A8_UNORM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, LWA_ALPHA, RegisterClassExW, SWP_NOACTIVATE,
    SWP_SHOWWINDOW, SetLayeredWindowAttributes, SetWindowPos, WNDCLASSEXW, WS_EX_LAYERED, WS_EX_NOACTIVATE,
    WS_EX_NOREDIRECTIONBITMAP, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_EX_TRANSPARENT, WS_POPUP,
};
use windows::core::{PCWSTR, w};

use super::Renderer;
use super::bars::draw_surface;

const CLASS: PCWSTR = w!("DynamicIslandFlight");
/// Rasio radius sudut sampul terhadap lebarnya.
const CORNER: f32 = 0.16;
const FADE_IN: f64 = 0.09;

/// Lintasan dalam piksel layar.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FlightPath {
    /// Pusat sampul saat berangkat dan saat tiba.
    pub from: (f32, f32),
    pub to: (f32, f32),
    /// Sisi sampul saat berangkat dan saat tiba.
    pub size: f32,
    pub end_size: f32,
    /// Lama terbang (detik nyata).
    pub seconds: f64,
}

impl FlightPath {
    /// Persegi layar yang memuat seluruh lintasan. Kurvanya monoton, jadi cukup dua ujungnya.
    fn bounds(&self) -> Rect {
        let square = |c: (f32, f32), s: f32| Rect::new(c.0 - s / 2.0, c.1 - s / 2.0, s, s);
        square(self.from, self.size).union(&square(self.to, self.size))
    }
}

/// Kurva `a + (b - a)·p(τ)` dengan `p(τ) = q·τ² + c·τ³`, `q + c = 1`: berangkat dari diam.
#[derive(Clone, Copy)]
struct Curve {
    q: f32,
    c: f32,
}

/// Berangkat dan tiba dengan halus.
const SMOOTH: Curve = Curve { q: 3.0, c: -2.0 };
/// Makin cepat mendekati island, seperti tersedot. Bersama `SMOOTH` di sumbu mendatar, lintasannya
/// melengkung.
const PULL: Curve = Curve { q: 1.4, c: -0.4 };

impl Curve {
    unsafe fn animation(
        self,
        dcomp: &IDCompositionDevice,
        a: f32,
        b: f32,
        seconds: f64,
    ) -> Result<IDCompositionAnimation> {
        unsafe {
            let anim = dcomp.CreateAnimation()?;
            let (d, t) = (b - a, seconds as f32);
            anim.AddCubic(0.0, a, 0.0, d * self.q / (t * t), d * self.c / (t * t * t))?;
            anim.End(seconds, b)?;
            Ok(anim)
        }
    }
}

/// Sampul yang sedang terbang; jendelanya ditutup saat nilai ini dibuang.
pub struct Flight {
    hwnd: HWND,
    _target: IDCompositionTarget,
    _root: IDCompositionVisual,
}

impl Drop for Flight {
    fn drop(&mut self) {
        unsafe {
            let _ = DestroyWindow(self.hwnd);
        }
    }
}

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    unsafe { DefWindowProcW(hwnd, msg, wp, lp) }
}

/// Jendela kosong tembus klik (belum tampil).
fn create_window(area: Rect) -> Result<HWND> {
    unsafe {
        let instance = GetModuleHandleW(None)?.into();
        // Pendaftaran kedua dan seterusnya gagal karena kelasnya sudah ada; itu tidak apa-apa.
        RegisterClassExW(&WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(wndproc),
            hInstance: instance,
            lpszClassName: CLASS,
            ..Default::default()
        });
        let hwnd = CreateWindowExW(
            WS_EX_TOPMOST
                | WS_EX_TOOLWINDOW
                | WS_EX_NOACTIVATE
                | WS_EX_NOREDIRECTIONBITMAP
                | WS_EX_LAYERED
                | WS_EX_TRANSPARENT,
            CLASS,
            w!("Dynamic Island Artwork"),
            WS_POPUP,
            area.x as i32,
            area.y as i32,
            area.w as i32,
            area.h as i32,
            None,
            None,
            Some(instance),
            None,
        )
        .context("CreateWindowExW (sampul)")?;
        let _ = SetLayeredWindowAttributes(hwnd, COLORREF(0), 255, LWA_ALPHA);
        Ok(hwnd)
    }
}

impl Renderer {
    /// Terbangkan sampul `art` menuju island, di belakang jendela `island`.
    pub fn fly(&mut self, art: &Artwork, path: FlightPath, island: HWND) -> Result<Flight> {
        self.ensure_image(art)?;
        let b = path.bounds();
        // Batas piksel bulat, dengan sedikit ruang untuk tepi yang dihaluskan.
        let (x, y) = (b.x.floor() - 2.0, b.y.floor() - 2.0);
        let area = Rect::new(x, y, (b.right() - x).ceil() + 2.0, (b.bottom() - y).ceil() + 2.0);
        let hwnd = create_window(area)?;
        let side = path.size.ceil().max(1.0);
        let result = unsafe { self.fly_in(hwnd, area, side, art.id, path) };
        match result {
            Ok((target, root)) => unsafe {
                SetWindowPos(
                    hwnd,
                    Some(island),
                    area.x as i32,
                    area.y as i32,
                    area.w as i32,
                    area.h as i32,
                    SWP_NOACTIVATE | SWP_SHOWWINDOW,
                )?;
                Ok(Flight {
                    hwnd,
                    _target: target,
                    _root: root,
                })
            },
            Err(e) => {
                unsafe {
                    let _ = DestroyWindow(hwnd);
                }
                Err(e)
            }
        }
    }

    unsafe fn fly_in(
        &self,
        hwnd: HWND,
        area: Rect,
        side: f32,
        id: u64,
        path: FlightPath,
    ) -> Result<(IDCompositionTarget, IDCompositionVisual)> {
        let dcomp = self.dcomp().context("tanpa jendela komposisi")?;
        unsafe {
            let surface = dcomp.CreateSurface(
                side as u32,
                side as u32,
                DXGI_FORMAT_B8G8R8A8_UNORM,
                DXGI_ALPHA_MODE_PREMULTIPLIED,
            )?;
            draw_surface(&self.d2d, &surface, |d2d, x, y| {
                let clip = D2D_RECT_F {
                    left: x,
                    top: y,
                    right: x + side,
                    bottom: y + side,
                };
                d2d.PushAxisAlignedClip(&clip, D2D1_ANTIALIAS_MODE_ALIASED);
                d2d.Clear(Some(&D2D1_COLOR_F::default()));
                self.cache
                    .draw_artwork(d2d, id, Rect::new(x, y, side, side), CORNER);
                d2d.PopAxisAlignedClip();
                Ok(())
            })?;

            let target = dcomp
                .CreateTargetForHwnd(hwnd, true)
                .context("CreateTargetForHwnd (sampul)")?;
            // Luar: posisi. Dalam: skala dan opacity di sekitar pusat sampul.
            let root = dcomp.CreateVisual()?;
            let inner = dcomp.CreateVisual()?;
            inner.SetContent(&surface)?;
            let t = path.seconds;
            let left = |cx: f32| cx - area.x - side / 2.0;
            let top = |cy: f32| cy - area.y - side / 2.0;
            root.SetOffsetX(&SMOOTH.animation(dcomp, left(path.from.0), left(path.to.0), t)?)?;
            root.SetOffsetY(&PULL.animation(dcomp, top(path.from.1), top(path.to.1), t)?)?;
            let scale = dcomp.CreateScaleTransform()?;
            scale.SetCenterX2(side / 2.0)?;
            scale.SetCenterY2(side / 2.0)?;
            let shrink = SMOOTH.animation(dcomp, 1.0, path.end_size / path.size, t)?;
            scale.SetScaleX(&shrink)?;
            scale.SetScaleY(&shrink)?;
            inner.SetTransform(&scale)?;
            let effect = dcomp.CreateEffectGroup()?;
            effect.SetOpacity(&SMOOTH.animation(dcomp, 0.0, 1.0, FADE_IN.min(t))?)?;
            inner.SetEffect(&effect)?;
            root.AddVisual(&inner, true, None)?;
            target.SetRoot(&root)?;
            dcomp.Commit()?;
            Ok((target, root))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn curves_start_at_rest_end_exactly_and_never_turn_back() {
        for c in [SMOOTH, PULL] {
            let p = |t: f32| c.q * t * t + c.c * t * t * t;
            assert!((p(1.0) - 1.0).abs() < 1e-6);
            let mut last = 0.0;
            for i in 1..=100 {
                let v = p(i as f32 / 100.0);
                assert!(v >= last, "lintasan tidak boleh berbalik");
                last = v;
            }
        }
    }

    #[test]
    fn bounds_cover_both_ends() {
        let path = FlightPath {
            from: (900.0, 700.0),
            to: (960.0, 28.0),
            size: 120.0,
            end_size: 30.0,
            seconds: 0.4,
        };
        let b = path.bounds();
        assert_eq!((b.x, b.y, b.right(), b.bottom()), (840.0, -32.0, 1020.0, 760.0));
    }
}
