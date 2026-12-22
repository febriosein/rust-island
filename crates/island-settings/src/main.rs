//! Aplikasi Settings Dynamic Island (egui). Mengedit `config.toml`; setiap perubahan langsung
//! disimpan (tanpa tombol Simpan) dan island menerapkannya lewat hot reload.
//! Dijalankan dari tray / menu island, atau dengan menjalankan island.exe saat sudah berjalan.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use eframe::egui::{self, Color32, RichText};
use island_config::{
    ClickAction, Config, HiddenAlerts, HotkeySpec, IslandStyle, Language, TEXT_SCALE_RANGE, Toggle,
};
use island_display::{Choice, Monitor};
use windows::Win32::Foundation::{ERROR_ALREADY_EXISTS, GetLastError};
use windows::Win32::Globalization::{GetUserDefaultGeoName, GetUserDefaultUILanguage};
use windows::Win32::System::Threading::CreateMutexW;
use windows::Win32::UI::WindowsAndMessaging::{FindWindowW, SW_RESTORE, SetForegroundWindow, ShowWindow};
use windows::core::{HSTRING, w};

const TITLE_ID: &str = "Island untuk Windows — Pengaturan";
const TITLE_EN: &str = "Island untuk Windows — Settings";
/// Simpan sebentar setelah perubahan terakhir (slider ditarik tidak menulis file tiap frame).
const SAVE_DELAY: Duration = Duration::from_millis(300);
/// Periksa perubahan file dari luar (diedit tangan / menu island).
const RELOAD_CHECK: Duration = Duration::from_millis(1500);
/// Selang pembaruan daftar monitor selagi halaman Umum terbuka.
const MONITOR_CHECK: Duration = Duration::from_secs(3);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Page {
    General,
    Media,
    Hud,
    Notifications,
    Privacy,
    ShelfTimer,
    Hotkeys,
    Accessibility,
    About,
}

const PAGES: [Page; 9] = [
    Page::General,
    Page::Media,
    Page::Hud,
    Page::Notifications,
    Page::Privacy,
    Page::ShelfTimer,
    Page::Hotkeys,
    Page::Accessibility,
    Page::About,
];

/// Kolom hotkey yang sedang direkam.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum HotkeyField {
    Hide,
    Quit,
    Stopwatch,
    Timer,
    Expand,
    Debug,
}

#[derive(Debug, PartialEq, Eq)]
enum Recorded {
    Cancel,
    Keys(String),
}

/// Kombinasi sah pertama dari tombol yang ditekan pada satu frame. Ctrl/Alt/Shift sendiri juga datang
/// sebagai tombol, kadang di frame yang sama dengan tombol utamanya: dilewati, bukan diambil.
fn recorded(events: &[egui::Event]) -> Option<Recorded> {
    events.iter().find_map(|e| {
        let egui::Event::Key {
            key,
            pressed: true,
            modifiers: m,
            ..
        } = e
        else {
            return None;
        };
        if *key == egui::Key::Escape && !m.any() {
            return Some(Recorded::Cancel);
        }
        let mut text = String::new();
        for (on, name) in [(m.ctrl, "Ctrl+"), (m.alt, "Alt+"), (m.shift, "Shift+")] {
            if on {
                text.push_str(name);
            }
        }
        text.push_str(key.name());
        let spec = HotkeySpec::parse(&text).ok().flatten()?;
        Some(Recorded::Keys(spec.to_string()))
    })
}

struct SettingsApp {
    path: Option<PathBuf>,
    config: Config,
    /// Isi file terakhir yang kita tulis/baca (untuk mendeteksi perubahan dari luar).
    file_text: String,
    dirty_since: Option<Instant>,
    next_reload_check: Instant,
    status: Option<(String, bool)>,
    page: Page,
    new_muted: String,
    new_preset: String,
    recording: Option<HotkeyField>,
    confirm_reset: bool,
    title_en: bool,
    auto_en: bool,
    monitors: Vec<Monitor>,
    next_monitor_check: Instant,
}

/// Bahasa untuk pilihan "otomatis" (bahasa tampilan / region Windows), dihitung sekali.
fn auto_is_english() -> bool {
    let mut geo = [0u16; 16];
    let n = unsafe { GetUserDefaultGeoName(&mut geo) }.max(1) as usize;
    let geo = String::from_utf16_lossy(&geo[..n - 1]);
    Language::Auto.resolve(unsafe { GetUserDefaultUILanguage() }, &geo) == Language::En
}

impl SettingsApp {
    fn new() -> Self {
        let path = island_config::default_path();
        let (config, status) = match &path {
            Some(p) => {
                let loaded = island_config::load_or_create(p);
                let status = loaded.error.map(|e| (format!("config.toml: {e}"), true));
                (loaded.config, status)
            }
            None => (
                Config::default(),
                Some(("%APPDATA% tidak ditemukan".into(), true)),
            ),
        };
        let file_text = path
            .as_ref()
            .and_then(|p| std::fs::read_to_string(p).ok())
            .unwrap_or_default();
        let auto_en = auto_is_english();
        let title_en = match config.general.language {
            Language::Id => false,
            Language::En => true,
            Language::Auto => auto_en,
        };
        Self {
            path,
            config,
            file_text,
            dirty_since: None,
            next_reload_check: Instant::now() + RELOAD_CHECK,
            status,
            page: Page::General,
            new_muted: String::new(),
            new_preset: String::new(),
            recording: None,
            confirm_reset: false,
            title_en,
            auto_en,
            monitors: island_display::list(),
            next_monitor_check: Instant::now() + MONITOR_CHECK,
        }
    }

    fn en(&self) -> bool {
        match self.config.general.language {
            Language::Id => false,
            Language::En => true,
            Language::Auto => self.auto_en,
        }
    }

