//! Alert/HUD sistem: tampil sebentar menggantikan presentasi biasa, lalu kembali.

use crate::Color;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum LockKey {
    Caps,
    Num,
}

/// Radio yang bisa dinyalakan/dimatikan sendiri (Pusat Tindakan).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum RadioKind {
    Bluetooth,
    Wifi,
}

/// Mode daya Windows (Pengaturan → Sistem → Daya & baterai).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PowerMode {
    /// Efisiensi daya terbaik.
    Efficiency,
    Balanced,
    /// Performa terbaik.
    Performance,
}

#[derive(Clone, Debug, PartialEq)]
pub enum AlertKind {
    Volume {
        level: f32,
        muted: bool,
    },
    Brightness {
        level: f32,
    },
    /// Posisi lagu digeser dengan Shift+scroll (detik).
    Seek {
        position: f64,
        duration: f64,
        forward: bool,
    },
    Mic {
        muted: bool,
    },
    OutputDevice {
        name: String,
        headphones: bool,
    },
    Power {
        charging: bool,
        percent: Option<u8>,
    },
    LowBattery {
        percent: u8,
    },
    EnergySaver {
        on: bool,
    },
    Network {
        connected: bool,
        wifi: bool,
        name: String,
    },
    Unlocked,
    KeyLock {
        key: LockKey,
        on: bool,
    },
    /// Banner notifikasi Windows (`icon` = id gambar ikon app).
    Notification {
        id: u32,
        app_id: String,
        app: String,
        title: String,
        body: String,
        icon: Option<u64>,
        call: bool,
    },
    /// Kamera / mikrofon / perekaman layar mulai dipakai sebuah app.
    Privacy {
        kind: PrivacyKind,
        app: String,
    },
    /// Sesi Focus Windows mulai / selesai.
    Focus {
        active: bool,
    },
    /// Mode pesawat menyala/mati.
    Airplane {
        on: bool,
    },
    /// Bluetooth / Wi-Fi dinyalakan atau dimatikan.
    Radio {
        kind: RadioKind,
        on: bool,
    },
    /// Lampu malam (Night light) menyala/mati.
    NightLight {
        on: bool,
    },
    /// Mode daya berganti.
    PowerMode {
        mode: PowerMode,
    },
    /// Baterai terisi penuh selagi mengisi daya.
    BatteryFull,
    /// Pesan singkat dari island sendiri (mis. config tidak valid, hotkey bentrok).
    Notice {
        text: String,
        warning: bool,
    },
    /// Petunjuk cara memunculkan island lagi, pada beberapa kali pertama disembunyikan.
    TuckHint,
    /// Versi baru island tersedia (bergaya `Notice`); klik membuka halaman release `url`.
    Update {
        version: String,
        url: String,
    },
    /// Alert dari API (app/skrip lain): banner bila ada `text`.
    Custom {
        title: String,
        text: String,
        icon: Option<crate::view::Glyph>,
        image: Option<u64>,
        tint: Color,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PrivacyKind {
    Camera,
    Microphone,
    Screen,
}

/// Lebar pil saat alert tampil.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum AlertSize {
    Small,
    Medium,
    Large,
    /// Banner dua baris (notifikasi).
    Banner,
}

impl AlertKind {
    pub fn size(&self) -> AlertSize {
        match self {
            AlertKind::Unlocked => AlertSize::Small,
            AlertKind::Notification { .. } => AlertSize::Banner,
            AlertKind::Custom { text, .. } if !text.is_empty() => AlertSize::Banner,
            AlertKind::Custom { .. } => AlertSize::Large,
            AlertKind::Mic { .. }
            | AlertKind::KeyLock { .. }
            | AlertKind::Focus { .. }
            | AlertKind::Airplane { .. }
            | AlertKind::Radio { .. }
            | AlertKind::NightLight { .. } => AlertSize::Medium,
            _ => AlertSize::Large,
        }
    }

