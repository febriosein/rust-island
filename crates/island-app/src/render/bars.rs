//! Bar visualizer sebagai visual DirectComposition yang dianimasikan oleh DWM.
//!
//! Tiap bar = visual dengan surface warna solid + clip persegi membulat. Tinggi bar adalah
//! `top`/`bottom` clip yang dianimasikan `IDCompositionAnimation`; proses hanya mengirim
//! keyframe baru ±20×/dtk dan DWM menginterpolasi di refresh rate penuh. Dengan begitu island
//! tidak perlu `Present` sama sekali selama hanya bar yang bergerak (ADR 0008).

use std::mem::ManuallyDrop;

use anyhow::Result;
use island_core::{Color, Rect, shape};
use windows::Win32::Foundation::POINT;
use windows::Win32::Graphics::Direct2D::Common::{
    D2D_RECT_F, D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_COLOR_F, D2D1_PIXEL_FORMAT,
};
use windows::Win32::Graphics::Direct2D::{
    D2D1_BITMAP_OPTIONS_CANNOT_DRAW, D2D1_BITMAP_OPTIONS_TARGET, D2D1_BITMAP_PROPERTIES1,
    D2D1_PRIMITIVE_BLEND_COPY, D2D1_PRIMITIVE_BLEND_SOURCE_OVER, ID2D1DeviceContext,
};
use windows::Win32::Graphics::DirectComposition::{
    DCOMPOSITION_BORDER_MODE_SOFT, IDCompositionAnimation, IDCompositionDevice, IDCompositionRectangleClip,
    IDCompositionSurface, IDCompositionVisual,
};
use windows::Win32::Graphics::Dxgi::Common::{DXGI_ALPHA_MODE_PREMULTIPLIED, DXGI_FORMAT_B8G8R8A8_UNORM};
use windows::Win32::Graphics::Dxgi::IDXGISurface;
use windows_numerics::{Matrix3x2, Vector2};

use super::content::{BAR_COUNT, bar_layout};

/// Jarak antar-keyframe (detik). Segmen dibuat sedikit lebih pendek daripada jaraknya agar
/// segmen sebelumnya pasti selesai sebelum segmen berikutnya mulai (tanpa lompatan).
pub const BAR_INTERVAL: f64 = 0.05;
const SEGMENT: f64 = 0.045;

struct BarVisual {
    visual: IDCompositionVisual,
    clip: IDCompositionRectangleClip,
    top: IDCompositionAnimation,
    bottom: IDCompositionAnimation,
}

/// Posisi & gaya bar yang sedang tampil.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BarSpec {
    pub frame: Rect,
    pub tint: Color,
    pub active: bool,
    pub content_scale: f32,
    pub cx: f32,
}

pub struct BarLayer {
    dcomp: IDCompositionDevice,
    root: IDCompositionVisual,
    container: IDCompositionVisual,
    bars: Vec<BarVisual>,
    surface: Option<(IDCompositionSurface, (u32, u32), [u32; 4])>,
    spec: Option<BarSpec>,
    /// Tinggi target terakhir tiap bar (px).
    heights: [f32; BAR_COUNT],
    attached: bool,
    scale: f32,
}

impl BarLayer {
    pub fn new(dcomp: &IDCompositionDevice, root: &IDCompositionVisual, scale: f32) -> Result<Self> {
        unsafe {
            let container = dcomp.CreateVisual()?;
            // Tepi lembut (anti-aliasing) untuk clip membulat & posisi sub-piksel.
            container.SetBorderMode(DCOMPOSITION_BORDER_MODE_SOFT)?;
            let mut bars = Vec::with_capacity(BAR_COUNT);
            for _ in 0..BAR_COUNT {
                let visual = dcomp.CreateVisual()?;
                visual.SetBorderMode(DCOMPOSITION_BORDER_MODE_SOFT)?;
                let clip = dcomp.CreateRectangleClip()?;
                visual.SetClip(&clip)?;
                container.AddVisual(&visual, true, None)?;
                bars.push(BarVisual {
                    visual,
                    clip,
                    top: dcomp.CreateAnimation()?,
                    bottom: dcomp.CreateAnimation()?,
                });
            }
            Ok(Self {
                dcomp: dcomp.clone(),
                root: root.clone(),
                container,
                bars,
                surface: None,
                spec: None,
                heights: [0.0; BAR_COUNT],
                attached: false,
                scale,
            })
        }
    }