    /// Teks sesuai bahasa config.
    fn t(&self, id: &'static str, en: &'static str) -> &'static str {
        if self.en() { en } else { id }
    }

    fn page_name(&self, page: Page) -> &'static str {
        match page {
            Page::General => self.t("Umum", "General"),
            Page::Media => self.t("Media", "Media"),
            Page::Hud => self.t("HUD sistem", "System HUD"),
            Page::Notifications => self.t("Notifikasi", "Notifications"),
            Page::Privacy => self.t("Privasi & Fokus", "Privacy & Focus"),
            Page::ShelfTimer => self.t("Shelf & Timer", "Shelf & Timer"),
            Page::Hotkeys => self.t("Hotkey", "Hotkeys"),
            Page::Accessibility => self.t("Aksesibilitas", "Accessibility"),
            Page::About => self.t("Tentang", "About"),
        }
    }

    fn save_now(&mut self) {
        self.dirty_since = None;
        let Some(path) = &self.path else { return };
        match island_config::save(path, &self.config) {
            Ok(()) => {
                self.file_text = std::fs::read_to_string(path).unwrap_or_default();
                self.status = Some((
                    self.t(
                        "Tersimpan — island sudah memakainya",
                        "Saved — the island is using it",
                    )
                    .into(),
                    false,
                ));
            }
            Err(e) => {
                self.status = Some((
                    format!("{}: {e}", self.t("Gagal menyimpan", "Could not save")),
                    true,
                ))
            }
        }
    }

    /// File diubah dari luar (editor / menu island) → muat ulang bila tidak ada perubahan lokal.
    fn check_external_change(&mut self) {
        if Instant::now() < self.next_reload_check || self.dirty_since.is_some() {
            return;
        }
        self.next_reload_check = Instant::now() + RELOAD_CHECK;
        let Some(path) = &self.path else { return };
        let Ok(text) = std::fs::read_to_string(path) else {
            return;
        };
        if text != self.file_text {
            match Config::parse(&text) {
                Ok(c) => {
                    self.config = c;
                    self.status = Some((
                        self.t("Dimuat ulang dari file", "Reloaded from file").into(),
                        false,
                    ));
                }
                Err(e) => self.status = Some((format!("config.toml: {e}"), true)),
            }
            self.file_text = text;
        }
    }

    // ------------------------------------------------------------------ halaman

    /// Pilihan monitor: utama, ikuti app aktif, atau salah satu yang tersambung.
    fn monitor_picker(&mut self, ui: &mut egui::Ui) {
        if Instant::now() >= self.next_monitor_check {
            self.next_monitor_check = Instant::now() + MONITOR_CHECK;
            self.monitors = island_display::list();
        }
        let en = self.en();
        let monitors = &self.monitors;
        let value = &mut self.config.island.monitor;
        let choice = Choice::parse(value);
        let primary = if en { "Main display" } else { "Monitor utama" };
        let active = if en {
            "Follow the active app"
        } else {
            "Ikuti app aktif"
        };
        let connected = match &choice {
            Choice::Id(id) => island_display::find(monitors, id),
            _ => None,
        };
        let selected = match (&choice, connected) {
            (Choice::Primary, _) => primary.to_string(),
            (Choice::Active, _) => active.to_string(),
            (Choice::Id(_), Some(m)) => monitor_label(m, monitors, en),
            (Choice::Id(_), None) => if en {
                "Chosen display (not connected)"
            } else {
                "Monitor pilihan (tidak tersambung)"
            }
            .to_string(),
        };
        let label = ui.label(if en {
            "Show the island on"
        } else {
            "Tampilkan island di"
        });
        egui::ComboBox::from_id_salt("monitor")
            .selected_text(selected)
            .width(280.0)
            .show_ui(ui, |ui| {
                if ui.selectable_label(choice == Choice::Primary, primary).clicked() {
                    *value = island_display::PRIMARY.into();
                }
                if ui.selectable_label(choice == Choice::Active, active).clicked() {
                    *value = island_display::ACTIVE.into();
                }
                ui.separator();
                for m in monitors {
                    let on = connected.is_some_and(|c| c.id == m.id);
                    if ui.selectable_label(on, monitor_label(m, monitors, en)).clicked() {
                        *value = m.id.clone();
                    }
                }
            })
            .response
            .labelled_by(label.id); // nama untuk pembaca layar
        let help = match (&choice, connected) {
            (Choice::Id(_), None) => {
                if en {
                    "The island is on the main display until this one is connected again."
                } else {
                    "Island berada di monitor utama sampai monitor ini tersambung lagi."
                }
            }
            (Choice::Active, _) => {
                if en {
                    "Moves when you switch to an app on another display."
                } else {
                    "Pindah saat Anda beralih ke app di monitor lain."
                }
            }
            _ if monitors.len() < 2 => {
                if en {
                    "Only one display is connected."
                } else {
                    "Hanya satu monitor yang tersambung."
                }
            }
            _ => "",
        };
        if !help.is_empty() {
            ui.label(RichText::new(help).weak().size(12.5));
        }
        ui.add_space(6.0);
    }

    fn page_general(&mut self, ui: &mut egui::Ui) {
        let en = self.en();
        let c = &mut self.config;
        let label = heading(ui, if en { "Language" } else { "Bahasa" });
        let lang_name = |l: Language| match l {
            Language::Auto => {
                if en {
                    "Automatic (Windows language / region)"
                } else {
                    "Otomatis (bahasa / region Windows)"
                }
            }
            Language::Id => "Bahasa Indonesia",
            Language::En => "English",
        };
        egui::ComboBox::from_id_salt("language")
            .selected_text(lang_name(c.general.language))
            .show_ui(ui, |ui| {
                for l in [Language::Auto, Language::Id, Language::En] {
                    ui.selectable_value(&mut c.general.language, l, lang_name(l));
                }
            })
            .response
            .labelled_by(label.id);

        heading(ui, if en { "Startup" } else { "Saat Windows dimulai" });
        check(
            ui,
            &mut c.general.autostart,
            if en {
                "Start with Windows"
            } else {
                "Mulai bersama Windows"
            },
            if en {
                "Runs the island when you sign in."
            } else {
                "Island dijalankan saat Anda masuk ke Windows."
            },
        );

        heading(ui, if en { "Updates" } else { "Pembaruan" });
        if packaged() {
            // Versi Microsoft Store diperbarui oleh Store; island tidak mengecek GitHub.
            ui.label(if en {
                "Updates are installed automatically by the Microsoft Store."
            } else {
                "Pembaruan dipasang otomatis oleh Microsoft Store."
            });
        } else {
            check(
                ui,
                &mut c.general.check_updates,
                if en {
                    "Tell me when a new version is available"
                } else {
                    "Beri tahu bila ada versi baru"
                },
                if en {
                    "Asks GitHub once a day, without personal data. Nothing is downloaded automatically."
                } else {
                    "Ditanyakan ke GitHub sekali sehari, tanpa data pribadi. Tidak ada unduhan otomatis."
                },
            );
        }

        heading(ui, "Island");
        self.monitor_picker(ui);
        let c = &mut self.config;
        ui.label(if en { "Style" } else { "Gaya" });
        ui.radio_value(
            &mut c.island.style,
            IslandStyle::Pill,
            if en {
                "Floating pill (like iPhone)"
            } else {
                "Pil mengambang (seperti iPhone)"
            },
        );
        ui.radio_value(
            &mut c.island.style,
            IslandStyle::Notch,
            if en {
                "Notch, attached to the top edge"
            } else {
                "Notch, menempel ke tepi atas layar"
            },
        );
        ui.add_space(6.0);
        ui.label(if en { "Clicking the pill" } else { "Klik pada pil" });
        ui.radio_value(
            &mut c.island.click,
            ClickAction::Expand,
            if en {
                "Opens / closes the island"
            } else {
                "Membuka / menutup island"
            },
        );
        ui.radio_value(
            &mut c.island.click,
            ClickAction::OpenApp,
            if en {
                "Opens the music app, hold to expand (like iPhone)"
            } else {
                "Membuka app musik, tahan untuk membuka island (seperti iPhone)"
            },
        );
        ui.label(
            RichText::new(if en {
                "Touch and pen always work like iPhone: tap opens the app, hold expands."
            } else {
                "Sentuhan dan pena selalu seperti iPhone: ketuk membuka app, tahan membuka island."
            })
            .weak()
            .size(12.5),
        );
        ui.add_space(6.0);
        check(
            ui,
            &mut c.island.hide_in_fullscreen,
            if en {
                "Hide during full-screen apps"
            } else {
                "Sembunyikan saat app layar penuh"
            },
            if en {
                "Games, F11 videos, presentations."
            } else {
                "Game, video F11, presentasi."
            },
        );
        check(
            ui,
            &mut c.island.scroll_volume,
            if en {
                "Scroll over the island to change volume"
            } else {
                "Scroll di atas island mengubah volume"
            },
            if en {
                "Shift+scroll always skips forward or back in the song."
            } else {
                "Shift+scroll selalu memajukan atau memundurkan lagu."
            },
        );
        check(
            ui,
            &mut c.island.swipe_to_hide,
            if en {
                "Swipe the pill sideways to hide an activity"
            } else {
                "Geser pil ke samping untuk menyembunyikan aktivitas"
            },
            "",
        );
        ui.add_space(6.0);
        let label = ui.label(if en {
            "While the island is hidden, still show"
        } else {
            "Saat island disembunyikan, tetap tampilkan"
        });
        let alerts_name = |a: HiddenAlerts| match (a, en) {
            (HiddenAlerts::Important, true) => "Important only: calls, timer alarms, low battery",
            (HiddenAlerts::Important, false) => "Yang penting: panggilan, alarm timer, baterai lemah",
            (HiddenAlerts::All, true) => "Everything",
            (HiddenAlerts::All, false) => "Semua",
            (HiddenAlerts::None, true) => "Nothing",
            (HiddenAlerts::None, false) => "Tidak ada",
        };
        egui::ComboBox::from_id_salt("alerts_when_hidden")
            .selected_text(alerts_name(c.island.alerts_when_hidden))
            .width(340.0)
            .show_ui(ui, |ui| {
                for a in [HiddenAlerts::Important, HiddenAlerts::All, HiddenAlerts::None] {
                    ui.selectable_value(&mut c.island.alerts_when_hidden, a, alerts_name(a));
                }
            })
            .response
            .labelled_by(label.id);
        ui.label(
            RichText::new(if en {
                "Swipe the pill up to hide the island. To bring it back, rest the cursor on the thin line at the top edge, then swipe down to keep it."
            } else {
                "Geser pil ke atas untuk menyembunyikan island. Untuk memunculkannya, diamkan kursor di garis tipis di tepi atas, lalu geser ke bawah agar menetap."
            })
            .weak()
            .size(12.5),
        );
        ui.add_space(6.0);
        slider(
            ui,
            if en {
                "Close automatically after the cursor leaves"
            } else {
                "Tutup otomatis setelah kursor keluar"
            },
            egui::Slider::new(&mut c.island.auto_collapse, 0.3..=10.0)
                .step_by(0.1)
                .suffix(if en { " s" } else { " dtk" }),
        );

        heading(ui, if en { "Apps & scripts" } else { "App & skrip" });
        check(
            ui,
            &mut c.api.enabled,
            if en {
                "Allow apps & scripts to show activities"
            } else {
                "Izinkan app & skrip menampilkan aktivitas"
            },
            if en {
                "Only programs running as you on this PC (named pipe). See docs/api.md."
            } else {
                "Hanya program milik Anda di PC ini (named pipe). Lihat docs/api.md."
            },
        );
        let user = std::env::var("USERNAME").unwrap_or_default();
        ui.horizontal(|ui| {
            ui.add_space(26.0);
            ui.label(
                RichText::new(format!(r"\\.\pipe\dynamic-island-{user}"))
                    .monospace()
                    .weak(),
            );
        });
    }

    fn page_media(&mut self, ui: &mut egui::Ui) {
        let en = self.en();
        let c = &mut self.config.media;
        heading(ui, if en { "Now Playing" } else { "Sedang diputar" });
        check(
            ui,
            &mut c.enabled,
            if en {
                "Show music & videos"
            } else {
                "Tampilkan musik & video"
            },
            if en {
                "Spotify, YouTube in the browser, and other apps with Windows media controls."
            } else {
                "Spotify, YouTube di browser, dan app lain yang mendukung kontrol media Windows."
            },
        );
        ui.add_enabled_ui(c.enabled, |ui| {
            check(
                ui,
                &mut c.visualizer,
                if en { "Visualizer bars" } else { "Bar visualizer" },
                if en {
                    "Moves with the sound being played (read in memory only, never recorded)."
                } else {
                    "Bergerak mengikuti suara yang diputar (dibaca di memori saja, tidak direkam)."
                },
            );
            check(
                ui,
                &mut c.absorb,
                if en {
                    "Artwork flies into the island"
                } else {
                    "Sampul lagu terbang ke island"
                },
                if en {
                    "When music starts and the app's window is visible."
                } else {
                    "Saat musik mulai dan jendela appnya terlihat."
                },
            );
            ui.add_space(6.0);
            slider(
                ui,
                if en {
                    "Keep paused media visible for"
                } else {
                    "Media yang dijeda tetap tampil selama"
                },
                egui::Slider::new(&mut c.linger, 0.0..=600.0)
                    .step_by(5.0)
                    .suffix(if en { " s" } else { " dtk" }),
            );
        });
    }

    fn page_hud(&mut self, ui: &mut egui::Ui) {
        let en = self.en();
        let h = &mut self.config.hud;
        heading(
            ui,
            if en {
                "Show a short alert when…"
            } else {
                "Tampilkan alert singkat saat…"
            },
        );
        let rows: [(&mut bool, &str, &str); 15] = [
            (
                &mut h.volume,
                "Volume atau mute berubah",
                "Volume or mute changes",
            ),
            (
                &mut h.brightness,
                "Brightness layar berubah",
                "Screen brightness changes",
            ),
            (
                &mut h.microphone,
                "Mikrofon di-mute / dinyalakan",
                "The microphone is muted / unmuted",
            ),
            (
                &mut h.audio_device,
                "Headset / perangkat audio tersambung",
                "A headset / audio device connects",
            ),
            (
                &mut h.power,
                "Charger dicolok / dicabut",
                "The charger is plugged in / out",
            ),
            (
                &mut h.low_battery,
                "Baterai lemah (20%, 10%, 5%)",
                "Battery is low (20%, 10%, 5%)",
            ),
            (
                &mut h.energy_saver,
                "Penghemat energi aktif / mati",
                "Energy saver turns on / off",
            ),
            (
                &mut h.network,
                "Wi-Fi / Ethernet tersambung atau putus",
                "Wi-Fi / Ethernet connects or drops",
            ),
            (
                &mut h.unlock,
                "Windows dibuka dari lock screen",
                "Windows is unlocked",
            ),
            (
                &mut h.key_lock,
                "Caps Lock / Num Lock ditekan",
                "Caps Lock / Num Lock is pressed",
            ),
            (
                &mut h.airplane,
                "Mode pesawat menyala / mati",
                "Airplane mode turns on / off",
            ),
            (
                &mut h.radios,
                "Bluetooth / Wi-Fi dinyalakan atau dimatikan",
                "Bluetooth / Wi-Fi is turned on or off",
            ),
            (
                &mut h.night_light,
                "Lampu malam menyala / mati",
                "Night light turns on / off",
            ),
            (
                &mut h.power_mode,
                "Mode daya berganti (hemat daya / seimbang / performa)",
                "Power mode changes (efficiency / balanced / performance)",
            ),
            (
                &mut h.hotspot,
                "Hotspot seluler tampil selama menyala",
                "Show the mobile hotspot while it is on",
            ),
        ];
        for (value, id, en_text) in rows {
            ui.checkbox(value, if en { en_text } else { id });
        }
    }

    fn page_notifications(&mut self, ui: &mut egui::Ui) {
        let en = self.en();
        let n = &mut self.config.notifications;
        heading(ui, if en { "Banners" } else { "Banner" });
        check(
            ui,
            &mut n.enabled,
            if en {
                "Show Windows notifications in the island"
            } else {
                "Tampilkan notifikasi Windows di island"
            },
            if en {
                "Notifications Windows itself keeps silent (Do Not Disturb, banners off) are not shown."
            } else {
                "Notifikasi yang Windows sendiri bisukan (Jangan Ganggu, banner dimatikan) tidak ditampilkan."
            },
        );
        ui.add_enabled_ui(n.enabled, |ui| {
            check(
                ui,
                &mut n.calls,
                if en {
                    "Incoming call banner"
                } else {
                    "Banner panggilan masuk"
                },
                "Teams, WhatsApp, Discord, Phone Link…",
            );
            check(
                ui,
                &mut n.show_content,
                if en {
                    "Show message content"
                } else {
                    "Tampilkan isi pesan"
                },
                if en {
                    "Turn off to show only the app name (safer when sharing your screen)."
                } else {
                    "Matikan agar hanya nama app yang tampil (lebih aman saat berbagi layar)."
                },
            );
            ui.add_space(6.0);
            slider(
                ui,
                if en {
                    "Banner duration"
                } else {
                    "Lama banner tampil"
                },
                egui::Slider::new(&mut n.duration, 1.0..=30.0)
                    .step_by(0.5)
                    .suffix(if en { " s" } else { " dtk" }),
            );

            let muted = heading(ui, if en { "Muted apps" } else { "App yang dibisukan" });
            let mut remove = None;
            for (i, app) in n.muted_apps.iter().enumerate() {
                ui.horizontal(|ui| {
                    if ui
                        .small_button("✕")
                        .on_hover_text(if en { "Remove" } else { "Hapus" })
                        .clicked()
                    {
                        remove = Some(i);
                    }
                    ui.label(app);
                });
            }
            if let Some(i) = remove {
                n.muted_apps.remove(i);
            }
            ui.horizontal(|ui| {
                let edit = ui
                    .add(
                        egui::TextEdit::singleline(&mut self.new_muted)
                            .hint_text(if en {
                                "App name, e.g. Outlook"
                            } else {
                                "Nama app, mis. Outlook"
                            })
                            .desired_width(220.0),
                    )
                    .labelled_by(muted.id);
                let enter = edit.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                if (ui.button(if en { "Add" } else { "Tambah" }).clicked() || enter)
                    && !self.new_muted.trim().is_empty()
                {
                    let name = self.new_muted.trim().to_string();
                    if !n.is_muted(&name) {
                        n.muted_apps.push(name);
                    }
                    self.new_muted.clear();
                }
            });
        });
    }

    fn page_privacy(&mut self, ui: &mut egui::Ui) {
        let en = self.en();
        let c = &mut self.config;
        heading(
            ui,
            if en {
                "Camera, microphone & screen recording"
            } else {
                "Kamera, mikrofon & perekaman layar"
            },
        );
        check(
            ui,
            &mut c.privacy.indicator,
            if en {
                "Indicator dot in the pill"
            } else {
                "Titik indikator di dalam pil"
            },
            if en {
                "Green = camera, orange = microphone, red = screen recording."
            } else {
                "Hijau = kamera, oranye = mikrofon, merah = layar direkam."
            },
        );
        check(
            ui,
            &mut c.privacy.alert,
            if en {
                "Short alert when one starts"
            } else {
                "Alert singkat saat mulai dipakai"
            },
            "",
        );
        heading(
            ui,
            if en {
                "Windows Focus sessions"
            } else {
                "Sesi Focus Windows"
            },
        );
        check(
            ui,
            &mut c.focus.alert,
            if en {
                "Alert when a focus session starts / ends"
            } else {
                "Alert saat sesi fokus dimulai / selesai"
            },
            "",
        );
        check(
            ui,
            &mut c.focus.silence_notifications,
            if en {
                "Silence banners during focus (calls still show)"
            } else {
                "Bisukan banner selama fokus (panggilan tetap tampil)"
            },
            "",
        );
    }

    fn page_shelf_timer(&mut self, ui: &mut egui::Ui) {
        let en = self.en();
        let c = &mut self.config;
        heading(ui, "Shelf");
        check(
            ui,
            &mut c.shelf.enabled,
            if en {
                "Drop files onto the island to keep them"
            } else {
                "Seret file ke island untuk menyimpannya sementara"
            },
            if en {
                "Drag them out again, open them, or send them to a phone with a QR code."
            } else {
                "Seret keluar lagi, buka, atau kirim ke HP dengan kode QR."
            },
        );
        heading(ui, "Timer");
        check(
            ui,
            &mut c.timer.sound,
            if en {
                "Ring when a timer ends"
            } else {
                "Bunyikan alarm saat timer selesai"
            },
            "",
        );
        ui.add_space(6.0);
        let presets = ui.label(if en {
            "Timer choices in the right-click menu (minutes)"
        } else {
            "Pilihan timer di menu klik kanan (menit)"
        });
        let mut remove = None;
        ui.horizontal_wrapped(|ui| {
            for (i, m) in c.timer.presets.iter().enumerate() {
                if ui
                    .button(format!("{m} ✕"))
                    .on_hover_text(if en { "Remove" } else { "Hapus" })
                    .clicked()
                    && c.timer.presets.len() > 1
                {
                    remove = Some(i);
                }
            }
        });
        if let Some(i) = remove {
            c.timer.presets.remove(i);
        }
        ui.horizontal(|ui| {
            ui.add(
                egui::TextEdit::singleline(&mut self.new_preset)
                    .hint_text("15")
                    .desired_width(60.0),
            )
            .labelled_by(presets.id);
            if ui.button(if en { "Add" } else { "Tambah" }).clicked()
                && let Ok(m) = self.new_preset.trim().parse::<u32>()
                && (1..=24 * 60).contains(&m)
            {
                c.timer.presets.push(m);
                c.timer.presets.sort_unstable();
                c.timer.presets.dedup();
                c.timer.presets.truncate(8);
                self.new_preset.clear();
            }
        });
        ui.label(
            RichText::new(if en {
                "Tip: scroll over a running timer to add or remove a minute."
            } else {
                "Tips: scroll di atas timer untuk menambah / mengurangi satu menit."
            })
            .weak(),
        );
    }

    fn page_hotkeys(&mut self, ui: &mut egui::Ui) {
        let en = self.en();
        heading(
            ui,
            if en {
                "Keyboard shortcuts"
            } else {
                "Pintasan keyboard"
            },
        );
        ui.label(
            RichText::new(if en {
                "Type a combination (e.g. Ctrl+Alt+S, Win+Shift+I, F9) or press Record. Leave empty to turn off."
            } else {
                "Ketik kombinasi (mis. Ctrl+Alt+S, Win+Shift+I, F9) atau tekan Rekam. Kosongkan untuk mematikan."
            })
            .weak(),
        );
        ui.add_space(6.0);
        // Rekam: kombinasi berikutnya yang ditekan.
        if let Some(field) = self.recording {
            match ui.input(|i| recorded(&i.events)) {
                Some(Recorded::Cancel) => self.recording = None,
                Some(Recorded::Keys(keys)) => {
                    *self.hotkey_mut(field) = keys;
                    self.recording = None;
                }
                None => {}
            }
        }
        egui::Grid::new("hotkeys")
            .num_columns(3)
            .spacing([12.0, 10.0])
            .show(ui, |ui| {
                for (field, id, en_text) in [
                    (
                        HotkeyField::Hide,
                        "Sembunyikan / tampilkan island",
                        "Hide / show the island",
                    ),
                    (
                        HotkeyField::Stopwatch,
                        "Stopwatch mulai / berhenti",
                        "Start / stop stopwatch",
                    ),
                    (HotkeyField::Timer, "Timer mulai / jeda", "Start / pause timer"),
                    (
                        HotkeyField::Expand,
                        "Buka / tutup island",
                        "Open / close the island",
                    ),
                    (HotkeyField::Quit, "Keluar", "Quit"),
                    (
                        HotkeyField::Debug,
                        "Overlay FPS (developer)",
                        "FPS overlay (developer)",
                    ),
                ] {
                    let name = ui.label(if en { en_text } else { id });
                    let recording = self.recording == Some(field);
                    let value = self.hotkey_mut(field);
                    ui.add_sized([180.0, 26.0], egui::TextEdit::singleline(value))
                        .labelled_by(name.id);
                    let label = if recording {
                        if en {
                            "Press keys… (Esc)"
                        } else {
                            "Tekan tombol… (Esc)"
                        }
                    } else if en {
                        "Record"
                    } else {
                        "Rekam"
                    };
                    if ui.selectable_label(recording, label).clicked() {
                        self.recording = if recording { None } else { Some(field) };
                    }
                    ui.end_row();
                    let value = self.hotkey_mut(field).clone();
                    if let Err(e) = HotkeySpec::parse(&value) {
                        ui.label("");
                        ui.colored_label(Color32::from_rgb(230, 120, 40), e.to_string());
                        ui.end_row();
                    }
                }
            });
        if self.recording.is_some() {
            ui.ctx().request_repaint();
        }
        ui.add_space(8.0);
        if ui
            .button(if en {
                "Restore default shortcuts"
            } else {
                "Kembalikan pintasan bawaan"
            })
            .clicked()
        {
            self.config.hotkeys = Default::default();
        }
    }

    fn hotkey_mut(&mut self, field: HotkeyField) -> &mut String {
        let h = &mut self.config.hotkeys;
        match field {
            HotkeyField::Hide => &mut h.hide,
            HotkeyField::Quit => &mut h.quit,
            HotkeyField::Stopwatch => &mut h.stopwatch,
            HotkeyField::Timer => &mut h.timer,
            HotkeyField::Expand => &mut h.expand,
            HotkeyField::Debug => &mut h.debug,
        }
    }

    fn page_accessibility(&mut self, ui: &mut egui::Ui) {
        let en = self.en();
        let a = &mut self.config.accessibility;
        let toggle = |ui: &mut egui::Ui, value: &mut Toggle, id_salt: &str| {
            ui.horizontal(|ui| {
                ui.selectable_value(
                    value,
                    Toggle::System,
                    if en { "Follow Windows" } else { "Ikuti Windows" },
                );
                ui.selectable_value(value, Toggle::On, if en { "On" } else { "Aktif" });
                ui.selectable_value(value, Toggle::Off, if en { "Off" } else { "Mati" });
            })
            .response
            .on_hover_text(id_salt.to_string());
        };
        heading(ui, if en { "Reduce motion" } else { "Kurangi gerakan" });
        ui.label(
            RichText::new(if en {
                "Shorter, bounce-free animations. Windows: Settings → Accessibility → Visual effects."
            } else {
                "Animasi lebih singkat tanpa pantulan. Windows: Pengaturan → Aksesibilitas → Efek visual."
            })
            .weak(),
        );
        toggle(ui, &mut a.reduce_motion, "reduce_motion");
        heading(ui, if en { "High contrast" } else { "Kontras tinggi" });
        ui.label(
            RichText::new(if en {
                "White outline around the island and brighter secondary text."
            } else {
                "Garis tepi putih di sekeliling island dan teks sekunder lebih terang."
            })
            .weak(),
        );
        toggle(ui, &mut a.high_contrast, "high_contrast");
        heading(ui, if en { "Text size" } else { "Ukuran teks" });
        check(
            ui,
            &mut a.follow_text_size,
            if en {
                "Follow Windows text size"
            } else {
                "Ikuti ukuran teks Windows"
            },
            if en {
                "Settings → Accessibility → Text size."
            } else {
                "Pengaturan → Aksesibilitas → Ukuran teks."
            },
        );
        slider(
            ui,
            if en { "Extra scale" } else { "Skala tambahan" },
            egui::Slider::new(&mut a.text_scale, TEXT_SCALE_RANGE.0..=TEXT_SCALE_RANGE.1)
                .step_by(0.05)
                .suffix("×"),
        );
    }

    fn page_about(&mut self, ui: &mut egui::Ui) {
        let en = self.en();
        heading(ui, "Island untuk Windows");
        ui.label(format!(
            "{} {}",
            if en { "Version" } else { "Versi" },
            env!("CARGO_PKG_VERSION")
        ));
        ui.label(
            RichText::new(if en {
                "A living pill at the top of your Windows screen for music, timers and system status, written in Rust."
            } else {
                "Pil hidup di atas layar Windows untuk musik, timer, dan status sistem, ditulis dengan Rust."
            })
            .weak(),
        );
        heading(ui, if en { "Config file" } else { "File config" });
        if let Some(path) = self.path.clone() {
            ui.label(RichText::new(path.display().to_string()).monospace());
            ui.horizontal(|ui| {
                if ui.button(if en { "Open file" } else { "Buka file" }).clicked() {
                    open(&path, false);
                }
                if ui
                    .button(if en { "Open folder" } else { "Buka folder" })
                    .clicked()
                    && let Some(dir) = path.parent()
                {
                    open(dir, true);
                }
            });
        }
        ui.add_space(12.0);
        if self.confirm_reset {
            ui.colored_label(
                Color32::from_rgb(230, 120, 40),
                if en {
                    "Reset every setting to its default?"
                } else {
                    "Kembalikan semua pengaturan ke bawaan?"
                },
            );
            ui.horizontal(|ui| {
                if ui
                    .button(if en { "Yes, reset" } else { "Ya, kembalikan" })
                    .clicked()
                {
                    self.config = Config::default();
                    self.confirm_reset = false;
                }
                if ui.button(if en { "Cancel" } else { "Batal" }).clicked() {
                    self.confirm_reset = false;
                }
            });
        } else if ui
            .button(if en {
                "Reset to defaults…"
            } else {
                "Kembalikan ke bawaan…"
            })
            .clicked()
        {
            self.confirm_reset = true;
        }
    }
}

