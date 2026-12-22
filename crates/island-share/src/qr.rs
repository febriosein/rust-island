//! Kode QR dari alamat unduhan.

use qrcodegen::{QrCode, QrCodeEcc, QrSegment, Version};

/// Tepi kosong wajib di sekeliling QR (standar: 4 modul) agar kamera mengenalinya.
const QUIET: usize = 4;
/// Alamat kita (≤ 45 huruf) selalu muat di versi 3 = 29 modul, jadi ukuran kotaknya tetap.
const VERSION: u8 = 3;

/// Kotak QR termasuk tepi kosongnya; `true` = hitam.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Qr {
    pub size: usize,
    dark: Vec<bool>,
}

impl Qr {
    /// `None` bila teksnya tidak muat (tidak terjadi untuk alamat LAN).
    pub fn new(text: &str) -> Option<Self> {
        let segments = QrSegment::make_segments(text);
        // Koreksi galat dinaikkan otomatis selama masih muat di versi yang sama.
        let code = QrCode::encode_segments_advanced(
            &segments,
            QrCodeEcc::Low,
            Version::new(VERSION),
            Version::new(10),
            None,
            true,
        )
        .ok()?;
        let inner = code.size() as usize;
        let size = inner + QUIET * 2;
        let mut dark = vec![false; size * size];
        for y in 0..inner {
            for x in 0..inner {
                dark[(y + QUIET) * size + x + QUIET] = code.get_module(x as i32, y as i32);
            }
        }
        Some(Self { size, dark })
    }

    pub fn is_dark(&self, x: usize, y: usize) -> bool {
        self.dark[y * self.size + x]
    }

    /// Gambar BGRA persegi dengan `scale` piksel per modul: (sisi, piksel).
    pub fn to_bgra(&self, scale: usize) -> (u32, Vec<u8>) {
        let side = self.size * scale;
        let mut pixels = Vec::with_capacity(side * side * 4);
        for y in 0..side {
            for x in 0..side {
                let v = if self.is_dark(x / scale, y / scale) {
                    0
                } else {
                    255
                };
                pixels.extend_from_slice(&[v, v, v, 255]);
            }
        }
        (side as u32, pixels)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn decode(qr: &Qr, scale: usize) -> String {
        let (side, px) = qr.to_bgra(scale);
        let side = side as usize;
        let mut image =
            rqrr::PreparedImage::prepare_from_greyscale(side, side, |x, y| px[(y * side + x) * 4]);
        let grids = image.detect_grids();
        assert_eq!(grids.len(), 1, "tepat satu QR");
        grids[0].decode().expect("QR terbaca").1
    }

    #[test]
    fn a_scanner_reads_back_the_address() {
        for url in [
            "http://10.0.0.2:5000/AAAAAAAAAAAAAAAA",
            "http://192.168.100.100:65535/a-_Z09xYqQ7mNb2c",
        ] {
            let qr = Qr::new(url).unwrap();
            assert_eq!(qr.size, 37, "ukuran kotak tetap untuk alamat LAN mana pun");
            assert_eq!(decode(&qr, 4), url);
            assert_eq!(decode(&qr, 10), url);
        }
    }

    #[test]
    fn keeps_the_quiet_zone_white() {
        let qr = Qr::new("http://10.0.0.2:5000/AAAAAAAAAAAAAAAA").unwrap();
        for i in 0..qr.size {
            for edge in 0..QUIET {
                assert!(!qr.is_dark(i, edge) && !qr.is_dark(edge, i));
                assert!(!qr.is_dark(i, qr.size - 1 - edge) && !qr.is_dark(qr.size - 1 - edge, i));
            }
        }
        assert!(qr.is_dark(QUIET, QUIET), "sudut penanda");
    }
}