    pub fn is_attached(&self) -> bool {
        self.attached
    }

    /// Tampilkan bar di posisi `spec` dengan tinggi saat ini (tanpa animasi).
    pub fn show(
        &mut self,
        d2d: &ID2D1DeviceContext,
        spec: BarSpec,
        levels: Option<[f32; BAR_COUNT]>,
        now: f64,
    ) -> Result<()> {
        let s = self.scale;
        let (rects, color) = bar_layout(spec.frame, spec.tint, spec.active, levels, now);
        if self.spec == Some(spec) && self.attached {
            return Ok(()); // sudah tampil; tinggi diurus `animate`
        }
        {
            let size = (
                (rects[0].w * s).ceil().max(1.0) as u32,
                (spec.frame.h * s).ceil().max(1.0) as u32,
            );
            let key = [
                (color.r * 255.0) as u32,
                (color.g * 255.0) as u32,
                (color.b * 255.0) as u32,
                (color.a * 255.0) as u32,
            ];
            if self
                .surface
                .as_ref()
                .is_none_or(|(_, sz, k)| *sz != size || *k != key)
            {
                let surface = unsafe {
                    self.dcomp.CreateSurface(
                        size.0,
                        size.1,
                        DXGI_FORMAT_B8G8R8A8_UNORM,
                        DXGI_ALPHA_MODE_PREMULTIPLIED,
                    )?
                };
                fill_surface(d2d, &surface, size, color)?;
                self.surface = Some((surface, size, key));
            }
            let surface = &self.surface.as_ref().expect("surface").0;
            let radius = rects[0].w * s / 2.0;
            unsafe {
                for (bar, r) in self.bars.iter().zip(rects) {
                    bar.visual.SetContent(surface)?;
                    bar.visual.SetOffsetX2(r.x * s)?;
                    bar.visual.SetOffsetY2(spec.frame.y * s)?;
                    bar.clip.SetLeft2(0.0)?;
                    bar.clip.SetRight2(r.w * s)?;
                    bar.clip.SetTopLeftRadiusX2(radius)?;
                    bar.clip.SetTopLeftRadiusY2(radius)?;
                    bar.clip.SetTopRightRadiusX2(radius)?;
                    bar.clip.SetTopRightRadiusY2(radius)?;
                    bar.clip.SetBottomLeftRadiusX2(radius)?;
                    bar.clip.SetBottomLeftRadiusY2(radius)?;
                    bar.clip.SetBottomRightRadiusX2(radius)?;
                    bar.clip.SetBottomRightRadiusY2(radius)?;
                }
                // Skala hover/tekan berporos di tengah-atas pil, sama seperti konten lain.
                let k = spec.content_scale;
                self.container.SetTransform2(&Matrix3x2::scale_around(
                    k,
                    k,
                    Vector2 {
                        x: spec.cx * s,
                        y: shape::TOP * s,
                    },
                ))?;
            }
            self.spec = Some(spec);
        }
        for (i, r) in rects.iter().enumerate() {
            self.heights[i] = r.h * s;
            self.set_static(i, r.h * s)?;
        }
        unsafe {
            if !self.attached {
                self.root.AddVisual(&self.container, true, None)?;
                self.attached = true;
            }
            self.dcomp.Commit()?;
        }
        Ok(())
    }

    fn set_static(&self, i: usize, h: f32) -> Result<()> {
        let Some(spec) = self.spec else { return Ok(()) };
        let full = spec.frame.h * self.scale;
        unsafe {
            self.bars[i].clip.SetTop2((full - h) / 2.0)?;
            self.bars[i].clip.SetBottom2((full + h) / 2.0)?;
        }
        Ok(())
    }

    /// Sembunyikan bar (selama transisi bar digambar Direct2D bersama konten).
    pub fn hide(&mut self) -> Result<()> {
        if self.attached {
            unsafe {
                self.root.RemoveVisual(&self.container)?;
                self.dcomp.Commit()?;
            }
            self.attached = false;
        }
        Ok(())
    }