impl eframe::App for SettingsApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        self.check_external_change();
        let before = self.config.clone();

        egui::Panel::left("nav")
            .resizable(false)
            .exact_size(190.0)
            .show(ui, |ui| {
                ui.add_space(14.0);
                ui.label(RichText::new("Island untuk Windows").strong().size(17.0));
                ui.add_space(10.0);
                for page in PAGES {
                    let selected = self.page == page;
                    let text = RichText::new(self.page_name(page)).size(14.5);
                    if ui
                        .add_sized([170.0, 30.0], egui::Button::selectable(selected, text))
                        .clicked()
                    {
                        self.page = page;
                        self.recording = None;
                    }
                }
            });

        egui::Panel::bottom("status").show(ui, |ui| {
            ui.add_space(4.0);
            match &self.status {
                Some((text, true)) => {
                    ui.colored_label(Color32::from_rgb(230, 120, 40), text);
                }
                Some((text, false)) => {
                    ui.label(RichText::new(format!("✓ {text}")).weak());
                }
                None => {
                    ui.label(
                        RichText::new(self.t("Perubahan langsung berlaku.", "Changes apply right away."))
                            .weak(),
                    );
                }
            }
            ui.add_space(2.0);
        });

        egui::CentralPanel::default_margins().show(ui, |ui| {
            egui::ScrollArea::vertical()
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    ui.set_max_width(560.0);
                    ui.label(RichText::new(self.page_name(self.page)).size(22.0).strong());
                    match self.page {
                        Page::General => self.page_general(ui),
                        Page::Media => self.page_media(ui),
                        Page::Hud => self.page_hud(ui),
                        Page::Notifications => self.page_notifications(ui),
                        Page::Privacy => self.page_privacy(ui),
                        Page::ShelfTimer => self.page_shelf_timer(ui),
                        Page::Hotkeys => self.page_hotkeys(ui),
                        Page::Accessibility => self.page_accessibility(ui),
                        Page::About => self.page_about(ui),
                    }
                    ui.add_space(16.0);
                });
        });

        if self.config != before {
            self.dirty_since = Some(Instant::now());
            let en = self.en();
            if en != self.title_en {
                self.title_en = en;
                ui.ctx().send_viewport_cmd(egui::ViewportCommand::Title(
                    (if en { TITLE_EN } else { TITLE_ID }).into(),
                ));
            }
        }
        match self.dirty_since {
            Some(t) if t.elapsed() >= SAVE_DELAY => self.save_now(),
            Some(t) => ui
                .ctx()
                .request_repaint_after(SAVE_DELAY.saturating_sub(t.elapsed())),
            None => ui.ctx().request_repaint_after(RELOAD_CHECK),
        }
    }

    fn on_exit(&mut self) {
        if self.dirty_since.is_some() {
            self.save_now();
        }
    }
}

