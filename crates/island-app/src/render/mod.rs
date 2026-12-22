//! Renderer: D3D11 (bentuk SDF) + Direct2D/DirectWrite (konten) di satu swapchain
//! "for composition", ditampilkan lewat DirectComposition.

mod bars;
mod content;
mod flight;

pub use bars::BAR_INTERVAL;
pub use flight::{Flight, FlightPath};

use std::ffi::c_void;
use std::mem::ManuallyDrop;

use anyhow::{Context, Result, anyhow};
use island_core::view::Content;
use island_core::{Artwork, Color, Key, Placed, ShapeGeometry, shape};
use island_providers::audio::BANDS;
use windows::Win32::Foundation::{HANDLE, HMODULE, HWND};
use windows::Win32::Graphics::Direct2D::Common::{
    D2D_RECT_F, D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_PIXEL_FORMAT,
};
use windows::Win32::Graphics::Direct2D::*;
use windows::Win32::Graphics::Direct3D::Fxc::{D3DCOMPILE_OPTIMIZATION_LEVEL3, D3DCompile};
use windows::Win32::Graphics::Direct3D::{
    D3D_DRIVER_TYPE, D3D_DRIVER_TYPE_HARDWARE, D3D_DRIVER_TYPE_WARP, D3D_FEATURE_LEVEL_10_0,
    D3D_FEATURE_LEVEL_11_0, D3D_FEATURE_LEVEL_11_1, D3D11_PRIMITIVE_TOPOLOGY_TRIANGLELIST, ID3DBlob,
};
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::DirectComposition::{
    DCompositionCreateDevice, IDCompositionDevice, IDCompositionTarget, IDCompositionVisual,
};
use windows::Win32::Graphics::DirectWrite::{
    DWRITE_FACTORY_TYPE_SHARED, DWriteCreateFactory, IDWriteFactory,
};
use windows::Win32::Graphics::Dxgi::Common::{
    DXGI_ALPHA_MODE_PREMULTIPLIED, DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_SAMPLE_DESC,
};
use windows::Win32::Graphics::Dxgi::{
    CreateDXGIFactory2, DXGI_CREATE_FACTORY_FLAGS, DXGI_ERROR_DEVICE_REMOVED, DXGI_ERROR_DEVICE_RESET,
    DXGI_PRESENT, DXGI_SCALING_STRETCH, DXGI_SWAP_CHAIN_DESC1, DXGI_SWAP_CHAIN_FLAG,
    DXGI_SWAP_CHAIN_FLAG_FRAME_LATENCY_WAITABLE_OBJECT, DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL,
    DXGI_USAGE_RENDER_TARGET_OUTPUT, IDXGIDevice, IDXGIFactory2, IDXGISurface, IDXGISwapChain1,
    IDXGISwapChain2,
};
use windows::core::{Interface, PCSTR, s};
use windows_numerics::{Matrix3x2, Vector2};

pub use content::ContentCache;

const SHADER: &str = include_str!("island.hlsl");
const D2DERR_RECREATE_TARGET: i32 = 0x8899000Cu32 as i32;

/// `true` jika error berarti GPU/device hilang (driver update, TDR, ganti GPU) → buat ulang renderer.
pub fn is_device_lost(e: &anyhow::Error) -> bool {
    e.chain().any(|c| {
        c.downcast_ref::<windows::core::Error>().is_some_and(|w| {
            let code = w.code();
            code == DXGI_ERROR_DEVICE_REMOVED
                || code == DXGI_ERROR_DEVICE_RESET
                || code.0 == D2DERR_RECREATE_TARGET
        })
    })
}

#[repr(C)]
struct Constants {
    pill: [f32; 4],
    bubble: [f32; 4],
    params: [f32; 4],
    extra: [f32; 4],
    tint: [f32; 4],
    bar_color: [f32; 4],
    bar_info: [f32; 4],
    bars: [[f32; 4]; content::BAR_COUNT],
}

/// Semua yang dibutuhkan untuk menggambar satu frame.
pub struct FrameInput<'a> {
    pub shape: ShapeGeometry,
    /// Warna garis tipis saat island disembunyikan.
    pub line: Color,
    pub nodes: &'a [Placed<'a>],
    /// Level audio; `None` = pakai animasi pengganti.
    pub levels: Option<[f32; BANDS]>,
    pub now: f64,
    pub hovered: Option<Key>,
    pub pressed: Option<Key>,
    pub scrubbing: bool,
    /// Bentuk atau node sedang beranimasi → konten perlu dipotong mengikuti bentuk.
    pub transitioning: bool,
    pub blur: bool,
    pub overlay: Option<&'a str>,
}

