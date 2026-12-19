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
use windows::Win32::UI::Shell::{
    IShellItemImageFactory, SHCreateItemFromParsingName, SIIGBF_BIGGERSIZEOK, ShellExecuteW,
};
use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
use windows::core::{HSTRING, w};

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
    unsafe {
        let factory: IShellItemImageFactory =
            SHCreateItemFromParsingName(&HSTRING::from(path.as_os_str()), None).ok()?;
        let bitmap = factory
            .GetImage(SIZE { cx: THUMB, cy: THUMB }, SIIGBF_BIGGERSIZEOK)
            .ok()?;
        let result = read_bitmap(bitmap, file_id(path));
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
    unsafe {
        ShellExecuteW(
            None,
            w!("open"),
            &HSTRING::from(path.as_os_str()),
            None,
            None,
            SW_SHOWNORMAL,
        );
    }
}