/// Nama monitor untuk pemilih, mis. "1. LG ULTRAGEAR (2560 × 1440)". Nomor = urutan dari kiri.
fn monitor_label(m: &Monitor, all: &[Monitor], en: bool) -> String {
    let name = match (m.internal, m.name.as_str()) {
        (true, _) if en => "Built-in display",
        (true, _) => "Layar bawaan",
        (false, "") => &m.device,
        (false, name) => name,
    };
    let number = all.iter().position(|x| x.id == m.id).map_or(0, |i| i + 1);
    format!("{number}. {name} ({} × {})", m.width, m.height)
}

fn heading(ui: &mut egui::Ui, text: &str) -> egui::Response {
    ui.add_space(14.0);
    let label = ui.label(RichText::new(text).size(15.5).strong());
    ui.add_space(2.0);
    label
}

/// Slider dengan teks di depannya, yang juga menjadi namanya bagi pembaca layar.
fn slider(ui: &mut egui::Ui, text: &str, slider: egui::Slider<'_>) {
    let label = ui.label(text);
    ui.add(slider).labelled_by(label.id);
}

/// Kotak centang + penjelasan kecil di bawahnya.
fn check(ui: &mut egui::Ui, value: &mut bool, label: &str, help: &str) {
    ui.checkbox(value, label);
    if !help.is_empty() {
        ui.horizontal(|ui| {
            ui.add_space(26.0);
            ui.label(RichText::new(help).weak().size(12.5));
        });
    }
    ui.add_space(2.0);
}

