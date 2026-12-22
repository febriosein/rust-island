//! Konfigurasi island: `%APPDATA%\DynamicIsland\config.toml`.
//!
//! - Semua bagian & kolom punya default (`#[serde(default)]`), jadi file boleh berisi sebagian
//!   saja; kolom yang tidak dikenal diabaikan.
//! - File baru ditulis dari [`TEMPLATE`] (berkomentar). Saat Settings menyimpan, nilai diganti di
//!   dokumen yang ada sehingga komentar & urutan buatan pengguna tetap utuh ([`save_into`]).
//! - Nilai di luar batas dirapikan oleh [`Config::sanitized`].

mod hotkey;

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use toml_edit::{DocumentMut, Item, Table, TableLike, Value};

pub use hotkey::{HotkeySpec, ParseHotkeyError};

/// Isi file baru: semua nilai default + penjelasan.
pub const TEMPLATE: &str = include_str!("template.toml");

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub general: General,
    pub island: Island,
    pub media: Media,
    pub hud: Hud,
    pub notifications: Notifications,
    pub privacy: Privacy,
    pub focus: Focus,
    pub shelf: Shelf,
    pub timer: Timer,
    pub hotkeys: Hotkeys,
    pub accessibility: Accessibility,
    pub api: Api,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Language {
    /// Ikuti bahasa tampilan Windows (Indonesia → id, selain itu en).
    #[default]
    Auto,
    Id,
    En,
}

/// Pilihan tiga keadaan untuk fitur yang juga punya pengaturan Windows.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Toggle {
    #[default]
    System,
    On,
    Off,
}

impl Language {
    /// Bahasa untuk `auto`: Indonesia bila bahasa tampilan Windows Indonesia (`ui_lang` = LANGID)
    /// atau region Windows Indonesia (`geo` = "ID"), selain itu Inggris.
    pub fn resolve(self, ui_lang: u16, geo: &str) -> Language {
        match self {
            Language::Auto if ui_lang & 0x3FF == 0x21 || geo.eq_ignore_ascii_case("ID") => Language::Id,
            Language::Auto => Language::En,
            other => other,
        }
    }
}