/// Objek komposisi; harus tetap hidup selama jendela ada.
struct Composition {
    swapchain: IDXGISwapChain1,
    waitable: Option<HANDLE>,
    dcomp: IDCompositionDevice,
    _target: IDCompositionTarget,
    _visual: IDCompositionVisual,
}

/// Tujuan gambar.
enum Output {
    Window(Composition),
    /// Tekstur di memori (test render, tanpa jendela).
    #[cfg(test)]
    Texture(ID3D11Texture2D),
}

pub struct Renderer {
    context: ID3D11DeviceContext,
    output: Output,
    rtv: ID3D11RenderTargetView,
    vs: ID3D11VertexShader,
    ps: ID3D11PixelShader,
    ps_content: ID3D11PixelShader,
    blend: ID3D11BlendState,
    constants: ID3D11Buffer,
    /// Tekstur konten (Direct2D) yang di-cache; digambar ulang hanya jika sidik jarinya berubah.
    content_srv: ID3D11ShaderResourceView,
    content_bitmap: ID2D1Bitmap1,
    last_fingerprint: Option<u64>,
    /// Garis tepi pil (px layar) untuk mode kontras tinggi; 0 = tidak ada.
    outline: f32,
    d2d: ID2D1DeviceContext,
    effects: Vec<(ID2D1Effect, ID2D1Effect)>,
    cache: ContentCache,
    size: (u32, u32),
    scale: f32,
    pub adapter: &'static str,
    /// Bar visualizer yang dianimasikan DWM (None jika gagal dibuat → fallback shader).
    bar_layer: Option<bars::BarLayer>,
}

fn try_device(
    driver: D3D_DRIVER_TYPE,
    flags: D3D11_CREATE_DEVICE_FLAG,
) -> windows::core::Result<(ID3D11Device, ID3D11DeviceContext)> {
    let levels = [
        D3D_FEATURE_LEVEL_11_1,
        D3D_FEATURE_LEVEL_11_0,
        D3D_FEATURE_LEVEL_10_0,
    ];
    let mut device = None;
    let mut context = None;
    unsafe {
        D3D11CreateDevice(
            None,
            driver,
            HMODULE::default(),
            flags | D3D11_CREATE_DEVICE_BGRA_SUPPORT,
            Some(&levels),
            D3D11_SDK_VERSION,
            Some(&mut device),
            None,
            Some(&mut context),
        )
    }
    .map(|_| (device.unwrap(), context.unwrap()))
}

fn create_device() -> Result<(ID3D11Device, ID3D11DeviceContext, &'static str)> {
    let none = D3D11_CREATE_DEVICE_FLAG(0);
    if cfg!(debug_assertions)
        && let Ok((d, c)) = try_device(D3D_DRIVER_TYPE_HARDWARE, D3D11_CREATE_DEVICE_DEBUG)
    {
        return Ok((d, c, "hardware (debug layer)"));
    }
    if let Ok((d, c)) = try_device(D3D_DRIVER_TYPE_HARDWARE, none) {
        return Ok((d, c, "hardware"));
    }
    let (d, c) = try_device(D3D_DRIVER_TYPE_WARP, none).context("D3D11CreateDevice (WARP)")?;
    Ok((d, c, "WARP (software)"))
}

fn compile(entry: PCSTR, target: PCSTR) -> Result<ID3DBlob> {
    let mut code = None;
    let mut errors = None;
    let result = unsafe {
        D3DCompile(
            SHADER.as_ptr() as *const c_void,
            SHADER.len(),
            s!("island.hlsl"),
            None,
            None,
            entry,
            target,
            D3DCOMPILE_OPTIMIZATION_LEVEL3,
            0,
            &mut code,
            Some(&mut errors),
        )
    };
    if let Err(e) = result {
        let msg = errors.map(|b| String::from_utf8_lossy(blob_bytes(&b)).into_owned());
        return Err(anyhow!("kompilasi shader gagal: {e} {}", msg.unwrap_or_default()));
    }
    code.ok_or_else(|| anyhow!("D3DCompile tidak menghasilkan kode"))
}

