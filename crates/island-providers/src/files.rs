//! File untuk shelf: nama tampilan, thumbnail/ikon Explorer, dan membuka file.

use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::Path;
use std::sync::Arc;

use island_core::Artwork;
use windows::Win32::Foundation::SIZE;
use windows::Win32::Graphics::Gdi::{
    BI_RGB, BITMAP, BITMAPINFO, BITMAPINFOHEADER, CreateCompatibleDC, DIB_RGB_COLORS, DeleteDC, DeleteObject,
    GetDIBits, GetObjectW, HBITMAP, HGDIOBJ,
};
use windows::Win32::UI::Shell::{IShellItemImageFactory, SHCreateItemFromParsingName, SIIGBF_BIGGERSIZEOK};
use windows::core::HSTRING;

/// Ukuran thumbnail (px) — ubin shelf 48 DIP pada skala hingga 200%.
const THUMB: i32 = 96;

/// Id stabil untuk file (dipakai sebagai id gambar & kunci node).
pub fn file_id(path: &Path) -> u64 {
    let mut h = DefaultHasher::new();
    ("shelf", path).hash(&mut h);
    h.finish()
}

pub fn display_name(path: &Path) -> String {
    path.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| path.display().to_string())
}

/// Thumbnail (gambar/video/PDF) atau ikon file seperti di Explorer, dipusatkan dalam
/// kotak persegi transparan.
pub fn thumbnail(path: &Path) -> Option<Artwork> {
    shell_image(&HSTRING::from(path.as_os_str()), file_id(path))
}

/// Ikon app dari daftar aplikasi Windows, sama seperti di menu Start: berlaku untuk app Store maupun
/// app biasa. `None` bila app tidak ada di daftar itu.
pub fn app_icon(app_id: &str, id: u64) -> Option<Artwork> {
    shell_image(&HSTRING::from(format!("shell:AppsFolder\\{app_id}")), id).map(trim)
}

/// Buang tepi transparan (lebar pada ikon app Store) supaya semua ikon app tampil sama besar.
pub(crate) fn trim(art: Artwork) -> Artwork {
    let n = art.size as usize;
    let (mut left, mut top, mut right, mut bottom) = (n, n, 0, 0);
    for (i, p) in art.pixels.as_chunks::<4>().0.iter().enumerate() {
        if p[3] > 8 {
            let (x, y) = (i % n, i / n);
            left = left.min(x);
            right = right.max(x + 1);
            top = top.min(y);
            bottom = bottom.max(y + 1);
        }
    }
    let side = right.saturating_sub(left).max(bottom.saturating_sub(top));
    if side == 0 || side == n {
        return art;
    }
    // Persegi berpusat di isinya, digeser secukupnya agar tidak keluar gambar.
    let x0 = ((left + right).saturating_sub(side) / 2).min(n - side);
    let y0 = ((top + bottom).saturating_sub(side) / 2).min(n - side);
    let mut pixels = Vec::with_capacity(side * side * 4);
    for y in y0..y0 + side {
        let from = (y * n + x0) * 4;
        pixels.extend_from_slice(&art.pixels[from..from + side * 4]);
    }
    Artwork {
        size: side as u32,
        pixels: Arc::new(pixels),
        ..art
    }
}

fn shell_image(name: &HSTRING, id: u64) -> Option<Artwork> {
    unsafe {
        let factory: IShellItemImageFactory = SHCreateItemFromParsingName(name, None).ok()?;
        let bitmap = factory
            .GetImage(SIZE { cx: THUMB, cy: THUMB }, SIIGBF_BIGGERSIZEOK)
            .ok()?;
        let result = read_bitmap(bitmap, id);
        let _ = DeleteObject(HGDIOBJ(bitmap.0));
        result
    }
}

unsafe fn read_bitmap(bitmap: HBITMAP, id: u64) -> Option<Artwork> {
    let mut info = BITMAP::default();
    let n = unsafe {
        GetObjectW(
            HGDIOBJ(bitmap.0),
            size_of::<BITMAP>() as i32,
            Some(&mut info as *mut _ as *mut _),
        )
    };
    if n == 0 || info.bmWidth <= 0 || info.bmHeight == 0 {
        return None;
    }
    let (w, h) = (info.bmWidth, info.bmHeight.abs());
    let mut bmi = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: w,
            biHeight: -h, // top-down
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        ..Default::default()
    };
    let mut src = vec![0u8; (w * h * 4) as usize];
    unsafe {
        let dc = CreateCompatibleDC(None);
        let lines = GetDIBits(
            dc,
            bitmap,
            0,
            h as u32,
            Some(src.as_mut_ptr() as *mut _),
            &mut bmi,
            DIB_RGB_COLORS,
        );
        let _ = DeleteDC(dc);
        if lines == 0 {
            return None;
        }
    }
    // Thumbnail foto biasanya tanpa alpha (semua 0) → buat opak.
    if src.as_chunks::<4>().0.iter().all(|p| p[3] == 0) {
        for p in src.as_chunks_mut::<4>().0 {
            p[3] = 255;
        }
    }
    let size = w.max(h) as u32;
    let mut pixels = vec![0u8; (size * size * 4) as usize];
    let (ox, oy) = ((size as i32 - w) / 2, (size as i32 - h) / 2);
    for y in 0..h {
        let from = (y * w * 4) as usize;
        let to = (((y + oy) * size as i32 + ox) * 4) as usize;
        pixels[to..to + (w * 4) as usize].copy_from_slice(&src[from..from + (w * 4) as usize]);
    }
    Some(Artwork {
        id,
        size,
        pixels: Arc::new(pixels),
        dominant: [128, 128, 128],
    })
}

/// Buka file dengan app bawaannya.
pub fn open(path: &Path) {
    crate::apps::shell_open(&HSTRING::from(path.as_os_str()), "file");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn transparent_border_is_trimmed() {
        // Kanvas 10×10, isi 4×2 mulai (3, 7): persegi 4×4 berpusat di isinya, tetap di dalam kanvas.
        let mut pixels = vec![0u8; 400];
        for (x, y) in (7..9).flat_map(|y| (3..7).map(move |x| (x, y))) {
            pixels[(y * 10 + x) * 4 + 3] = 255;
        }
        let art = Artwork {
            id: 1,
            size: 10,
            pixels: Arc::new(pixels),
            dominant: [0; 3],
        };
        let small = trim(art.clone());
        assert_eq!((small.id, small.size), (1, 4));
        let rows: Vec<bool> = (0..4).map(|y| small.pixels[y * 16 + 3] == 255).collect();
        assert_eq!(rows, [false, true, true, false]);
        // Kosong atau sudah penuh: tidak diubah.
        let empty = Artwork {
            pixels: Arc::new(vec![0; 400]),
            ..art
        };
        assert_eq!(trim(empty).size, 10);
    }

    #[test]
    fn unknown_app_has_no_icon() {
        assert!(app_icon("Uji.Island.Tidak.Ada", 1).is_none());
    }
}
