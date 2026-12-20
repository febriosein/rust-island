//! Sumber data island dari Windows. Semua provider berjalan di thread sendiri dan
//! mengirim hasilnya lewat callback; UI thread tidak pernah menunggu API Windows yang lambat.

pub mod apps;
pub mod artwork;
pub mod audio;
pub mod files;
pub mod focus;
pub mod media;
pub mod notifications;
pub mod privacy;
pub mod quick;
pub mod system;

/// Detik sejak epoch Unix (jam dinding), dipakai untuk ekstrapolasi posisi lagu.
pub fn unix_now() -> f64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0.0, |d| d.as_secs_f64())
}