    /// Kirim keyframe berikutnya: DWM menginterpolasi tinggi bar dari nilai sekarang ke target.
    pub fn animate(&mut self, levels: Option<[f32; BAR_COUNT]>, now: f64) -> Result<()> {
        let Some(spec) = self.spec.filter(|_| self.attached) else {
            return Ok(());
        };
        let s = self.scale;
        let full = spec.frame.h * s;
        let (rects, _) = bar_layout(spec.frame, spec.tint, spec.active, levels, now);
        unsafe {
            for (i, (bar, r)) in self.bars.iter().zip(rects).enumerate() {
                let from = self.heights[i];
                let to = r.h * s;
                for (anim, sign) in [(&bar.top, -1.0f32), (&bar.bottom, 1.0)] {
                    let a = (full + sign * from) / 2.0;
                    let b = (full + sign * to) / 2.0;
                    anim.Reset()?;
                    anim.AddCubic(0.0, a, ((b - a) as f64 / SEGMENT) as f32, 0.0, 0.0)?;
                    anim.End(SEGMENT, b)?;
                }
                bar.clip.SetTop(&bar.top)?;
                bar.clip.SetBottom(&bar.bottom)?;
                self.heights[i] = to;
            }
            self.dcomp.Commit()?;
        }
        Ok(())
    }
}

/// Gambar ke surface DirectComposition dengan Direct2D (satuan piksel). `draw` menerima sudut
/// kiri-atas area gambarnya, karena surface bisa menumpang di tekstur yang lebih besar.
pub(super) fn draw_surface(
    d2d: &ID2D1DeviceContext,
    surface: &IDCompositionSurface,
    draw: impl FnOnce(&ID2D1DeviceContext, f32, f32) -> Result<()>,
) -> Result<()> {
    unsafe {
        let mut offset = POINT::default();
        let dxgi: IDXGISurface = surface.BeginDraw(None, &mut offset)?;
        let props = D2D1_BITMAP_PROPERTIES1 {
            pixelFormat: D2D1_PIXEL_FORMAT {
                format: DXGI_FORMAT_B8G8R8A8_UNORM,
                alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
            },
            dpiX: 96.0,
            dpiY: 96.0,
            bitmapOptions: D2D1_BITMAP_OPTIONS_TARGET | D2D1_BITMAP_OPTIONS_CANNOT_DRAW,
            colorContext: ManuallyDrop::new(None),
        };
        let result = (|| -> Result<()> {
            let bitmap = d2d.CreateBitmapFromDxgiSurface(&dxgi, Some(&props))?;
            let previous = d2d.GetTarget()?;
            let (mut dx, mut dy) = (0.0, 0.0);
            d2d.GetDpi(&mut dx, &mut dy);
            d2d.SetTarget(&bitmap);
            d2d.SetDpi(96.0, 96.0);
            d2d.BeginDraw();
            d2d.SetTransform(&Matrix3x2::identity());
            let drawn = draw(d2d, offset.x as f32, offset.y as f32);
            let end = d2d.EndDraw(None, None);
            d2d.SetTarget(&previous);
            d2d.SetDpi(dx, dy);
            drawn?;
            end?;
            Ok(())
        })();
        surface.EndDraw()?;
        result
    }
}

/// Isi surface DirectComposition dengan warna solid (premultiplied).
fn fill_surface(
    d2d: &ID2D1DeviceContext,
    surface: &IDCompositionSurface,
    size: (u32, u32),
    color: Color,
) -> Result<()> {
    draw_surface(d2d, surface, |d2d, x, y| unsafe {
        let brush = d2d.CreateSolidColorBrush(
            &D2D1_COLOR_F {
                r: color.r,
                g: color.g,
                b: color.b,
                a: color.a,
            },
            None,
        )?;
        d2d.SetPrimitiveBlend(D2D1_PRIMITIVE_BLEND_COPY);
        d2d.FillRectangle(
            &D2D_RECT_F {
                left: x,
                top: y,
                right: x + size.0 as f32,
                bottom: y + size.1 as f32,
            },
            &brush,
        );
        d2d.SetPrimitiveBlend(D2D1_PRIMITIVE_BLEND_SOURCE_OVER);
        Ok(())
    })
}
