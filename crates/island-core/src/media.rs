//! Model "Now Playing" yang dikirim provider media ke UI.

use std::hash::{DefaultHasher, Hash, Hasher};
use std::sync::Arc;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlaybackStatus {
    Playing,
    Paused,
    Stopped,
    Other,
}

/// Album art yang sudah di-decode: persegi, BGRA premultiplied.
#[derive(Clone, Debug)]
pub struct Artwork {
    pub id: u64,
    pub size: u32,
    pub pixels: Arc<Vec<u8>>,
    /// Warna dominan (RGB) untuk tint visualizer & progress.
    pub dominant: [u8; 3],
}

#[derive(Clone, Debug)]
pub struct MediaSnapshot {
    /// AppUserModelId sumber (mis. `Spotify.exe`, `Chrome`).
    pub app_id: String,
    pub app_name: String,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub status: PlaybackStatus,
    pub can_toggle: bool,
    pub can_next: bool,
    pub can_previous: bool,
    pub can_seek: bool,
    /// Posisi (detik) yang dilaporkan app pada `position_unix`.
    pub position: f64,
    pub duration: f64,
    /// Waktu (detik sejak epoch Unix) saat `position` valid.
    pub position_unix: f64,
    pub rate: f64,
    pub artwork: Option<Artwork>,
}

impl MediaSnapshot {
    pub fn is_playing(&self) -> bool {
        self.status == PlaybackStatus::Playing
    }

    /// Posisi saat ini. App (mis. Chrome) jarang melaporkan posisi, jadi diekstrapolasi.
    pub fn position_at(&self, unix_now: f64) -> f64 {
        let pos = if self.is_playing() {
            self.position + (unix_now - self.position_unix).max(0.0) * self.rate
        } else {
            self.position
        };
        if self.duration > 0.0 {
            pos.clamp(0.0, self.duration)
        } else {
            pos.max(0.0)
        }
    }

    /// Identitas lagu/video (berubah saat ganti lagu).
    pub fn track_key(&self) -> u64 {
        let mut h = DefaultHasher::new();
        (&self.app_id, &self.title, &self.artist, &self.album).hash(&mut h);
        h.finish()
    }

    /// Sama secara visual dengan snapshot lain (untuk dedupe event ganda dari GSMTC).
    pub fn same_as(&self, o: &MediaSnapshot) -> bool {
        self.app_id == o.app_id
            && self.title == o.title
            && self.artist == o.artist
            && self.album == o.album
            && self.status == o.status
            && self.can_toggle == o.can_toggle
            && self.can_next == o.can_next
            && self.can_previous == o.can_previous
            && self.can_seek == o.can_seek
            && (self.duration - o.duration).abs() < 0.5
            && (self.position_at(o.position_unix) - o.position).abs() < 1.0
            && self.artwork.as_ref().map(|a| a.id) == o.artwork.as_ref().map(|a| a.id)
    }
}

#[cfg(test)]
pub(crate) fn sample(status: PlaybackStatus) -> MediaSnapshot {
    MediaSnapshot {
        app_id: "Spotify.exe".into(),
        app_name: "Spotify".into(),
        title: "Lagu".into(),
        artist: "Artis".into(),
        album: String::new(),
        status,
        can_toggle: true,
        can_next: true,
        can_previous: true,
        can_seek: true,
        position: 30.0,
        duration: 200.0,
        position_unix: 1_000.0,
        rate: 1.0,
        artwork: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn position_is_extrapolated_only_while_playing() {
        let playing = sample(PlaybackStatus::Playing);
        assert_eq!(playing.position_at(1_010.0), 40.0);
        assert_eq!(playing.position_at(5_000.0), 200.0, "dibatasi durasi");
        let paused = sample(PlaybackStatus::Paused);
        assert_eq!(paused.position_at(1_010.0), 30.0);
    }

    #[test]
    fn duplicate_events_are_detected() {
        let a = sample(PlaybackStatus::Playing);
        let mut b = a.clone();
        b.position = 35.0;
        b.position_unix = 1_005.0; // laporan baru yang konsisten
        assert!(a.same_as(&b));
        b.position = 90.0; // seek
        assert!(!a.same_as(&b));
    }
}