fn open(path: &std::path::Path, folder: bool) {
    use windows::Win32::UI::Shell::ShellExecuteW;
    use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
    let target = HSTRING::from(path.as_os_str());
    unsafe {
        let r = ShellExecuteW(None, w!("open"), &target, None, None, SW_SHOWNORMAL);
        if !folder && r.0 as isize <= 32 {
            ShellExecuteW(None, w!("open"), w!("notepad.exe"), &target, None, SW_SHOWNORMAL);
        }
    }
}

/// Font Windows 11 (Segoe UI Variable) agar terasa seperti aplikasi bawaan.
fn setup_fonts(ctx: &egui::Context) {
    let mut fonts = egui::FontDefinitions::default();
    let windows_fonts = std::env::var_os("WINDIR")
        .map_or_else(|| PathBuf::from(r"C:\Windows"), PathBuf::from)
        .join("Fonts");
    for (name, file) in [("segoe-variable", "SegUIVar.ttf"), ("segoe", "segoeui.ttf")] {
        if let Ok(bytes) = std::fs::read(windows_fonts.join(file)) {
            fonts
                .font_data
                .insert(name.into(), Arc::new(egui::FontData::from_owned(bytes)));
            if let Some(list) = fonts.families.get_mut(&egui::FontFamily::Proportional) {
                list.insert(0, name.into());
            }
            break;
        }
    }
    ctx.set_fonts(fonts);
    ctx.global_style_mut(|s| {
        s.spacing.item_spacing = egui::vec2(8.0, 7.0);
        s.spacing.button_padding = egui::vec2(10.0, 5.0);
        for (style, size) in [
            (egui::TextStyle::Body, 14.0),
            (egui::TextStyle::Button, 14.0),
            (egui::TextStyle::Small, 12.0),
        ] {
            if let Some(font) = s.text_styles.get_mut(&style) {
                font.size = size;
            }
        }
    });
}

