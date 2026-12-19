//! Decode album art dengan WIC: crop tengah menjadi persegi (thumbnail video bisa 16:9),
//! kecilkan, dan hitung warna dominan.

use std::sync::Arc;

use anyhow::Result;
use island_core::Artwork;
use windows::Win32::Graphics::Imaging::{
    CLSID_WICImagingFactory, GUID_WICPixelFormat32bppPBGRA, IWICImagingFactory, WICBitmapDitherTypeNone,
    WICBitmapInterpolationModeFant, WICBitmapPaletteTypeCustom, WICDecodeMetadataCacheOnDemand, WICRect,
};
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance};

/// Cukup untuk 56 DIP di skala 300%.
pub const SIZE: u32 = 192;

/// Decode bytes gambar (PNG/JPEG/…) menjadi album art persegi BGRA premultiplied.
/// Thread pemanggil harus sudah memanggil `CoInitializeEx`.
pub fn decode(bytes: &[u8], id: u64) -> Result<Artwork> {
    let pixels = unsafe {
        let wic: IWICImagingFactory = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?;
        let stream = wic.CreateStream()?;
        stream.InitializeFromMemory(bytes)?;
        let decoder =
            wic.CreateDecoderFromStream(&stream, std::ptr::null(), WICDecodeMetadataCacheOnDemand)?;
        let frame = decoder.GetFrame(0)?;
        let (mut w, mut h) = (0, 0);
        frame.GetSize(&mut w, &mut h)?;
        let side = w.min(h).max(1);
        let rect = WICRect {
            X: ((w - side) / 2) as i32,
            Y: ((h - side) / 2) as i32,
            Width: side as i32,
            Height: side as i32,
        };
        let clipper = wic.CreateBitmapClipper()?;
        clipper.Initialize(&frame, &rect)?;
        let scaler = wic.CreateBitmapScaler()?;
        scaler.Initialize(&clipper, SIZE, SIZE, WICBitmapInterpolationModeFant)?;
        let converter = wic.CreateFormatConverter()?;
        converter.Initialize(
            &scaler,
            &GUID_WICPixelFormat32bppPBGRA,
            WICBitmapDitherTypeNone,
            None,
            0.0,
            WICBitmapPaletteTypeCustom,
        )?;
        let mut pixels = vec![0u8; (SIZE * SIZE * 4) as usize];
        converter.CopyPixels(std::ptr::null(), SIZE * 4, &mut pixels)?;
        pixels
    };
    let dominant = dominant_color(&pixels);
    Ok(Artwork {
        id,
        size: SIZE,
        pixels: Arc::new(pixels),
        dominant,
    })
}

/// Histogram warna terkuantisasi (8 level per kanal), diberi bobot saturasi × kecerahan
/// agar warna "hidup" menang atas abu-abu/hitam.
pub fn dominant_color(bgra: &[u8]) -> [u8; 3] {
    let mut weight = [0f32; 512];
    let mut sum = [[0f32; 3]; 512];
    for px in bgra.as_chunks::<4>().0.iter().step_by(3) {
        let (b, g, r) = (px[0] as f32, px[1] as f32, px[2] as f32);
        let max = r.max(g).max(b);
        let min = r.min(g).min(b);
        let sat = if max > 0.0 { (max - min) / max } else { 0.0 };
        let w = sat * (max / 255.0) + 0.02;
        let bin = ((px[2] as usize >> 5) << 6) | ((px[1] as usize >> 5) << 3) | (px[0] as usize >> 5);
        weight[bin] += w;
        sum[bin][0] += r * w;
        sum[bin][1] += g * w;
        sum[bin][2] += b * w;
    }
    let best = (0..512)
        .max_by(|&a, &b| weight[a].total_cmp(&weight[b]))
        .unwrap_or(0);
    let w = weight[best].max(1e-6);
    [
        (sum[best][0] / w) as u8,
        (sum[best][1] / w) as u8,
        (sum[best][2] / w) as u8,
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vivid_color_beats_large_dark_area() {
        // 80% hitam, 20% merah → merah yang dipilih.
        let mut px = Vec::new();
        for i in 0..1000 {
            if i % 5 == 0 {
                px.extend([20, 20, 220, 255])
            } else {
                px.extend([5, 5, 5, 255])
            }
        }
        let [r, g, b] = dominant_color(&px);
        assert!(r > 150 && g < 60 && b < 60, "{r} {g} {b}");
    }
}