fn blob_bytes(blob: &ID3DBlob) -> &[u8] {
    unsafe { std::slice::from_raw_parts(blob.GetBufferPointer() as *const u8, blob.GetBufferSize()) }
}

impl Renderer {
    pub fn new(hwnd: HWND, size: (u32, u32), scale: f32, waitable: bool) -> Result<Self> {
        unsafe {
            let (device, context, adapter) = create_device()?;
            let dxgi_device: IDXGIDevice = device.cast()?;

            // Swapchain untuk komposisi: alpha premultiplied = transparansi per-piksel.
            let factory: IDXGIFactory2 = CreateDXGIFactory2(DXGI_CREATE_FACTORY_FLAGS(0))?;
            let flags = if waitable {
                DXGI_SWAP_CHAIN_FLAG_FRAME_LATENCY_WAITABLE_OBJECT
            } else {
                DXGI_SWAP_CHAIN_FLAG(0)
            };
            let desc = DXGI_SWAP_CHAIN_DESC1 {
                Width: size.0,
                Height: size.1,
                Format: DXGI_FORMAT_B8G8R8A8_UNORM,
                SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT,
                BufferCount: 2,
                Scaling: DXGI_SCALING_STRETCH,
                SwapEffect: DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL,
                AlphaMode: DXGI_ALPHA_MODE_PREMULTIPLIED,
                Flags: flags.0 as u32,
                ..Default::default()
            };
            let swapchain = factory
                .CreateSwapChainForComposition(&device, &desc, None)
                .context("CreateSwapChainForComposition")?;
            let waitable = if waitable {
                let sc2: IDXGISwapChain2 = swapchain.cast()?;
                sc2.SetMaximumFrameLatency(1)?;
                Some(sc2.GetFrameLatencyWaitableObject())
            } else {
                None
            };

            let dcomp: IDCompositionDevice = DCompositionCreateDevice(&dxgi_device)?;
            let target = dcomp
                .CreateTargetForHwnd(hwnd, true)
                .context("CreateTargetForHwnd")?;
            let visual = dcomp.CreateVisual()?;
            visual.SetContent(&swapchain)?;
            target.SetRoot(&visual)?;
            dcomp.Commit()?;
            let bar_layer = bars::BarLayer::new(&dcomp, &visual, scale)
                .map_err(|e| eprintln!("[render] bar DirectComposition tidak tersedia, pakai shader: {e:#}"))
                .ok();
            let back: ID3D11Texture2D = swapchain.GetBuffer(0)?;
            let output = Output::Window(Composition {
                swapchain,
                waitable,
                dcomp,
                _target: target,
                _visual: visual,
            });
            Self::build((device, context, adapter), &back, output, bar_layer, size, scale)
        }
    }

    /// Renderer tanpa jendela dengan rasterizer perangkat lunak Windows (WARP): hasilnya sama di
    /// semua komputer, jadi bisa dibandingkan dengan gambar acuan.
    #[cfg(test)]
    pub fn offscreen(size: (u32, u32), scale: f32) -> Result<Self> {
        let (device, context) = try_device(D3D_DRIVER_TYPE_WARP, D3D11_CREATE_DEVICE_FLAG(0))
            .context("D3D11CreateDevice (WARP)")?;
        let desc = D3D11_TEXTURE2D_DESC {
            Width: size.0,
            Height: size.1,
            MipLevels: 1,
            ArraySize: 1,
            Format: DXGI_FORMAT_B8G8R8A8_UNORM,
            SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
            Usage: D3D11_USAGE_DEFAULT,
            BindFlags: D3D11_BIND_RENDER_TARGET.0 as u32,
            CPUAccessFlags: 0,
            MiscFlags: 0,
        };
        let mut back = None;
        unsafe { device.CreateTexture2D(&desc, None, Some(&mut back))? };
        let back = back.unwrap();
        let output = Output::Texture(back.clone());
        Self::build((device, context, "WARP (test)"), &back, output, None, size, scale)
    }