impl Toggle {
    pub fn resolve(self, system: bool) -> bool {
        match self {
            Toggle::System => system,
            Toggle::On => true,
            Toggle::Off => false,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ClickAction {
    /// Klik = expand/collapse (default desktop).
    #[default]
    Expand,
    /// Persis iPhone: klik = buka app sumber, tahan = expand.
    OpenApp,
}

/// Alert yang tetap muncul selama island disembunyikan pengguna.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HiddenAlerts {
    /// Panggilan, alarm timer, dan baterai lemah.
    #[default]
    Important,
    All,
    None,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct General {
    pub language: Language,
    /// Jalankan island saat masuk Windows (`HKCU\...\Run`).
    pub autostart: bool,
    /// Beri tahu bila ada versi baru di GitHub Releases (dicek paling sering sekali sehari; hanya
    /// pemberitahuan, tanpa unduh / pasang otomatis).
    pub check_updates: bool,
}

impl Default for General {
    fn default() -> Self {
        Self {
            language: Language::Auto,
            autostart: false,
            check_updates: true,
        }
    }
}

/// Cara island duduk di layar.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum IslandStyle {
    /// Pil mengambang sedikit di bawah tepi atas (Dynamic Island).
    #[default]
    Pill,
    /// Menempel ke tepi atas layar, seperti notch.
    Notch,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Island {
    pub style: IslandStyle,
    /// `primary`, `active` (ikuti app aktif), atau id monitor (lihat crate `island-display`).
    pub monitor: String,
    pub click: ClickAction,
    pub hide_in_fullscreen: bool,
    /// Detik sebelum island menutup sendiri setelah kursor keluar.
    pub auto_collapse: f64,
    pub scroll_volume: bool,
    pub swipe_to_hide: bool,
    pub alerts_when_hidden: HiddenAlerts,
}

impl Default for Island {
    fn default() -> Self {
        Self {
            style: IslandStyle::Pill,
            monitor: "primary".into(),
            click: ClickAction::Expand,
            hide_in_fullscreen: true,
            auto_collapse: 1.6,
            scroll_volume: true,
            swipe_to_hide: true,
            alerts_when_hidden: HiddenAlerts::Important,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Media {
    pub enabled: bool,
    pub visualizer: bool,
    /// Sampul lagu terbang dari jendela app ke island saat musik mulai.
    pub absorb: bool,
    /// Detik media yang dijeda tetap tampil.
    pub linger: f64,
}

impl Default for Media {
    fn default() -> Self {
        Self {
            enabled: true,
            visualizer: true,
            absorb: true,
            linger: 60.0,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Hud {
    pub volume: bool,
    pub brightness: bool,
    pub microphone: bool,
    pub audio_device: bool,
    pub power: bool,
    pub low_battery: bool,
    pub energy_saver: bool,
    pub network: bool,
    pub unlock: bool,
    pub key_lock: bool,
    /// Mode pesawat menyala / mati.
    pub airplane: bool,
    /// Bluetooth / Wi-Fi dinyalakan atau dimatikan.
    pub radios: bool,
    /// Lampu malam menyala / mati.
    pub night_light: bool,
    /// Mode daya berganti (hemat daya / seimbang / performa).
    pub power_mode: bool,
    /// Hotspot seluler tampil sebagai aktivitas selama menyala.
    pub hotspot: bool,
}

impl Default for Hud {
    fn default() -> Self {
        Self {
            volume: true,
            brightness: true,
            microphone: true,
            audio_device: true,
            power: true,
            low_battery: true,
            energy_saver: true,
            network: true,
            unlock: true,
            key_lock: true,
            airplane: true,
            radios: true,
            night_light: true,
            power_mode: true,
            hotspot: true,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Notifications {
    pub enabled: bool,
    /// Banner panggilan masuk (ikut `enabled`).
    pub calls: bool,
    /// `false`: banner hanya menampilkan nama app (aman saat berbagi layar).
    pub show_content: bool,
    /// Detik banner tampil.
    pub duration: f64,
    /// Nama app (seperti tampil di banner) yang tidak dibuat banner.
    pub muted_apps: Vec<String>,
}

impl Default for Notifications {
    fn default() -> Self {
        Self {
            enabled: true,
            calls: true,
            show_content: true,
            duration: 5.0,
            muted_apps: Vec::new(),
        }
    }
}

impl Notifications {
    pub fn is_muted(&self, app: &str) -> bool {
        self.muted_apps
            .iter()
            .any(|m| m.trim().eq_ignore_ascii_case(app.trim()))
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Privacy {
    /// Titik hijau/oranye/merah di dalam pil.
    pub indicator: bool,
    /// Alert singkat saat kamera/mikrofon/perekaman mulai dipakai.
    pub alert: bool,
}

impl Default for Privacy {
    fn default() -> Self {
        Self {
            indicator: true,
            alert: true,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Focus {
    pub alert: bool,
    /// Selama Focus, banner dibisukan kecuali panggilan.
    pub silence_notifications: bool,
}

impl Default for Focus {
    fn default() -> Self {
        Self {
            alert: true,
            silence_notifications: true,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Shelf {
    pub enabled: bool,
}

impl Default for Shelf {
    fn default() -> Self {
        Self { enabled: true }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Timer {
    pub sound: bool,
    /// Pilihan menit di menu klik kanan.
    pub presets: Vec<u32>,
}

impl Default for Timer {
    fn default() -> Self {
        Self {
            sound: true,
            presets: vec![1, 5, 10, 25],
        }
    }
}

/// Kombinasi tombol, mis. `"Ctrl+Alt+Q"`, `"Win+Shift+I"`; kosong = tidak dipakai.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Hotkeys {
    pub hide: String,
    pub quit: String,
    pub stopwatch: String,
    pub timer: String,
    pub expand: String,
    pub debug: String,
}

impl Default for Hotkeys {
    fn default() -> Self {
        Self {
            hide: "Ctrl+Alt+H".into(),
            quit: "Ctrl+Alt+Q".into(),
            stopwatch: "Ctrl+Alt+S".into(),
            timer: "Ctrl+Alt+T".into(),
            expand: "Ctrl+Alt+I".into(),
            debug: "Ctrl+Alt+F".into(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Accessibility {
    /// Animasi dikurangi (ikut "Animation effects" Windows bila `system`).
    pub reduce_motion: Toggle,
    /// Garis tepi & teks lebih kontras (ikut "Contrast themes" Windows bila `system`).
    pub high_contrast: Toggle,
    /// Ikut "Text size" Windows (Aksesibilitas → Ukuran teks).
    pub follow_text_size: bool,
    /// Pengali ukuran teks tambahan (0.85–1.3).
    pub text_scale: f32,
}

impl Default for Accessibility {
    fn default() -> Self {
        Self {
            reduce_motion: Toggle::System,
            high_contrast: Toggle::System,
            follow_text_size: true,
            text_scale: 1.0,
        }
    }
}

/// API eksternal (named pipe) untuk app & skrip lain.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Api {
    pub enabled: bool,
}

impl Default for Api {
    fn default() -> Self {
        Self { enabled: true }
    }
}

/// Batas skala teks efektif: lebih dari ini tata letak pil yang tetap ukurannya mulai terpotong.
pub const TEXT_SCALE_RANGE: (f32, f32) = (0.85, 1.3);

impl Config {
    /// Rapikan nilai di luar batas (file diedit tangan).
    pub fn sanitized(mut self) -> Self {
        let i = &mut self.island;
        i.auto_collapse = finite_or(i.auto_collapse, 1.6).clamp(0.3, 30.0);
        i.monitor = i.monitor.trim().to_string();
        if i.monitor.is_empty() {
            i.monitor = Island::default().monitor;
        }
        self.media.linger = finite_or(self.media.linger, 60.0).clamp(0.0, 3600.0);
        self.notifications.duration = finite_or(self.notifications.duration, 5.0).clamp(1.0, 60.0);
        let a = &mut self.accessibility;
        a.text_scale = if a.text_scale.is_finite() {
            a.text_scale
        } else {
            1.0
        }
        .clamp(TEXT_SCALE_RANGE.0, TEXT_SCALE_RANGE.1);
        let presets = &mut self.timer.presets;
        presets.retain(|m| (1..=24 * 60).contains(m));
        presets.sort_unstable();
        presets.dedup();
        presets.truncate(8);
        if presets.is_empty() {
            *presets = Timer::default().presets;
        }
        self
    }

    /// Baca dari teks TOML.
    pub fn parse(text: &str) -> Result<Self, String> {
        toml_edit::de::from_str::<Config>(text)
            .map(Config::sanitized)
            .map_err(|e| e.to_string().trim().to_string())
    }
}

fn finite_or(v: f64, fallback: f64) -> f64 {
    if v.is_finite() { v } else { fallback }
}

/// Config dari variabel lingkungan `DYNAMIC_ISLAND_CONFIG` (pengujian / beberapa profil).
pub fn custom_path() -> Option<PathBuf> {
    std::env::var_os("DYNAMIC_ISLAND_CONFIG")
        .filter(|p| !p.is_empty())
        .map(PathBuf::from)
}

/// [`custom_path`], atau `%APPDATA%\DynamicIsland\config.toml`.
pub fn default_path() -> Option<PathBuf> {
    if let Some(p) = custom_path() {
        return Some(p);
    }
    let base = std::env::var_os("APPDATA")?;
    Some(PathBuf::from(base).join("DynamicIsland").join("config.toml"))
}

/// Hasil memuat config dari disk.
#[derive(Debug)]
pub struct Loaded {
    pub config: Config,
    /// Pesan kesalahan bila file ada tetapi tidak bisa dibaca (dipakai default).
    pub error: Option<String>,
    /// File baru saja dibuat dari template.
    pub created: bool,
}

/// Muat config; bila file belum ada, tulis template lalu pakai default.
pub fn load_or_create(path: &Path) -> Loaded {
    match std::fs::read_to_string(path) {
        Ok(text) => match Config::parse(&text) {
            Ok(config) => Loaded {
                config,
                error: None,
                created: false,
            },
            Err(e) => Loaded {
                config: Config::default(),
                error: Some(e),
                created: false,
            },
        },
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            let created = write_atomic(path, TEMPLATE).is_ok();
            Loaded {
                config: Config::default(),
                error: None,
                created,
            }
        }
        Err(e) => Loaded {
            config: Config::default(),
            error: Some(e.to_string()),
            created: false,
        },
    }
}

/// Isi file config, atau `None` bila filenya tidak ada. File yang tidak bisa dibaca adalah error,
/// bukan file kosong: file kosong berarti semua pengaturan bawaan.
pub fn read_bytes(path: &Path) -> std::io::Result<Option<Vec<u8>>> {
    match std::fs::read(path) {
        Ok(bytes) => Ok(Some(bytes)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e),
    }
}

/// Seperti [`Config::parse`], untuk isi file mentah (harus UTF-8).
pub fn parse_bytes(bytes: &[u8]) -> Result<Config, String> {
    let text = std::str::from_utf8(bytes).map_err(|_| "file harus disimpan sebagai UTF-8".to_string())?;
    Config::parse(text)
}

/// Simpan `config` ke `path`, mempertahankan komentar & susunan file yang ada. File lama yang tidak
/// valid (mis. salah ketik) disalin dulu ke `config.toml.bak`, karena isinya akan diganti.
pub fn save(path: &Path, config: &Config) -> std::io::Result<()> {
    let existing = match read_bytes(path)? {
        Some(bytes) if parse_bytes(&bytes).is_err() => {
            std::fs::copy(path, path.with_extension("toml.bak"))?;
            String::from_utf8(bytes).unwrap_or_else(|_| TEMPLATE.to_string())
        }
        Some(bytes) => String::from_utf8(bytes).map_err(std::io::Error::other)?,
        None => TEMPLATE.to_string(),
    };
    let text = save_into(&existing, config).map_err(std::io::Error::other)?;
    write_atomic(path, &text)
}

/// Ganti nilai-nilai di dokumen TOML `existing` dengan isi `config`. Komentar, urutan, dan kolom
/// yang tidak dikenal dipertahankan; bila `existing` rusak, mulai dari template.
pub fn save_into(existing: &str, config: &Config) -> Result<String, String> {
    let mut doc: DocumentMut = existing
        .parse()
        .or_else(|_| TEMPLATE.parse())
        .map_err(|e: toml_edit::TomlError| e.to_string())?;
    let new = toml_edit::ser::to_document(config).map_err(|e| e.to_string())?;
    merge(doc.as_table_mut(), new.as_table());
    Ok(doc.to_string())
}

fn merge(dst: &mut Table, src: &dyn TableLike) {
    for (key, value) in src.iter() {
        // Serializer menghasilkan bagian sebagai inline table; jadikan tabel biasa.
        let value = match value {
            Item::Value(Value::InlineTable(t)) => Item::Table(t.clone().into_table()),
            other => other.clone(),
        };
        match (dst.get_mut(key), &value) {
            (Some(Item::Table(d)), Item::Table(s)) => merge(d, s),
            (Some(Item::Value(d)), Item::Value(s)) => {
                // Nilai baru, dekorasi (spasi & komentar sebaris) lama.
                let decor = d.decor().clone();
                *d = s.clone();
                *d.decor_mut() = decor;
            }
            (Some(slot), _) => *slot = value,
            (None, _) => {
                dst.insert(key, value);
            }
        }
    }
}

fn write_atomic(path: &Path, text: &str) -> std::io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let tmp = path.with_extension("toml.tmp");
    std::fs::write(&tmp, text)?;
    std::fs::rename(&tmp, path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn saving_over_a_broken_file_keeps_a_backup() {
        let dir = std::env::temp_dir().join(format!("island-config-bak-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let (path, bak) = (dir.join("config.toml"), dir.join("config.toml.bak"));
        let mut config = Config::default();
        config.notifications.duration = 9.0;

        // File valid: tidak ada cadangan.
        save(&path, &config).unwrap();
        save(&path, &config).unwrap();
        assert!(!bak.exists());

        // Salah ketik, nilai bertipe salah, dan UTF-16: isi lama tetap ada di cadangan.
        let utf16: Vec<u8> = TEMPLATE.encode_utf16().flat_map(u16::to_le_bytes).collect();
        for broken in [
            b"[island\nstyle = 3".to_vec(),
            b"[media]\nlinger = \"lama\"\n".to_vec(),
            utf16,
        ] {
            std::fs::write(&path, &broken).unwrap();
            assert!(parse_bytes(&broken).is_err());
            save(&path, &config).unwrap();
            assert_eq!(std::fs::read(&bak).unwrap(), broken);
            let saved = read_bytes(&path).unwrap().unwrap();
            assert_eq!(parse_bytes(&saved).unwrap(), config);
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn template_is_the_default() {
        assert_eq!(Config::parse(TEMPLATE).unwrap(), Config::default());
    }

    /// Fuzzing: file config yang rusak atau aneh menghasilkan error, bukan panic, dan nilai yang
    /// lolos selalu di dalam batasnya.
    #[test]
    fn damaged_config_never_panics_and_stays_in_range() {
        let mut seed = 0x9E37_79B9_7F4A_7C15u64;
        let mut next = move || {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            seed >> 8
        };
        let junk = [
            "nan",
            "inf",
            "-1",
            "1e308",
            "\"",
            "[",
            "]",
            "=",
            "#",
            "\n",
            "true",
            "99999999999999999999",
            "é",
        ];
        let mut accepted = 0;
        for _ in 0..3000 {
            let mut chars: Vec<char> = TEMPLATE.chars().collect();
            for _ in 0..1 + next() % 3 {
                if chars.is_empty() {
                    break;
                }
                let at = next() as usize % chars.len();
                match next() % 4 {
                    0 => drop(chars.remove(at)),
                    1 => chars.truncate(at.max(1)),
                    2 => drop(chars.splice(at..at, junk[next() as usize % junk.len()].chars())),
                    _ => {
                        // Ganti seluruh nilai di baris itu.
                        let end = (at..chars.len())
                            .find(|&i| chars[i] == '\n')
                            .unwrap_or(chars.len());
                        if let Some(eq) = (0..end).rev().find(|&i| chars[i] == '=') {
                            chars.splice(
                                eq + 1..end.max(eq + 1),
                                junk[next() as usize % junk.len()].chars(),
                            );
                        }
                    }
                }
            }
            let text: String = chars.into_iter().collect();
            let Ok(c) = Config::parse(&text) else { continue };
            accepted += 1;
            assert!((0.3..=30.0).contains(&c.island.auto_collapse), "{text}");
            assert!((0.0..=3600.0).contains(&c.media.linger), "{text}");
            assert!((1.0..=60.0).contains(&c.notifications.duration), "{text}");
            assert!((TEXT_SCALE_RANGE.0..=TEXT_SCALE_RANGE.1).contains(&c.accessibility.text_scale));
            assert!(!c.timer.presets.is_empty() && c.timer.presets.len() <= 8);
            for key in [&c.hotkeys.quit, &c.hotkeys.timer, &c.hotkeys.expand] {
                let _ = HotkeySpec::parse(key);
            }
        }
        assert!(accepted > 300, "mutasinya terlalu kasar: {accepted} diterima");
    }

    #[test]
    fn template_mentions_every_key() {
        let template: DocumentMut = TEMPLATE.parse().unwrap();
        let full = toml_edit::ser::to_document(&Config::default()).unwrap();
        for (section, item) in full.iter() {
            let table = item.as_table_like().expect("bagian");
            for (key, _) in table.iter() {
                assert!(
                    template.get(section).and_then(|s| s.get(key)).is_some(),
                    "template tidak punya [{section}] {key}"
                );
            }
        }
    }

    #[test]
    fn partial_file_and_unknown_keys() {
        let c = Config::parse("[island]\nclick = \"open_app\"\nfoo = 1\n[bar]\nx = 2\n").unwrap();
        assert_eq!(c.island.click, ClickAction::OpenApp);
        assert!(c.island.hide_in_fullscreen);
        assert_eq!(c.hud, Hud::default());
        assert!(Config::parse("[island\n").is_err());
        assert!(Config::parse("[island]\nclick = 5\n").is_err());
    }

    #[test]
    fn sanitize_clamps() {
        let c = Config::parse(
            "[accessibility]\ntext_scale = 9.0\n[island]\nauto_collapse = -1.0\n[timer]\npresets = [0, 5, 5, 3]\n",
        )
        .unwrap();
        assert_eq!(c.accessibility.text_scale, TEXT_SCALE_RANGE.1);
        assert_eq!(c.island.auto_collapse, 0.3);
        assert_eq!(c.timer.presets, vec![3, 5]);
        let c = Config::parse("[island]\nmonitor = \"  \"\n").unwrap();
        assert_eq!(c.island.monitor, "primary", "kosong = monitor utama");
        assert_eq!(c.island.style, IslandStyle::Pill);
        let c = Config::parse("[island]\nstyle = \"notch\"\n").unwrap();
        assert_eq!(c.island.style, IslandStyle::Notch);
    }

    #[test]
    fn save_keeps_comments_and_unknown_keys() {
        let existing = "# catatan saya\n[island]\n# klik\nclick = \"expand\" # sebaris\nlain = true\n";
        let mut c = Config::default();
        c.island.click = ClickAction::OpenApp;
        c.notifications.muted_apps = vec!["Teams".into()];
        let out = save_into(existing, &c).unwrap();
        assert!(out.contains("# catatan saya"));
        assert!(out.contains("# klik"));
        assert!(out.contains("click = \"open_app\" # sebaris"), "{out}");
        assert!(out.contains("lain = true"));
        let back = Config::parse(&out).unwrap();
        assert_eq!(back, c);
        // Dari template: komentar template tetap ada.
        let out = save_into(TEMPLATE, &c).unwrap();
        assert_eq!(Config::parse(&out).unwrap(), c);
        assert!(out.lines().filter(|l| l.trim_start().starts_with('#')).count() > 10);
    }

    #[test]
    fn check_updates_defaults_on_and_round_trips() {
        assert!(Config::default().general.check_updates);
        // File lama tanpa kolom ini: tetap aktif.
        let old = Config::parse("[general]\nlanguage = \"id\"\nautostart = true\n").unwrap();
        assert!(old.general.check_updates);
        let off = Config::parse("[general]\ncheck_updates = false\n").unwrap();
        assert!(!off.general.check_updates);
        assert!(Config::parse("[general]\ncheck_updates = \"ya\"\n").is_err());
        // Disimpan dari Settings: nilai berubah, komentar template tetap.
        let mut c = Config::default();
        c.general.check_updates = false;
        let out = save_into(TEMPLATE, &c).unwrap();
        assert!(out.contains("check_updates = false"), "{out}");
        assert!(out.contains("# Beri tahu bila ada versi baru"));
        assert_eq!(Config::parse(&out).unwrap(), c);
        // File lama tanpa kolom: kolom ditambahkan saat disimpan.
        let out = save_into("[general]\nautostart = true\n", &c).unwrap();
        assert!(!Config::parse(&out).unwrap().general.check_updates, "{out}");
    }

    #[test]
    fn auto_language() {
        assert_eq!(Language::Auto.resolve(0x0421, "US"), Language::Id);
        assert_eq!(Language::Auto.resolve(0x0409, "ID"), Language::Id);
        assert_eq!(Language::Auto.resolve(0x0409, "US"), Language::En);
        assert_eq!(Language::En.resolve(0x0421, "ID"), Language::En);
    }

    #[test]
    fn muted_apps_match_case_insensitive() {
        let n = Notifications {
            muted_apps: vec![" whatsapp ".into()],
            ..Default::default()
        };
        assert!(n.is_muted("WhatsApp"));
        assert!(!n.is_muted("Teams"));
    }

    #[test]
    fn load_creates_file_from_template() {
        let dir = std::env::temp_dir().join(format!("island-config-test-{}", std::process::id()));
        let path = dir.join("config.toml");
        let _ = std::fs::remove_dir_all(&dir);
        let loaded = load_or_create(&path);
        assert!(loaded.created && loaded.error.is_none());
        assert_eq!(std::fs::read_to_string(&path).unwrap(), TEMPLATE);
        let mut c = loaded.config;
        c.general.language = Language::En;
        save(&path, &c).unwrap();
        assert_eq!(load_or_create(&path).config, c);
        std::fs::write(&path, "rusak = [").unwrap();
        let broken = load_or_create(&path);
        assert!(broken.error.is_some());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