/// Ikon jendela: ubin gelap membulat berisi pil putih + titik hijau.
fn window_icon() -> egui::IconData {
    const N: u32 = 64;
    let s = N as f32;
    let mut rgba = Vec::with_capacity((N * N * 4) as usize);
    for y in 0..N {
        for x in 0..N {
            let (px, py) = (x as f32 + 0.5, y as f32 + 0.5);
            // Ubin persegi membulat.
            let (qx, qy) = (
                ((px - s / 2.0).abs() - s * 0.5 + s * 0.22).max(0.0),
                ((py - s / 2.0).abs() - s * 0.5 + s * 0.22).max(0.0),
            );
            let tile = (0.5 - ((qx * qx + qy * qy).sqrt() - s * 0.22)).clamp(0.0, 1.0);
            // Pil + titik.
            let qx = ((px - s * 0.44).abs() - s * 0.2).max(0.0);
            let pill = (0.5 - ((qx * qx + (py - s * 0.5).powi(2)).sqrt() - s * 0.11)).clamp(0.0, 1.0);
            let dot = (0.5 - (((px - s * 0.8).powi(2) + (py - s * 0.5).powi(2)).sqrt() - s * 0.055))
                .clamp(0.0, 1.0);
            let base = [31.0, 35.0, 46.0];
            let mut c = base;
            for i in 0..3 {
                c[i] = c[i] * (1.0 - pill) + 255.0 * pill;
                c[i] = c[i] * (1.0 - dot) + [52.0, 199.0, 89.0][i] * dot;
            }
            rgba.extend([c[0] as u8, c[1] as u8, c[2] as u8, (tile * 255.0) as u8]);
        }
    }
    egui::IconData {
        rgba,
        width: N,
        height: N,
    }
}