    /// Piksel frame terakhir (BGRA premultiplied, rapat tanpa padding baris).
    #[cfg(test)]
    pub fn read_pixels(&self) -> Result<Vec<u8>> {
        let Output::Texture(back) = &self.output else {
            return Err(anyhow!("hanya untuk renderer offscreen"));
        };
        unsafe {
            let device = self.context.GetDevice()?;
            let mut desc = D3D11_TEXTURE2D_DESC::default();
            back.GetDesc(&mut desc);
            desc.Usage = D3D11_USAGE_STAGING;
            desc.BindFlags = 0;
            desc.CPUAccessFlags = D3D11_CPU_ACCESS_READ.0 as u32;
            let mut staging = None;
            device.CreateTexture2D(&desc, None, Some(&mut staging))?;
            let staging = staging.unwrap();
            self.context.CopyResource(&staging, back);
            let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
            self.context
                .Map(&staging, 0, D3D11_MAP_READ, 0, Some(&mut mapped))?;
            let row = self.size.0 as usize * 4;
            let mut out = Vec::with_capacity(row * self.size.1 as usize);
            for y in 0..self.size.1 as usize {
                let line = (mapped.pData as *const u8).add(y * mapped.RowPitch as usize);
                out.extend_from_slice(std::slice::from_raw_parts(line, row));
            }
            self.context.Unmap(&staging, 0);
            Ok(out)
        }
    }

    /// Shader, buffer, dan Direct2D; sama untuk jendela dan tekstur.
    fn build(
        (device, context, adapter): (ID3D11Device, ID3D11DeviceContext, &'static str),
        back: &ID3D11Texture2D,
        output: Output,
        bar_layer: Option<bars::BarLayer>,
        size: (u32, u32),
        scale: f32,
    ) -> Result<Self> {
        unsafe {
            let dxgi_device: IDXGIDevice = device.cast()?;
            let vs_blob = compile(s!("vs_main"), s!("vs_5_0"))?;
            let ps_blob = compile(s!("ps_main"), s!("ps_5_0"))?;
            let ps_content_blob = compile(s!("ps_content"), s!("ps_5_0"))?;
            let mut vs = None;
            device.CreateVertexShader(blob_bytes(&vs_blob), None, Some(&mut vs))?;
            let mut ps = None;
            device.CreatePixelShader(blob_bytes(&ps_blob), None, Some(&mut ps))?;
            let mut ps_content = None;
            device.CreatePixelShader(blob_bytes(&ps_content_blob), None, Some(&mut ps_content))?;
            let mut blend_desc = D3D11_BLEND_DESC::default();
            blend_desc.RenderTarget[0] = D3D11_RENDER_TARGET_BLEND_DESC {
                BlendEnable: true.into(),
                SrcBlend: D3D11_BLEND_ONE,
                DestBlend: D3D11_BLEND_INV_SRC_ALPHA,
                BlendOp: D3D11_BLEND_OP_ADD,
                SrcBlendAlpha: D3D11_BLEND_ONE,
                DestBlendAlpha: D3D11_BLEND_INV_SRC_ALPHA,
                BlendOpAlpha: D3D11_BLEND_OP_ADD,
                RenderTargetWriteMask: D3D11_COLOR_WRITE_ENABLE_ALL.0 as u8,
            };
            let mut blend = None;
            device.CreateBlendState(&blend_desc, Some(&mut blend))?;
            let cb_desc = D3D11_BUFFER_DESC {
                ByteWidth: size_of::<Constants>() as u32,
                Usage: D3D11_USAGE_DYNAMIC,
                BindFlags: D3D11_BIND_CONSTANT_BUFFER.0 as u32,
                CPUAccessFlags: D3D11_CPU_ACCESS_WRITE.0 as u32,
                ..Default::default()
            };
            let mut constants = None;
            device.CreateBuffer(&cb_desc, None, Some(&mut constants))?;

            let mut rtv = None;
            device.CreateRenderTargetView(back, None, Some(&mut rtv))?;

            let d2d_factory: ID2D1Factory1 = D2D1CreateFactory(
                D2D1_FACTORY_TYPE_SINGLE_THREADED,
                Some(&D2D1_FACTORY_OPTIONS::default()),
            )?;
            let d2d_device = d2d_factory.CreateDevice(&dxgi_device)?;
            let d2d = d2d_device.CreateDeviceContext(D2D1_DEVICE_CONTEXT_OPTIONS_NONE)?;
            // Tekstur offscreen untuk konten: target Direct2D sekaligus input shader.
            let tex_desc = D3D11_TEXTURE2D_DESC {
                Width: size.0,
                Height: size.1,
                MipLevels: 1,
                ArraySize: 1,
                Format: DXGI_FORMAT_B8G8R8A8_UNORM,
                SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                Usage: D3D11_USAGE_DEFAULT,
                BindFlags: (D3D11_BIND_RENDER_TARGET.0 | D3D11_BIND_SHADER_RESOURCE.0) as u32,
                CPUAccessFlags: 0,
                MiscFlags: 0,
            };
            let mut content_tex = None;
            device.CreateTexture2D(&tex_desc, None, Some(&mut content_tex))?;
            let content_tex = content_tex.unwrap();
            let mut content_srv = None;
            device.CreateShaderResourceView(&content_tex, None, Some(&mut content_srv))?;
            let surface: IDXGISurface = content_tex.cast()?;
            let dpi = 96.0 * scale;
            let props = D2D1_BITMAP_PROPERTIES1 {
                pixelFormat: D2D1_PIXEL_FORMAT {
                    format: DXGI_FORMAT_B8G8R8A8_UNORM,
                    alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
                },
                dpiX: dpi,
                dpiY: dpi,
                bitmapOptions: D2D1_BITMAP_OPTIONS_TARGET | D2D1_BITMAP_OPTIONS_CANNOT_DRAW,
                colorContext: ManuallyDrop::new(None),
            };
            let content_bitmap = d2d.CreateBitmapFromDxgiSurface(&surface, Some(&props))?;
            d2d.SetTarget(&content_bitmap);
            d2d.SetDpi(dpi, dpi);
            d2d.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);

            let dwrite: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?;
            let cache = ContentCache::new(&d2d_factory, dwrite, &d2d)?;

            let renderer = Self {
                context,
                output,
                rtv: rtv.unwrap(),
                vs: vs.unwrap(),
                ps: ps.unwrap(),
                ps_content: ps_content.unwrap(),
                blend: blend.unwrap(),
                constants: constants.unwrap(),
                content_srv: content_srv.unwrap(),
                content_bitmap,
                last_fingerprint: None,
                outline: 0.0,
                d2d,
                effects: Vec::new(),
                cache,
                size,
                scale,
                adapter,
                bar_layer,
            };
            renderer.warm_up()?;
            Ok(renderer)
        }
    }