    /// Berapa lama alert tampil setelah perubahan terakhir (detik).
    pub fn duration(&self) -> f64 {
        match self {
            AlertKind::Volume { .. } | AlertKind::Brightness { .. } | AlertKind::Seek { .. } => 1.6,
            AlertKind::Unlocked => 1.8,
            AlertKind::Notification { call: true, .. } => 15.0,
            AlertKind::Notification { .. } => 5.0,
            AlertKind::Notice { .. } => 4.0,
            AlertKind::TuckHint => 2.0,
            // Bisa diklik: beri waktu sedikit lebih lama (kursor di atasnya juga menahannya).
            AlertKind::Update { .. } => 6.0,
            _ => 2.6,
        }
    }

    /// Alert sejenis diperbarui di tempat (mis. volume terus diubah) tanpa animasi ulang.
    pub fn same_category(&self, other: &AlertKind) -> bool {
        match (self, other) {
            (AlertKind::KeyLock { key: a, .. }, AlertKind::KeyLock { key: b, .. }) => a == b,
            (AlertKind::Notification { id: a, .. }, AlertKind::Notification { id: b, .. }) => a == b,
            (AlertKind::Privacy { kind: a, .. }, AlertKind::Privacy { kind: b, .. }) => a == b,
            (AlertKind::Radio { kind: a, .. }, AlertKind::Radio { kind: b, .. }) => a == b,
            _ => std::mem::discriminant(self) == std::mem::discriminant(other),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Alert {
    pub kind: AlertKind,
    /// Jam aplikasi saat alert pertama tampil.
    pub since: f64,
    /// Jam aplikasi saat alert berakhir.
    pub until: f64,
}

impl Alert {
    pub fn new(kind: AlertKind, now: f64) -> Self {
        let until = now + kind.duration();
        Self {
            kind,
            since: now,
            until,
        }
    }

    /// Perbarui isi alert sejenis dan perpanjang waktunya.
    pub fn refresh(&mut self, kind: AlertKind, now: f64) {
        self.until = now + kind.duration();
        self.kind = kind;
    }
}

/// Bersihkan nama perangkat audio Windows: "Headphones (WH-1000XM4)" → "WH-1000XM4".
pub fn friendly_device_name(raw: &str) -> String {
    const GENERIC: [&str; 7] = [
        "speakers",
        "speaker",
        "headphones",
        "headset",
        "headset earphone",
        "earphones",
        "headset microphone",
    ];
    if let (Some(open), true) = (raw.find(" ("), raw.ends_with(')')) {
        let outer = raw[..open].trim().to_ascii_lowercase();
        let inner = raw[open + 2..raw.len() - 1].trim();
        if GENERIC.contains(&outer.as_str()) && !inner.is_empty() {
            return inner.to_string();
        }
    }
    raw.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn categories() {
        let v1 = AlertKind::Volume {
            level: 0.2,
            muted: false,
        };
        let v2 = AlertKind::Volume {
            level: 0.8,
            muted: true,
        };
        assert!(v1.same_category(&v2));
        assert!(!v1.same_category(&AlertKind::Brightness { level: 0.2 }));
        let caps = AlertKind::KeyLock {
            key: LockKey::Caps,
            on: true,
        };
        let num = AlertKind::KeyLock {
            key: LockKey::Num,
            on: true,
        };
        assert!(!caps.same_category(&num));
    }

    #[test]
    fn refresh_extends_lifetime() {
        let mut a = Alert::new(
            AlertKind::Volume {
                level: 0.2,
                muted: false,
            },
            10.0,
        );
        assert_eq!(a.until, 11.6);
        a.refresh(
            AlertKind::Volume {
                level: 0.3,
                muted: false,
            },
            11.0,
        );
        assert_eq!(a.until, 12.6);
        assert_eq!(a.since, 10.0);
    }

    #[test]
    fn device_names() {
        assert_eq!(friendly_device_name("Headphones (WH-1000XM4)"), "WH-1000XM4");
        assert_eq!(
            friendly_device_name("Speakers (Realtek(R) Audio)"),
            "Realtek(R) Audio"
        );
        assert_eq!(
            friendly_device_name("LG ULTRAGEAR (NVIDIA High Definition Audio)"),
            "LG ULTRAGEAR (NVIDIA High Definition Audio)"
        );
        assert_eq!(friendly_device_name("AirPods Pro"), "AirPods Pro");
    }
}