/// Settings sudah terbuka → bawa jendelanya ke depan. `true` jika ditemukan.
fn focus_existing() -> bool {
    for title in [TITLE_ID, TITLE_EN] {
        if let Ok(hwnd) = unsafe { FindWindowW(None, &HSTRING::from(title)) }
            && !hwnd.is_invalid()
        {
            unsafe {
                let _ = ShowWindow(hwnd, SW_RESTORE);
                let _ = SetForegroundWindow(hwnd);
            }
            return true;
        }
    }
    false
}

fn main() -> eframe::Result {
    let _single = unsafe { CreateMutexW(None, true, w!("Local\\DynamicIsland.Settings")) };
    if unsafe { GetLastError() } == ERROR_ALREADY_EXISTS {
        // Dibuka dua kali beruntun (mis. klik ganda ikon tray): jendela pertama bisa belum tampil.
        for _ in 0..50 {
            if focus_existing() {
                return Ok(());
            }
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
    }
    let mut app = SettingsApp::new();
    // `--page <nama>`: buka halaman tertentu (mis. dari menu island).
    let args: Vec<String> = std::env::args().collect();
    if let Some(name) = args
        .iter()
        .position(|a| a == "--page")
        .and_then(|i| args.get(i + 1))
    {
        let wanted = name.to_lowercase();
        if let Some(page) = PAGES
            .into_iter()
            .find(|p| format!("{p:?}").to_lowercase() == wanted)
        {
            app.page = page;
        }
    }
    let title = if app.title_en { TITLE_EN } else { TITLE_ID };
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title(title)
            .with_inner_size([800.0, 580.0])
            .with_min_inner_size([640.0, 420.0])
            .with_icon(window_icon()),
        ..Default::default()
    };
    eframe::run_native(
        "island-settings",
        options,
        Box::new(move |cc| {
            setup_fonts(&cc.egui_ctx);
            Ok(Box::new(app))
        }),
    )
}