    /// DrawText pertama memuat font & glyph cache DirectWrite (±40 ms); lakukan saat startup.
    fn warm_up(&self) -> Result<()> {
        unsafe {
            self.d2d.BeginDraw();
            self.cache.warm_up(&self.d2d);
            self.d2d.EndDraw(None, None).context("warm-up")?;
        }
        Ok(())
    }

    pub fn waitable(&self) -> Option<HANDLE> {
        match &self.output {
            Output::Window(c) => c.waitable,
            #[cfg(test)]
            Output::Texture(_) => None,
        }
    }

    /// Device komposisi jendela island (untuk jendela tambahan di belakangnya).
    fn dcomp(&self) -> Option<&IDCompositionDevice> {
        match &self.output {
            Output::Window(c) => Some(&c.dcomp),
            #[cfg(test)]
            Output::Texture(_) => None,
        }
    }

    /// `true` jika bar visualizer ditangani DirectComposition (tidak butuh frame penuh).
    pub fn has_bar_layer(&self) -> bool {
        self.bar_layer.is_some()
    }

    /// Kirim keyframe bar berikutnya ke DWM (tanpa Present). `false` jika bar tidak tampil.
    pub fn animate_bars(&mut self, levels: Option<[f32; content::BAR_COUNT]>, now: f64) -> Result<bool> {
        match &mut self.bar_layer {
            Some(layer) if layer.is_attached() => {
                layer.animate(levels, now)?;
                Ok(true)
            }
            _ => Ok(false),
        }
    }

    /// Aksesibilitas: skala teks, kontras tinggi (garis tepi putih + teks lebih terang), bahasa.
    pub fn set_accessibility(&mut self, text_scale: f32, high_contrast: bool, english: bool) -> Result<()> {
        if self.cache.set_style(text_scale, high_contrast, english)? {
            self.last_fingerprint = None;
        }
        self.outline = if high_contrast {
            (1.5 * self.scale).max(1.0)
        } else {
            0.0
        };
        Ok(())
    }

    /// Angka di adegan ini: (teks, lebar alami, lebar yang tersedia).
    #[cfg(test)]
    pub fn numbers(&self, nodes: &[Placed]) -> Vec<(String, f32, f32)> {
        self.cache.numbers(nodes)
    }

    /// Unggah album art ke GPU (sekali per gambar).
    pub fn ensure_image(&mut self, art: &Artwork) -> Result<()> {
        self.cache.ensure_image(&self.d2d, art)
    }

    /// Buang gambar yang tidak dipakai lagi.
    pub fn retain_images(&mut self, keep: &[u64]) {
        self.cache.retain_images(keep);
    }

    pub fn render(&mut self, f: &FrameInput) -> Result<()> {
        let s = self.scale;
        let g = &f.shape;
        let has_content = (!f.nodes.is_empty() && g.opacity > 0.001) || f.overlay.is_some();

        // Saat diam, bar visualizer TIDAK digambar Direct2D. Utamanya bar menjadi visual
        // DirectComposition yang dianimasikan DWM (tanpa Present); fallback: SDF di shader.
        let steady = !f.transitioning && g.opacity > 0.999 && g.lift == 0.0;
        let bars_node = f.nodes.iter().find(|p| is_bars(p) && p.presence >= 0.995);
        let mut layer_bars = false;
        if let Some(layer) = &mut self.bar_layer {
            match (steady, bars_node.map(|p| (p, &p.node.content))) {
                (true, Some((p, Content::Bars { tint, active }))) => {
                    let spec = bars::BarSpec {
                        frame: p.frame,
                        tint: *tint,
                        active: *active,
                        content_scale: g.content_scale,
                        cx: g.cx,
                    };
                    layer.show(&self.d2d, spec, f.levels, f.now)?;
                    layer_bars = true;
                }
                _ => layer.hide()?,
            }
        }
        let shader_bars = steady && !layer_bars;
        let external_bars = layer_bars || shader_bars;
        let mut bars = [[0.0f32; 4]; content::BAR_COUNT];
        let mut bar_color = [0.0f32; 4];
        let mut bar_count = 0.0;
        if shader_bars
            && let Some(p) = f.nodes.iter().find(|p| is_bars(p))
            && let Content::Bars { tint, active } = &p.node.content
        {
            let (rects, color) = content::bar_layout(p.frame, *tint, *active, f.levels, f.now);
            let k = g.content_scale;
            for (out, r) in bars.iter_mut().zip(rects) {
                let x = g.cx + (r.x + g.shift_x - g.cx) * k;
                let y = shape::TOP + (r.y - shape::TOP) * k;
                *out = [x * s, y * s, r.w * k * s, r.h * k * s];
            }
            bar_color = [color.r * color.a, color.g * color.a, color.b * color.a, color.a];
            bar_count = content::BAR_COUNT as f32;
        }

        if has_content {
            let fingerprint = self.cache.fingerprint(f, external_bars);
            if self.last_fingerprint != Some(fingerprint) {
                unsafe { self.draw_content(f, external_bars)? };
                self.last_fingerprint = Some(fingerprint);
            }
        } else {
            self.last_fingerprint = None;
        }

        // Mode notch: kotak diperpanjang melewati tepi layar, jadi sudut atasnya tidak terlihat.
        let (top, extend) = if g.notch {
            (shape::notch_shift(s) as f32, notch_extend(g))
        } else {
            (0.0, 0.0)
        };
        let constants = Constants {
            pill: [
                g.cx * s,
                (g.cy - extend / 2.0) * s,
                g.hw * s,
                (g.hh + extend / 2.0) * s,
            ],
            bubble: match g.bubble {
                Some((x, y, r)) => [x * s, y * s, r * s, 1.0],
                None => [0.0; 4],
            },
            // Garis tipis hanya butuh bayangan tipis; bahu notch mengempis bersamanya.
            params: [
                g.radius * s,
                g.gooey * s,
                0.28,
                shape::SHADOW * (1.0 - 0.75 * g.line) * s,
            ],
            extra: [
                g.opacity,
                self.outline,
                top,
                shape::SHOULDER * ((g.hh * 2.0 - shape::LINE_H) / 20.0).clamp(0.0, 1.0) * s,
            ],
            tint: [f.line.r * g.line, f.line.g * g.line, f.line.b * g.line, 0.0],
            bar_color,
            bar_info: [bar_count, 0.0, 0.0, 0.0],
            bars,
        };

        unsafe {
            let ctx = &self.context;
            let mut mapped = D3D11_MAPPED_SUBRESOURCE::default();
            ctx.Map(&self.constants, 0, D3D11_MAP_WRITE_DISCARD, 0, Some(&mut mapped))?;
            std::ptr::copy_nonoverlapping(&constants, mapped.pData as *mut Constants, 1);
            ctx.Unmap(&self.constants, 0);

            ctx.OMSetRenderTargets(Some(&[Some(self.rtv.clone())]), None);
            ctx.RSSetViewports(Some(&[D3D11_VIEWPORT {
                TopLeftX: 0.0,
                TopLeftY: 0.0,
                Width: self.size.0 as f32,
                Height: self.size.1 as f32,
                MinDepth: 0.0,
                MaxDepth: 1.0,
            }]));
            ctx.ClearRenderTargetView(&self.rtv, &[0.0, 0.0, 0.0, 0.0]);
            ctx.IASetPrimitiveTopology(D3D11_PRIMITIVE_TOPOLOGY_TRIANGLELIST);
            ctx.IASetInputLayout(None);
            ctx.VSSetShader(&self.vs, None);
            ctx.PSSetConstantBuffers(0, Some(&[Some(self.constants.clone())]));

            // 1. Bentuk.
            ctx.OMSetBlendState(None, None, 0xffff_ffff);
            ctx.PSSetShader(&self.ps, None);
            ctx.Draw(3, 0);

            // 2. Konten (tekstur cache) + bar visualizer, ditumpuk premultiplied.
            if has_content {
                ctx.OMSetBlendState(&self.blend, None, 0xffff_ffff);
                ctx.PSSetShader(&self.ps_content, None);
                ctx.PSSetShaderResources(0, Some(&[Some(self.content_srv.clone())]));
                ctx.Draw(3, 0);
                ctx.PSSetShaderResources(0, Some(&[None]));
            }

            match &self.output {
                Output::Window(c) => c.swapchain.Present(1, DXGI_PRESENT(0)).ok().context("Present")?,
                #[cfg(test)]
                Output::Texture(_) => {}
            }
        }
        Ok(())
    }