/// Berjalan sebagai paket MSIX (Microsoft Store / sideload)?
fn packaged() -> bool {
    use windows::Win32::Foundation::ERROR_INSUFFICIENT_BUFFER;
    use windows::Win32::Storage::Packaging::Appx::GetCurrentPackageFamilyName;
    let mut len = 0u32;
    unsafe { GetCurrentPackageFamilyName(&mut len, None) == ERROR_INSUFFICIENT_BUFFER }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn press(key: egui::Key, modifiers: egui::Modifiers) -> egui::Event {
        egui::Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers,
        }
    }

    #[test]
    fn recorder_takes_the_first_valid_combination() {
        let ctrl = egui::Modifiers::CTRL;
        let both = ctrl | egui::Modifiers::SHIFT;
        // Ditekan cepat: semuanya tiba di satu frame.
        let quick = [
            press(egui::Key::ControlLeft, ctrl),
            press(egui::Key::ShiftLeft, both),
            press(egui::Key::F7, both),
        ];
        assert_eq!(recorded(&quick), Some(Recorded::Keys("Ctrl+Shift+F7".into())));
        // Baru Ctrl+Shift, atau huruf tanpa Ctrl/Alt/Shift: tetap menunggu.
        assert_eq!(recorded(&quick[..2]), None);
        assert_eq!(recorded(&[press(egui::Key::A, egui::Modifiers::NONE)]), None);
        let esc = press(egui::Key::Escape, egui::Modifiers::NONE);
        assert_eq!(recorded(&[esc]), Some(Recorded::Cancel));
    }
}