    fn effect_pair(&mut self, i: usize) -> Result<(ID2D1Effect, ID2D1Effect)> {
        while self.effects.len() <= i {
            unsafe {
                let blur = self.d2d.CreateEffect(&CLSID_D2D1GaussianBlur)?;
                let opacity = self.d2d.CreateEffect(&CLSID_D2D1Opacity)?;
                opacity.SetInput(0, &blur.GetOutput()?, false);
                self.effects.push((blur, opacity));
            }
        }
        Ok(self.effects[i].clone())
    }

    /// Konten: node yang muncul/keluar direkam ke command list lalu digambar dengan
    /// blur + fade + skala (gaya Dynamic Island); sisanya digambar langsung.
    unsafe fn draw_content(&mut self, f: &FrameInput, shader_bars: bool) -> Result<()> {
        unsafe {
            let d2d = self.d2d.clone();
            let g = f.shape;
            d2d.BeginDraw();

            // Pass 1: rekam node yang sedang transisi.
            let mut recorded: Vec<Option<ID2D1CommandList>> = Vec::with_capacity(f.nodes.len());
            for p in f.nodes {
                if f.blur && p.presence < 0.995 && !(shader_bars && is_bars(p)) {
                    let list = d2d.CreateCommandList()?;
                    d2d.SetTarget(&list);
                    d2d.SetTransform(&Matrix3x2::identity());
                    self.cache.draw_node(&d2d, p, f)?;
                    list.Close()?;
                    recorded.push(Some(list));
                } else {
                    recorded.push(None);
                }
            }
            d2d.SetTarget(&self.content_bitmap);
            d2d.Clear(Some(&windows::Win32::Graphics::Direct2D::Common::D2D1_COLOR_F {
                r: 0.0,
                g: 0.0,
                b: 0.0,
                a: 0.0,
            }));

            // Pass 2: konten dipotong mengikuti bentuk pil (+ lingkaran). Layer bermask cukup
            // mahal, jadi hanya dipakai selama transisi; saat diam semua node sudah di dalam pil.
            let clip = f.transitioning || g.opacity < 0.999 || g.lift != 0.0;
            if !f.nodes.is_empty() && g.opacity > 0.001 {
                d2d.SetTransform(&Matrix3x2::identity());
                if clip {
                    let mask = self.cache.shape_mask(&g)?;
                    let params = D2D1_LAYER_PARAMETERS1 {
                        contentBounds: D2D_RECT_F {
                            left: -1e6,
                            top: -1e6,
                            right: 1e6,
                            bottom: 1e6,
                        },
                        geometricMask: ManuallyDrop::new(Some(mask)),
                        maskAntialiasMode: D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
                        maskTransform: Matrix3x2::identity(),
                        opacity: g.opacity,
                        opacityBrush: ManuallyDrop::new(None),
                        layerOptions: D2D1_LAYER_OPTIONS1_NONE,
                    };
                    d2d.PushLayer(&params, None);
                    let _ = ManuallyDrop::into_inner(params.geometricMask);
                }

                // Konten ikut geseran swipe (shift_x, lift), lalu skala hover/tekan berporos di
                // tengah-atas pil (cx sudah termasuk geseran).
                let base = Matrix3x2::translation(g.shift_x, 0.0)
                    * Matrix3x2::scale_around(
                        g.content_scale,
                        g.content_scale,
                        Vector2 {
                            x: g.cx,
                            y: shape::TOP,
                        },
                    )
                    * Matrix3x2::translation(0.0, g.lift);
                d2d.SetTransform(&base);
                for (i, (p, list)) in f.nodes.iter().zip(&recorded).enumerate() {
                    if shader_bars && is_bars(p) {
                        continue; // digambar shader
                    }
                    match list {
                        Some(list) => {
                            let (blur, opacity) = self.effect_pair(i)?;
                            let sigma = (1.0 - p.presence) * 7.0;
                            blur.SetInput(0, list, false);
                            blur.SetValue(
                                D2D1_GAUSSIANBLUR_PROP_STANDARD_DEVIATION.0 as u32,
                                D2D1_PROPERTY_TYPE_FLOAT,
                                &sigma.to_ne_bytes(),
                            )?;
                            opacity.SetValue(
                                D2D1_OPACITY_PROP_OPACITY.0 as u32,
                                D2D1_PROPERTY_TYPE_FLOAT,
                                &p.presence.to_ne_bytes(),
                            )?;
                            let k = 0.86 + 0.14 * p.presence;
                            let center = Vector2 {
                                x: p.frame.center_x(),
                                y: p.frame.center_y(),
                            };
                            d2d.SetTransform(&(Matrix3x2::scale_around(k, k, center) * base));
                            d2d.DrawImage(
                                &opacity.GetOutput()?,
                                None,
                                None,
                                D2D1_INTERPOLATION_MODE_LINEAR,
                                windows::Win32::Graphics::Direct2D::Common::D2D1_COMPOSITE_MODE_SOURCE_OVER,
                            );
                            d2d.SetTransform(&base);
                        }
                        None if p.presence < 0.995 => {
                            // Reduced motion: fade saja.
                            let fade = D2D1_LAYER_PARAMETERS1 {
                                contentBounds: D2D_RECT_F {
                                    left: -1e6,
                                    top: -1e6,
                                    right: 1e6,
                                    bottom: 1e6,
                                },
                                geometricMask: ManuallyDrop::new(None),
                                maskAntialiasMode: D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
                                maskTransform: Matrix3x2::identity(),
                                opacity: p.presence,
                                opacityBrush: ManuallyDrop::new(None),
                                layerOptions: D2D1_LAYER_OPTIONS1_NONE,
                            };
                            d2d.PushLayer(&fade, None);
                            self.cache.draw_node(&d2d, p, f)?;
                            d2d.PopLayer();
                        }
                        None => self.cache.draw_node(&d2d, p, f)?,
                    }
                }
                d2d.SetTransform(&Matrix3x2::identity());
                if clip {
                    d2d.PopLayer();
                }
            }

            if let Some(text) = f.overlay {
                self.cache.draw_overlay(&d2d, text)?;
            }
            d2d.EndDraw(None, None).context("EndDraw")?;
        }
        Ok(())
    }
}

/// Perpanjangan bentuk ke atas (DIP) di mode notch: cukup untuk menyembunyikan sudut atas.
fn notch_extend(g: &ShapeGeometry) -> f32 {
    g.radius + shape::TOP
}

fn is_bars(p: &Placed) -> bool {
    matches!(p.node.content, Content::Bars { .. })
}
