//! Otak island: aktivitas (media, stopwatch), input, timer, dan presentasi.
//! Tidak menyentuh Win32/GPU; main loop menerjemahkan `Effect` menjadi aksi nyata.

mod send;
mod tuck;

use island_anim::Spring;
use std::collections::{HashMap, VecDeque};
use std::path::PathBuf;

use island_config::{ClickAction, Config, HotkeySpec, IslandStyle};
use island_core::i18n;
use island_core::scheduler::Visibility;
use island_core::shape::{CANVAS_W, EDGE_W, LINE_H};
use island_core::view::{self, ExternalView, ShelfFileView, StopwatchView, TimerView, UNLOCK_STAGE};
use island_core::{
    Action, ActivityEntry, ActivityKind, Alert, AlertKind, Artwork, Color, Countdown, HotspotView, Key,
    MediaSnapshot, Motion, Placed, PlaybackStatus, PowerMode, Presentation, Priority, PrivacyKind, RadioKind,
    Rect, Scene, ShapeAnim, ShapeGeometry, ShapeTarget, Stopwatch, Transition, ViewModel, scheduler,
};
use island_ipc::{ApiError, ErrorCode, Event as IpcEvent, MAX_ACTIVITIES};
use island_providers::media::MediaCommand;
use island_providers::notifications::NotificationEvent;
use island_providers::privacy::PrivacyState;
use island_providers::quick::{EffectiveMode, QuickEvent};
use island_providers::system::SystemEvent;

use crate::window::{Button, HitShape, Hotkey, MenuItem, PowerStatus, TouchPhase};

#[cfg(test)]
pub use send::test_link;

/// Volume per notch roda mouse (sama dengan langkah tombol volume Windows).
const VOLUME_STEP: f32 = 0.02;

/// Berapa lama media yang di-pause tetap tampil.
/// Jeda sebelum media yang sesinya hilang disembunyikan (hindari kedip saat ganti video).
const MEDIA_GONE_GRACE: f64 = 1.5;
const LONG_PRESS: f64 = 0.45;
const APPEAR_DELAY: f64 = 0.06;
/// Setelah mode pesawat / radio berubah, perubahan radio & jaringan berikutnya (akibatnya)
/// tidak menampilkan alert lagi selama ini.
const RADIO_QUIET: f64 = 3.0;

/// Status pengaturan cepat terakhir yang diketahui.
struct QuickState {
    airplane: Option<bool>,
    bluetooth: Option<bool>,
    wifi: Option<bool>,
    night: Option<bool>,
    power_mode: Option<EffectiveMode>,
    /// Jam saat mode pesawat / radio terakhir berubah.
    radio_at: f64,
}

impl Default for QuickState {
    fn default() -> Self {
        Self {
            airplane: None,
            bluetooth: None,
            wifi: None,
            night: None,
            power_mode: None,
            radio_at: f64::NEG_INFINITY,
        }
    }
}

/// Mode daya yang ditampilkan (penghemat energi & mode game tidak).
fn power_mode(m: EffectiveMode) -> Option<PowerMode> {
    match m {
        EffectiveMode::Efficiency => Some(PowerMode::Efficiency),
        EffectiveMode::Balanced => Some(PowerMode::Balanced),
        EffectiveMode::Performance => Some(PowerMode::Performance),
        EffectiveMode::Saver | EffectiveMode::Other => None,
    }
}

/// Ganti isi: island mengecil ke ukuran diam selama ini dulu, lalu melebar ke isi baru
/// (iPhone: ±0,27 dtk). Sedikit lebih singkat: pil mulai melebar sebelum benar-benar berhenti,
/// sehingga belokannya mengalir.
const SWAP_HOLD: f64 = 0.2;
/// Animasi "menyerap" (ADR 0020), dihitung sejak sampul tiba di island: pil membengkak selama
/// `ABSORB_SWELL`, lalu mulai melebar ke compact pada `ABSORB_OPEN`.
const ABSORB_SWELL: f64 = 0.13;
const ABSORB_OPEN: f64 = 0.17;
/// Jeda isi baru. iPhone menunggu bentuk ±80% (±0,25 dtk); di sini isi menempel ke tepi bentuk
/// (lihat `scene::Area`), jadi bisa mulai memudar masuk lebih awal tanpa terlihat "melompat".
const CONTENT_LAG: f64 = 0.14;

pub const MENU_OPEN: u32 = 1;
pub const MENU_TOGGLE: u32 = 2;
pub const MENU_STOPWATCH: u32 = 3;
pub const MENU_QUIT: u32 = 9;
pub const MENU_TIMER_TOGGLE: u32 = 14;
pub const MENU_TIMER_CANCEL: u32 = 15;
pub const MENU_HIDE: u32 = 16;
pub const MENU_UNHIDE: u32 = 17;
pub const MENU_NOTIFICATIONS: u32 = 18;
pub const MENU_SHELF_CLEAR: u32 = 19;
/// Pilihan timer di menu: (id menu, menit).
pub const MENU_SETTINGS: u32 = 20;
pub const MENU_TUCK: u32 = 21;
pub const MENU_OPEN_CONFIG: u32 = 22;
pub const MENU_AUTOSTART: u32 = 23;
pub const MENU_RESTART: u32 = 24;
pub const MENU_SEND_STOP: u32 = 25;
/// Pilihan timer dari config: id MENU_TIMER_PRESET + indeks.
pub const MENU_TIMER_PRESET: u32 = 100;
/// Timer berdering: ulangi suara tiap 2,5 dtk, berhenti sendiri setelah 60 dtk.
const RING_REPEAT: f64 = 2.5;
const RING_TIMEOUT: f64 = 60.0;
/// Aktivitas yang disembunyikan dengan swipe muncul lagi setelah 10 menit (stopwatch/timer)
/// atau saat berubah (media: ganti lagu / putar/jeda).
const HIDE_FOR: f64 = 600.0;
/// Jarak seret (DIP) sebelum dianggap swipe, dan jarak minimal untuk menyembunyikan.
const DRAG_START: f32 = 6.0;
const SWIPE_HIDE: f32 = 40.0;
/// Jari lebih goyang daripada mouse: jarak sebelum ketukan dianggap geseran.
const TOUCH_SLOP: f32 = 10.0;
/// Geser ke atas sejauh ini menutup island / banner.
const TOUCH_CLOSE: f32 = 18.0;
/// Setelah jari diangkat tidak ada "kursor keluar": island terbuka menunggu minimal selama ini.
const TOUCH_COLLAPSE: f64 = 5.0;
/// Banner notifikasi yang menunggu giliran (lebih dari ini dibuang yang tertua).
const NOTIFICATION_QUEUE: usize = 4;
/// Selama kursor di atas banner, banner tidak hilang.
const BANNER_HOLD: f64 = 1.5;
/// Shelf menutup sendiri setelah file dilepas.
const SHELF_PEEK: f64 = 2.5;
pub const SHELF_MAX: usize = 24;
/// Roda mouse di atas timer: menit per notch.
const TIMER_WHEEL_STEP: f64 = 60.0;
/// Shift+scroll: detik per notch; perintah ke pemutar dikirim setelah roda diam sejenak.
const SEEK_STEP: f64 = 5.0;
const SEEK_SETTLE: f64 = 0.15;
/// Setelah seek dikirim, posisi lama dari pemutar yang masih di perjalanan diabaikan selama ini.
const SEEK_GUARD: f64 = 0.6;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sound {
    TimerDone,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Hidden {
    /// Sampai identitas (lagu + status) berubah.
    UntilChange(u64),
    Until(f64),
}

#[derive(Clone, Debug, PartialEq)]
pub enum Effect {
    Media(MediaCommand),
    /// Ubah volume sistem relatif.
    Volume(f32),
    OpenSource(String),
    OpenFile(PathBuf),
    /// Buka URI Windows (halaman Pengaturan).
    OpenUri(&'static str),
    /// Buka alamat yang dibentuk saat berjalan (halaman release GitHub) di browser bawaan.
    OpenUrl(String),
    /// Seret file shelf keluar island (drag-and-drop OLE).
    DragOut(Vec<PathBuf>),
    /// Panel bagikan Windows (Nearby Share, email, dll.).
    Share(Vec<PathBuf>),
    /// Layani file ini untuk diunduh HP lewat QR; kabarnya kembali ke `App::on_send` dengan `id`.
    Send {
        id: u64,
        paths: Vec<PathBuf>,
        /// Ada perangkat di hotspot laptop ini: kemungkinan besar HP-nya.
        hotspot: bool,
    },
    OpenSettings,
    OpenConfig,
    /// Config diubah dari menu → simpan ke config.toml.
    SaveConfig(Box<Config>),
    ContextMenu {
        touch: bool,
    },
    Sound(Sound),
    /// Tutup lalu jalankan island lagi (menu tray).
    Restart,
    Quit,
}

/// Arah seretan, dikunci dari gerakan pertama yang jelas.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Drag {
    /// Ke samping: sembunyikan aktivitas utama.
    Side,
    /// Ke atas atau bawah (lihat `app/tuck.rs`).
    Lift,
}

struct Press {
    key: Option<Key>,
    action: Option<Action>,
    at: f64,
    long_fired: bool,
    in_bubble: bool,
    start_x: f32,
    start_y: f32,
    drag: Option<Drag>,
    /// Dari jari/pena, bukan mouse.
    touch: bool,
    /// Jari sudah bergeser melewati `TOUCH_SLOP`: bukan ketukan lagi.
    moved: bool,
}

pub struct App {
    pub motion: Motion,
    pub debug: bool,
    pub log_changes: bool,
    shape: ShapeAnim,
    scene: Scene,
    presentation: Presentation,
    morph: Spring,
    /// Jeda munculnya isi untuk sinkronisasi scene berikutnya (None = tidak ada isi baru).
    appear_delay: Option<f64>,
    /// Isi lama keluar semua (ganti aktivitas).
    replace_content: bool,
    /// Ganti isi lewat ukuran diam: (waktu melebar, target akhir).
    swap: Option<(f64, ShapeTarget)>,
    /// Spring untuk melebar setelah `swap`.
    swap_spring: Spring,
    /// Sampul lagu sedang terbang ke island dan tiba pada waktu ini.
    absorb: Option<f64>,
    /// Identitas tampilan (presentasi + jenis alert), untuk mendeteksi ganti isi.
    identity: u64,
    dirty: bool,
    media: Option<MediaSnapshot>,
    /// Media terakhir selama `[media] enabled = false`: tidak ditampilkan, hanya diingat agar
    /// langsung muncul bila dinyalakan lagi.
    media_off: Option<MediaSnapshot>,
    media_since: f64,
    media_idle_since: Option<f64>,
    media_gone_since: Option<f64>,
    /// Shift+scroll yang belum dikirim ke pemutar: (posisi tujuan, waktu kirim).
    seek: Option<(f64, f64)>,
    seek_guard: f64,
    stopwatch: Option<(Stopwatch, f64)>,
    stopwatch_second: i64,
    timer: Option<(Countdown, f64)>,
    ringing_since: Option<f64>,
    last_ring: f64,
    timer_quarter: i64,
    hidden: Vec<(ActivityKind, Hidden)>,
    expanded: Option<ActivityKind>,
    fullscreen: bool,
    hovering: bool,
    hovered: Option<Key>,
    press: Option<Press>,
    scrub: Option<f32>,
    collapse_at: Option<f64>,
    hit_transition: Option<Rect>,
    alert: Option<Alert>,
    unlock_open: bool,
    power: Option<PowerStatus>,
    brightness: Option<u32>,
    pub config: Config,
    /// Status fullscreen dari sistem (island disembunyikan hanya jika config mengizinkan).
    fullscreen_raw: bool,
    /// Disembunyikan pengguna (lihat `app/tuck.rs`).
    tuck: tuck::Tuck,
    /// Mengintip sampai waktu ini; `None` selama kursor di atasnya.
    peek_until: Option<f64>,
    /// Berapa kali petunjuk cara memunculkan island sudah tampil.
    tuck_hints: u32,
    notification_queue: VecDeque<(AlertKind, f64)>,
    notification_icons: HashMap<u64, Artwork>,
    privacy: PrivacyState,
    indicator: bool,
    focus: Option<bool>,
    shelf: Vec<ShelfFile>,
    shelf_since: f64,
    drop_hover: bool,
    /// Pengiriman ke HP yang tampil (lihat `app/send.rs`).
    send: Option<send::Send>,
    send_id: u64,
    /// Gambar QR; disimpan sampai kartunya selesai memudar.
    send_code: Option<Artwork>,
    send_stop: bool,
    privacy_ready: bool,
    last_timer: f64,
    externals: Vec<External>,
    /// Hotspot seluler yang menyala: (jumlah perangkat, sejak).
    hotspot: Option<(u32, f64)>,
    /// Status pengaturan cepat terakhir (acuan agar hanya perubahan yang memicu alert).
    quick: QuickState,
    next_handle: u16,
    ipc_events: Vec<IpcEvent>,
    alert_images: Vec<Artwork>,
    state_changed: bool,
    /// Pemberitahuan versi baru yang menunggu island senggang (`AlertKind::Update`).
    pending_update: Option<AlertKind>,
}

/// Aktivitas dari API eksternal.
struct External {
    id: String,
    view: ExternalView,
    /// Id tombol (urut sama dengan label di `view.buttons`).
    buttons: Vec<String>,
    priority: Priority,
    since: f64,
    updated: f64,
    ttl: f64,
    images: Vec<Artwork>,
    ending_at: Option<f64>,
}

/// Sama aktivitasnya (aktivitas API dibandingkan per handle, bukan per bentuk tampilan).
fn same_activity(a: ActivityKind, b: ActivityKind) -> bool {
    match (a, b) {
        (ActivityKind::External { handle: x, .. }, ActivityKind::External { handle: y, .. }) => x == y,
        _ => a == b,
    }
}

/// Status yang bertahan setelah island ditutup: (durasi, sisa, berjalan) timer,
/// (berlalu, berjalan) stopwatch, dan durasi timer terakhir.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SavedState {
    pub timer: Option<(f64, f64, bool)>,
    pub stopwatch: Option<(f64, bool)>,
    pub last_timer: f64,
    /// Petunjuk cara memunculkan island yang sudah tampil.
    pub tuck_hints: u32,
}

/// File di shelf.
#[derive(Clone, Debug)]
pub struct ShelfFile {
    pub path: PathBuf,
    pub name: String,
    pub id: u64,
    pub icon: Option<Artwork>,
}

impl App {
    pub fn new(motion: Motion) -> Self {
        Self {
            motion,
            debug: false,
            log_changes: false,
            shape: ShapeAnim::new(ShapeTarget::for_presentation(Presentation::Idle)),
            scene: Scene::new(),
            presentation: Presentation::Idle,
            morph: Spring::RESIZE,
            appear_delay: Some(APPEAR_DELAY),
            replace_content: false,
            swap: None,
            swap_spring: Spring::RESIZE,
            absorb: None,
            identity: 0,
            dirty: true,
            media: None,
            media_off: None,
            media_since: 0.0,
            media_idle_since: None,
            media_gone_since: None,
            seek: None,
            seek_guard: f64::NEG_INFINITY,
            stopwatch: None,
            stopwatch_second: -1,
            timer: None,
            ringing_since: None,
            last_ring: 0.0,
            timer_quarter: -1,
            hidden: Vec::new(),
            expanded: None,
            fullscreen: false,
            hovering: false,
            hovered: None,
            press: None,
            scrub: None,
            collapse_at: None,
            hit_transition: None,
            alert: None,
            unlock_open: false,
            power: None,
            brightness: None,
            config: Config::default(),
            fullscreen_raw: false,
            tuck: tuck::Tuck::Out,
            peek_until: None,
            tuck_hints: 0,
            notification_queue: VecDeque::new(),
            notification_icons: HashMap::new(),
            privacy: PrivacyState::default(),
            indicator: false,
            focus: None,
            shelf: Vec::new(),
            shelf_since: 0.0,
            drop_hover: false,
            send: None,
            send_id: 0,
            send_code: None,
            send_stop: false,
            privacy_ready: false,
            last_timer: 300.0,
            externals: Vec::new(),
            hotspot: None,
            quick: QuickState::default(),
            next_handle: 1,
            ipc_events: Vec::new(),
            alert_images: Vec::new(),
            state_changed: false,
            pending_update: None,
        }
    }

    #[cfg(test)]
    pub fn presentation(&self) -> Presentation {
        self.presentation
    }

    /// Titik tengah pil saat ini (untuk skenario demo).
    pub fn pill_center(&self) -> (f32, f32) {
        let r = self.shape.target().pill_rect();
        (r.center_x(), r.center_y())
    }

    pub fn invalidate(&mut self) {
        self.dirty = true;
    }

    // ---------------------------------------------------------------- aktivitas

    fn media_visible(&self, now: f64) -> bool {
        let Some(m) = &self.media else { return false };
        m.is_playing()
            || self.expanded == Some(ActivityKind::Media)
            || self
                .media_idle_since
                .is_none_or(|t| now - t < self.config.media.linger)
    }

    fn activities(&self, now: f64) -> Vec<ActivityEntry> {
        let mut list = Vec::new();
        if self.media_visible(now) {
            list.push(ActivityEntry {
                kind: ActivityKind::Media,
                priority: Priority::Normal,
                since: self.media_since,
            });
        }
        if let Some((_, since)) = self.stopwatch {
            list.push(ActivityEntry {
                kind: ActivityKind::Stopwatch,
                priority: Priority::Normal,
                since,
            });
        }
        if let Some((_, since)) = self.timer {
            // Timer berdering menyerobot antrean (prioritas tertinggi).
            let priority = if self.ringing_since.is_some() {
                Priority::Critical
            } else {
                Priority::Normal
            };
            list.push(ActivityEntry {
                kind: ActivityKind::Timer,
                priority,
                since,
            });
        }
        for e in &self.externals {
            list.push(ActivityEntry {
                kind: Self::external_kind(e),
                priority: e.priority,
                since: e.since,
            });
        }
        if let Some((_, since)) = self.hotspot
            && self.config.hud.hotspot
        {
            // Seperti iPhone: hotspot tampil terus tapi mengalah pada aktivitas lain.
            list.push(ActivityEntry {
                kind: ActivityKind::Hotspot,
                priority: Priority::Low,
                since,
            });
        }
        list.extend(self.send_activity());
        // Selama file shelf dikirim ke HP cukup satu pil; shelf tampil lagi bila sedang dibuka.
        let sending = self.send.is_some() && self.expanded != Some(ActivityKind::Shelf);
        if (!self.shelf.is_empty() && !sending) || self.drop_hover {
            list.push(ActivityEntry {
                kind: ActivityKind::Shelf,
                priority: if self.drop_hover {
                    Priority::High
                } else {
                    Priority::Low
                },
                since: self.shelf_since,
            });
        }
        list.retain(|a| !self.is_hidden(a.kind));
        list
    }

    fn media_identity(&self) -> u64 {
        self.media
            .as_ref()
            .map_or(0, |m| m.track_key() ^ m.is_playing() as u64)
    }

    fn is_hidden(&self, kind: ActivityKind) -> bool {
        self.hidden.iter().any(|(k, _)| same_activity(*k, kind))
    }

    /// Aktivitas yang sedang menjadi pil utama (target swipe).
    fn primary_activity(&self) -> Option<ActivityKind> {
        match self.presentation {
            Presentation::Compact(k) => Some(k),
            Presentation::Split { primary, .. } => Some(primary),
            _ => None,
        }
    }

    /// Sembunyikan aktivitas utama sementara (swipe, seperti di iPhone).
    pub fn hide_primary(&mut self, now: f64) {
        let Some(kind) = self.primary_activity() else {
            return;
        };
        if kind == ActivityKind::Timer && self.ringing_since.is_some() {
            return; // alarm tidak bisa disembunyikan
        }
        if kind == ActivityKind::Send && self.swipe_send(now) {
            return;
        }
        let until = match kind {
            ActivityKind::Media => Hidden::UntilChange(self.media_identity()),
            _ => Hidden::Until(now + HIDE_FOR),
        };
        if let ActivityKind::External { handle, .. } = kind
            && let Some(e) = self.external_by_handle(handle)
        {
            self.ipc_events.push(IpcEvent::Hidden { id: e.id.clone() });
        }
        self.hidden.push((kind, until));
        self.recompute(now);
        self.dirty = true;
    }

    pub fn unhide_all(&mut self, now: f64) {
        self.hidden.clear();
        self.recompute(now);
        self.dirty = true;
    }

    fn expire_hidden(&mut self, now: f64) {
        let identity = self.media_identity();
        let ringing = self.ringing_since.is_some();
        self.hidden.retain(|(kind, until)| match until {
            Hidden::UntilChange(id) => *id == identity,
            Hidden::Until(t) => now < *t && !(ringing && *kind == ActivityKind::Timer),
        });
    }

    // ---------------------------------------------------------------- timer

    pub fn start_timer(&mut self, seconds: f64, now: f64) {
        self.timer = Some((Countdown::started(seconds, now), now));
        self.last_timer = seconds;
        self.state_changed = true;
        self.ringing_since = None;
        self.timer_quarter = -1;
        self.hidden.retain(|(k, _)| *k != ActivityKind::Timer);
        self.recompute(now);
        self.dirty = true;
    }

    pub fn cancel_timer(&mut self, now: f64) {
        if self.timer.take().is_some() {
            self.state_changed = true;
            self.ringing_since = None;
            if self.expanded == Some(ActivityKind::Timer) {
                self.expanded = None;
            }
            self.recompute(now);
            self.dirty = true;
        }
    }

    fn toggle_timer(&mut self, now: f64) {
        if self.ringing_since.is_some() {
            self.cancel_timer(now);
        } else if let Some((t, _)) = &mut self.timer {
            t.toggle(now);
            self.state_changed = true;
            self.dirty = true;
        }
    }

    fn repeat_timer(&mut self, now: f64) {
        if let Some((t, _)) = self.timer {
            self.expanded = None;
            self.start_timer(t.duration, now);
        }
    }

    fn timer_view(&self, now: f64) -> Option<TimerView> {
        self.timer.map(|(t, _)| TimerView {
            remaining: t.remaining(now),
            fraction: t.fraction(now),
            running: t.is_running(),
            ringing: self.ringing_since.is_some(),
        })
    }

    /// Timer sedang berdering (main menghentikan suaranya begitu ini berakhir).
    pub fn timer_ringing(&self) -> bool {
        self.ringing_since.is_some()
    }

    /// Timer habis → berdering, island terbuka sendiri; suara diulang sampai dihentikan.
    fn tick_timer(&mut self, now: f64, effects: &mut Vec<Effect>) {
        let Some((t, _)) = self.timer else { return };
        match self.ringing_since {
            None if t.is_done(now) => {
                self.ringing_since = Some(now);
                self.last_ring = now;
                self.alert = None;
                if self.passes(true) {
                    self.expanded = Some(ActivityKind::Timer);
                }
                self.collapse_at = None;
                if self.config.timer.sound {
                    effects.push(Effect::Sound(Sound::TimerDone));
                }
                self.dirty = true;
            }
            Some(since) if now - since >= RING_TIMEOUT => self.cancel_timer(now),
            Some(_) if now - self.last_ring >= RING_REPEAT => {
                self.last_ring = now;
                if self.config.timer.sound {
                    effects.push(Effect::Sound(Sound::TimerDone));
                }
            }
            _ => {}
        }
        // Teks detik & cincin diperbarui 4×/dtk (tanpa frame penuh terus-menerus).
        let quarter = (t.remaining(now) * 4.0).ceil() as i64;
        if quarter != self.timer_quarter {
            self.timer_quarter = quarter;
            self.dirty = true;
        }
    }

    /// Identitas isi yang tampil: presentasi + jenis alert (dua alert berbeda dengan ukuran sama
    /// tetap dianggap ganti isi).
    fn identity_of(&self, p: Presentation) -> u64 {
        use std::hash::{Hash, Hasher};
        let mut h = std::hash::DefaultHasher::new();
        p.hash(&mut h);
        if let (Presentation::Alert(_), Some(a)) = (p, &self.alert) {
            std::mem::discriminant(&a.kind).hash(&mut h);
            match &a.kind {
                AlertKind::Notification { id, .. } => id.hash(&mut h),
                AlertKind::KeyLock { key, .. } => (*key as u8).hash(&mut h),
                AlertKind::Privacy { kind, .. } => (*kind as u8).hash(&mut h),
                _ => {}
            }
        }
        h.finish()
    }

    /// iPhone tidak memorf langsung dari satu isi ke isi lain: pil mengecil ke ukuran diam dulu,
    /// lalu melebar ke isi baru. Berlaku antar compact/split/alert yang berbeda aktivitasnya.
    fn is_swap(old: Presentation, new: Presentation) -> bool {
        let primary = |p: Presentation| match p {
            Presentation::Compact(k) | Presentation::Split { primary: k, .. } => Some(k),
            _ => None,
        };
        let collapsed = |p: Presentation| {
            matches!(
                p,
                Presentation::Compact(_) | Presentation::Split { .. } | Presentation::Alert(_)
            )
        };
        if !collapsed(old) || !collapsed(new) {
            return false;
        }
        // Aktivitas kedua masuk/keluar di samping aktivitas yang sama: lingkaran saja yang bergerak.
        !(primary(old).is_some() && primary(old) == primary(new))
    }

    /// Kapan isi baru muncul, mengikuti koreografi iPhone: bentuk dulu, isi menyusul.
    fn content_delay(old: Presentation, new: Presentation) -> f64 {
        match (old, new) {
            // Dibuka (klik/tahan): isi langsung tampil buram lalu menajam.
            (_, Presentation::Expanded(_)) => 0.02,
            (Presentation::Idle | Presentation::Hidden | Presentation::Tucked, _) => CONTENT_LAG,
            (Presentation::Expanded(_), _) => CONTENT_LAG * 0.8,
            _ => APPEAR_DELAY,
        }
    }

    fn recompute(&mut self, now: f64) {
        let acts = self.activities(now);
        if let Some(k) = self.expanded
            && !acts.iter().any(|a| a.kind == k)
        {
            self.expanded = None;
        }
        let alert = self.alert.as_ref().map(|a| a.kind.size());
        let p = scheduler::present(&acts, self.expanded, self.visibility(), alert);
        let indicator = self.config.privacy.indicator && self.privacy.strongest().is_some();
        let identity = self.identity_of(p);
        let changed = p != self.presentation || identity != self.identity;
        if changed || indicator != self.indicator {
            let before = self.shape.geometry(now).bounds();
            let mut target = ShapeTarget::for_presentation(p).with_indicator(indicator);
            if p == Presentation::Hidden && self.tuck == tuck::Tuck::In {
                // Garisnya memudar di tempat; pil tidak ikut muncul sekejap.
                target = ShapeTarget {
                    visible: false,
                    ..ShapeTarget::for_presentation(Presentation::Tucked)
                };
            }
            let old = self.presentation;
            let swap = changed && Self::is_swap(old, p) && !self.motion.reduced;
            // Sampul lagu sedang terbang: tetap diam sampai tiba, lalu membengkak dan melebar.
            let absorb = self.absorb.take().filter(|_| {
                changed && old == Presentation::Idle && p == Presentation::Compact(ActivityKind::Media)
            });
            self.absorb = absorb;
            self.swap_spring = Spring::RESIZE;
            self.indicator = indicator;
            if let Some(arrival) = absorb {
                self.swap = Some((arrival + ABSORB_OPEN, target));
                self.swap_spring = Spring::ABSORB;
                self.morph = self.motion.spring(Spring::ABSORB);
            } else if swap {
                let idle = ShapeTarget::for_presentation(Presentation::Idle).with_indicator(indicator);
                self.morph = self
                    .shape
                    .retarget_with(idle, Spring::SWAP_OUT, now, &self.motion);
                self.swap = Some((now + SWAP_HOLD, target));
            } else {
                self.swap = None;
                self.morph = self.shape.retarget(target, now, &self.motion);
            }
            if absorb.is_none() {
                self.shape.set_swell(false, now, &self.motion);
            }
            self.hit_transition = Some(before.union(&target.bounds()));
            if self.log_changes && changed {
                println!(
                    "[{now:7.3}] {old:?} -> {p:?}{}",
                    match (absorb, swap) {
                        (Some(_), _) => " (menyerap sampul)",
                        (None, true) => " (lewat diam)",
                        _ => "",
                    }
                );
            }
            if changed {
                let delay = if let Some(arrival) = absorb {
                    arrival + ABSORB_OPEN - now + CONTENT_LAG
                } else if swap {
                    SWAP_HOLD + CONTENT_LAG
                } else {
                    Self::content_delay(old, p)
                };
                self.appear_delay = Some(delay);
                self.replace_content |= swap;
            }
            self.presentation = p;
            self.identity = identity;
            if !matches!(p, Presentation::Expanded(_)) {
                self.collapse_at = None;
            }
            self.dirty = true;
        }
    }

    /// Tahap kedua ganti isi: dari ukuran diam melebar ke isi baru.
    fn tick_swap(&mut self, now: f64) {
        if let Some((at, target)) = self.swap
            && now >= at
        {
            self.swap = None;
            self.morph = self
                .shape
                .retarget_with(target, self.swap_spring, now, &self.motion);
            self.dirty = true;
        }
    }

    /// Musik mulai diputar saat island diam: snapshot yang sampulnya pantas diterbangkan ke island.
    /// Dipanggil sebelum [`Self::on_media`]; bila penerbangannya jadi, lanjutkan dengan
    /// [`Self::begin_absorb`].
    pub fn absorb_source<'a>(
        &self,
        next: Option<&'a MediaSnapshot>,
        now: f64,
    ) -> Option<(&'a MediaSnapshot, &'a Artwork)> {
        let m = next.filter(|m| m.is_playing())?;
        let calm = self.presentation == Presentation::Idle
            && self.alert.is_none()
            && self.swap.is_none()
            && !self.fullscreen
            && !self.media_visible(now)
            && !self.is_hidden(ActivityKind::Media);
        (calm && self.config.media.enabled && self.config.media.absorb && !self.motion.reduced)
            .then_some((m, m.artwork.as_ref()?))
    }

    /// Sampul sudah berangkat dan tiba di island pada `arrival`.
    pub fn begin_absorb(&mut self, arrival: f64) {
        self.absorb = Some(arrival);
    }

    /// Sampul tiba: pil membengkak sebentar, lalu kembali.
    fn tick_absorb(&mut self, now: f64) {
        let Some(arrival) = self.absorb else { return };
        if now >= arrival + ABSORB_SWELL {
            self.absorb = None;
            self.shape.set_swell(false, now, &self.motion);
        } else if now >= arrival {
            self.shape.set_swell(true, now, &self.motion);
        } else {
            return;
        }
        self.dirty = true;
    }

    pub fn on_media(&mut self, snapshot: Option<MediaSnapshot>, now: f64) {
        if !self.config.media.enabled {
            self.media_off = snapshot;
            return;
        }
        let was_visible = self.media_visible(now);
        match snapshot {
            Some(mut s) => {
                self.media_gone_since = None;
                // Baru di-seek: pemutar mungkin masih melaporkan posisi sebelum seek.
                if let Some(m) = &self.media
                    && (self.seek.is_some() || now < self.seek_guard)
                    && (&m.app_id, &m.title, &m.artist) == (&s.app_id, &s.title, &s.artist)
                {
                    s.position = m.position;
                    s.position_unix = m.position_unix;
                } else {
                    self.seek = None; // ganti lagu: seek yang tertunda tidak berlaku lagi
                }
                if s.is_playing() {
                    self.media_idle_since = None;
                } else if self.media_idle_since.is_none()
                    || self.media.as_ref().is_some_and(|m| m.is_playing())
                {
                    self.media_idle_since = Some(now);
                }
                self.media = Some(s);
            }
            None => {
                if self.media.is_some() && self.media_gone_since.is_none() {
                    self.media_gone_since = Some(now);
                }
            }
        }
        if !was_visible && self.media_visible(now) {
            self.media_since = now;
        }
        self.recompute(now);
        self.dirty = true;
    }

    pub fn set_fullscreen(&mut self, fullscreen: bool, now: f64) {
        self.fullscreen_raw = fullscreen;
        let fullscreen = fullscreen && self.config.island.hide_in_fullscreen;
        if self.fullscreen != fullscreen {
            self.fullscreen = fullscreen;
            self.recompute(now);
        }
    }

    pub fn set_expanded(&mut self, kind: Option<ActivityKind>, now: f64) {
        self.expanded = kind;
        self.recompute(now);
    }

    pub fn start_stopwatch(&mut self, now: f64) {
        if self.stopwatch.is_none() {
            self.stopwatch = Some((Stopwatch::started(now), now));
            self.state_changed = true;
            self.stopwatch_second = 0;
            self.recompute(now);
            self.dirty = true;
        }
    }

    pub fn stop_stopwatch(&mut self, now: f64) {
        if self.stopwatch.take().is_some() {
            self.state_changed = true;
            if self.expanded == Some(ActivityKind::Stopwatch) {
                self.expanded = None;
            }
            self.recompute(now);
        }
    }

    fn expand_target(&self, in_bubble: bool, now: f64) -> Option<ActivityKind> {
        match self.presentation {
            Presentation::Compact(k) | Presentation::Expanded(k) => Some(k),
            Presentation::Split { primary, secondary } => Some(if in_bubble { secondary } else { primary }),
            Presentation::Tucked => scheduler::ordered(&self.activities(now)).first().map(|a| a.kind),
            Presentation::Idle | Presentation::Hidden | Presentation::Alert(_) => None,
        }
    }

    // ---------------------------------------------------------------- HUD sistem

    /// Tampilkan alert (HUD). Alert sejenis yang sedang tampil diperbarui di tempat.
    /// Tidak menyela saat pengguna sedang membuka island (expanded) atau saat fullscreen.
    pub fn show_alert(&mut self, kind: AlertKind, now: f64) {
        if self.fullscreen
            || matches!(self.presentation, Presentation::Expanded(_))
            || !self.alert_allowed(&kind)
            || !self.passes(Self::important(&kind))
        {
            return;
        }
        match &mut self.alert {
            Some(a) if a.kind.same_category(&kind) && kind != AlertKind::Unlocked => a.refresh(kind, now),
            _ => {
                self.unlock_open = false;
                if self.log_changes {
                    println!("[{now:7.3}] alert {:?}", std::mem::discriminant(&kind));
                }
                // HUD menyela banner notifikasi → banner kembali ke antrean.
                if let Some(old) = self.alert.take()
                    && matches!(old.kind, AlertKind::Notification { .. })
                    && !matches!(kind, AlertKind::Notification { .. })
                {
                    // Waktu tampil pertama dipertahankan agar banner tidak berputar selamanya.
                    self.notification_queue.push_front((old.kind, old.since));
                }
                self.alert = Some(Alert::new(kind, now));
                if let Some(a) = &mut self.alert
                    && matches!(a.kind, AlertKind::Notification { call: false, .. })
                {
                    a.until = a.since + self.config.notifications.duration;
                }
            }
        }
        self.recompute(now);
        self.dirty = true;
    }

    /// Versi baru ditemukan thread pengecek. Ditampilkan saat island senggang (lihat `tick`) agar
    /// tidak menyela alert lain, island yang terbuka, atau app layar penuh; satu yang terbaru saja.
    pub fn on_update(&mut self, version: String, url: String, now: f64) {
        let kind = AlertKind::Update { version, url };
        if self.alert_allowed(&kind) {
            self.pending_update = Some(kind);
            self.show_pending_update(now);
        }
    }

    fn show_pending_update(&mut self, now: f64) {
        if self.alert.is_none()
            && !self.alert_blocked()
            && self.passes(false)
            && let Some(kind) = self.pending_update.take()
        {
            self.show_alert(kind, now);
        }
    }

    pub fn on_system(&mut self, event: SystemEvent, now: f64) {
        let kind = match event {
            SystemEvent::Volume { level, muted } => AlertKind::Volume { level, muted },
            SystemEvent::Mic { muted } => AlertKind::Mic { muted },
            SystemEvent::OutputDevice { name, headphones } => AlertKind::OutputDevice { name, headphones },
            SystemEvent::Network {
                connected,
                wifi,
                name,
            } => AlertKind::Network {
                connected,
                wifi,
                name,
            },
        };
        // Jaringan putus/tersambung akibat mode pesawat atau Wi-Fi yang baru diubah: sudah ada alertnya.
        if matches!(kind, AlertKind::Network { .. }) && now - self.quick.radio_at < RADIO_QUIET {
            return;
        }
        self.show_alert(kind, now);
    }

    /// Status daya terbaru. Pemanggilan pertama hanya menjadi acuan (tanpa alert).
    pub fn on_power(&mut self, s: PowerStatus, now: f64) {
        let Some(prev) = self.power.replace(s) else { return };
        if !s.battery {
            return;
        }
        if s.ac != prev.ac {
            self.show_alert(
                AlertKind::Power {
                    charging: s.ac,
                    percent: s.percent,
                },
                now,
            );
        } else if !s.ac
            && let (Some(p), Some(q)) = (prev.percent, s.percent)
            && [20, 10, 5].iter().any(|&t| p > t && q <= t)
        {
            self.show_alert(AlertKind::LowBattery { percent: q }, now);
        }
        if s.saver != prev.saver {
            self.show_alert(AlertKind::EnergySaver { on: s.saver }, now);
        }
        // Mengisi daya sampai penuh.
        if s.ac && prev.ac && prev.percent.is_some_and(|p| p < 100) && s.percent == Some(100) {
            self.show_alert(AlertKind::BatteryFull, now);
        }
    }

    /// Brightness layar (0..100). Windows mengirim nilai saat ini sewaktu mendaftar → acuan.
    pub fn on_brightness(&mut self, level: u32, now: f64) {
        if self.log_changes {
            println!("[{now:7.3}] brightness {level}");
        }
        let prev = self.brightness.replace(level);
        if prev.is_some_and(|p| p != level) {
            self.show_alert(
                AlertKind::Brightness {
                    level: level as f32 / 100.0,
                },
                now,
            );
        }
    }

    // ---------------------------------------------------------------- pengaturan cepat

    /// Mode pesawat, Bluetooth/Wi-Fi, lampu malam, hotspot, mode daya. Nilai pertama = acuan.
    pub fn on_quick(&mut self, event: QuickEvent, now: f64) {
        let q = &mut self.quick;
        let flip = |slot: &mut Option<bool>, on: bool| slot.replace(on).is_some_and(|p| p != on);
        let alert = match event {
            QuickEvent::Airplane(on) => {
                let changed = flip(&mut q.airplane, on);
                if changed {
                    q.radio_at = now;
                }
                changed.then_some(AlertKind::Airplane { on })
            }
            // Radio ikut berubah saat mode pesawat diganti: cukup satu alert (mode pesawat).
            QuickEvent::Bluetooth(on) => {
                let changed = flip(&mut q.bluetooth, on) && now - q.radio_at > RADIO_QUIET;
                if changed {
                    q.radio_at = now;
                }
                changed.then_some(AlertKind::Radio {
                    kind: RadioKind::Bluetooth,
                    on,
                })
            }
            QuickEvent::Wifi(on) => {
                let changed = flip(&mut q.wifi, on) && now - q.radio_at > RADIO_QUIET;
                if changed {
                    q.radio_at = now;
                }
                changed.then_some(AlertKind::Radio {
                    kind: RadioKind::Wifi,
                    on,
                })
            }
            QuickEvent::NightLight(on) => flip(&mut q.night, on).then_some(AlertKind::NightLight { on }),
            // Masuk/keluar penghemat energi sudah punya alert sendiri; mode game tidak ditampilkan.
            QuickEvent::PowerMode(m) => match (q.power_mode.replace(m).and_then(power_mode), power_mode(m)) {
                (Some(prev), Some(mode)) if prev != mode => Some(AlertKind::PowerMode { mode }),
                _ => None,
            },
            QuickEvent::Hotspot { on, clients } => {
                let before = self.hotspot;
                self.hotspot = on.then(|| (clients, before.map_or(now, |(_, since)| since)));
                if before.is_some() != on {
                    self.recompute(now);
                }
                self.dirty = true;
                None
            }
        };
        if let Some(kind) = alert {
            self.show_alert(kind, now);
        }
    }

    // ---------------------------------------------------------------- Fase 7: API

    fn external_kind(e: &External) -> ActivityKind {
        ActivityKind::External {
            handle: e.view.handle,
            buttons: !e.view.buttons.is_empty(),
        }
    }

    /// Mulai/perbarui aktivitas dari API (dipanggil saat server menerima `activity.start/update`).
    #[allow(clippy::too_many_arguments)]
    pub fn ipc_upsert(
        &mut self,
        id: String,
        mut view: ExternalView,
        buttons: Vec<String>,
        priority: island_ipc::Priority,
        ttl: f64,
        images: Vec<Artwork>,
        now: f64,
    ) -> Result<(), ApiError> {
        if !self.config.api.enabled {
            return Err(ApiError::new(
                ErrorCode::Disabled,
                "API dimatikan di Settings island",
            ));
        }
        let priority = match priority {
            island_ipc::Priority::Low => Priority::Low,
            island_ipc::Priority::Normal => Priority::Normal,
            island_ipc::Priority::High => Priority::High,
        };
        if let Some(e) = self.externals.iter_mut().find(|e| e.id == id) {
            view.handle = e.view.handle;
            e.view = view;
            e.buttons = buttons;
            e.priority = priority;
            e.ttl = ttl;
            e.updated = now;
            e.images = images;
            e.ending_at = None;
        } else {
            if self.externals.len() >= MAX_ACTIVITIES {
                return Err(ApiError::new(
                    ErrorCode::Limit,
                    format!("maksimal {MAX_ACTIVITIES} aktivitas API sekaligus"),
                ));
            }
            view.handle = self.next_handle;
            self.next_handle = self.next_handle.wrapping_add(1).max(1);
            self.externals.push(External {
                id,
                view,
                buttons,
                priority,
                since: now,
                updated: now,
                ttl,
                images,
                ending_at: None,
            });
        }
        self.recompute(now);
        self.dirty = true;
        Ok(())
    }

    /// `activity.end`: hilang sekarang, atau setelah `dismiss_after` detik.
    pub fn ipc_end(&mut self, id: &str, dismiss_after: f64, now: f64) -> Result<(), ApiError> {
        let Some(i) = self.externals.iter().position(|e| e.id == id) else {
            return Err(ApiError::new(
                ErrorCode::NotFound,
                format!("aktivitas {id} tidak ada"),
            ));
        };
        if dismiss_after > 0.0 {
            self.externals[i].ending_at = Some(now + dismiss_after);
        } else {
            self.remove_external(i, "ended", now);
        }
        Ok(())
    }

    /// `alert.show` dari API.
    pub fn ipc_alert(
        &mut self,
        kind: AlertKind,
        duration: f64,
        images: Vec<Artwork>,
        now: f64,
    ) -> Result<(), ApiError> {
        if !self.config.api.enabled {
            return Err(ApiError::new(
                ErrorCode::Disabled,
                "API dimatikan di Settings island",
            ));
        }
        self.alert_images = images;
        self.show_alert(kind, now);
        if let Some(a) = &mut self.alert
            && matches!(a.kind, AlertKind::Custom { .. })
        {
            a.until = a.since + duration;
        }
        Ok(())
    }

    fn remove_external(&mut self, i: usize, reason: &str, now: f64) {
        let e = self.externals.remove(i);
        let kind = Self::external_kind(&e);
        self.hidden.retain(|(k, _)| !same_activity(*k, kind));
        if self.expanded.is_some_and(|k| same_activity(k, kind)) {
            self.expanded = None;
        }
        self.ipc_events.push(IpcEvent::Ended {
            id: e.id,
            reason: reason.into(),
        });
        self.recompute(now);
        self.dirty = true;
    }

    fn tick_externals(&mut self, now: f64) {
        while let Some(i) = self
            .externals
            .iter()
            .position(|e| now >= e.updated + e.ttl || e.ending_at.is_some_and(|t| now >= t))
        {
            let reason = if self.externals[i].ending_at.is_some() {
                "ended"
            } else {
                "ttl"
            };
            self.remove_external(i, reason, now);
        }
    }

    fn external_by_handle(&self, handle: u16) -> Option<&External> {
        self.externals.iter().find(|e| e.view.handle == handle)
    }

    /// Event untuk klien API (tombol, ketuk, disembunyikan, berakhir).
    pub fn take_ipc_events(&mut self) -> Vec<IpcEvent> {
        std::mem::take(&mut self.ipc_events)
    }

    // ---------------------------------------------------------------- Fase 6: config

    /// Terapkan config baru (saat mulai, hot reload, atau dari menu).
    pub fn apply_config(&mut self, config: Config, now: f64) {
        let old = std::mem::replace(&mut self.config, config);
        let c = &self.config;
        let media_on = c.media.enabled && !old.media.enabled;
        if !c.media.enabled {
            if let Some(m) = self.media.take() {
                self.media_off = Some(m);
            }
            self.media_gone_since = None;
            self.media_idle_since = None;
            self.seek = None;
        }
        if !c.notifications.enabled {
            self.notification_queue.clear();
            if self
                .alert
                .as_ref()
                .is_some_and(|a| matches!(a.kind, AlertKind::Notification { .. }))
            {
                self.alert = None;
            }
        }
        if !c.shelf.enabled {
            self.shelf.clear();
            self.drop_hover = false;
        }
        let shelf_off = !c.shelf.enabled;
        if old.timer.presets != c.timer.presets || old.hotkeys != c.hotkeys {
            self.dirty = true;
        }
        if shelf_off {
            self.stop_send(now);
        }
        if !self.config.api.enabled {
            while !self.externals.is_empty() {
                self.remove_external(0, "disabled", now);
            }
        }
        if !self.config.general.check_updates {
            self.pending_update = None;
            if self
                .alert
                .as_ref()
                .is_some_and(|a| matches!(a.kind, AlertKind::Update { .. }))
            {
                self.alert = None;
            }
        }
        if media_on && let Some(m) = self.media_off.take() {
            self.on_media(Some(m), now);
        }
        self.shape
            .set_notch(self.config.island.style == IslandStyle::Notch);
        self.set_fullscreen(self.fullscreen_raw, now);
        self.recompute(now);
        // Bahasa / tampilan bisa berubah: bangun ulang semua konten.
        self.invalidate();
    }

    /// Jenis alert yang diizinkan config.
    fn alert_allowed(&self, kind: &AlertKind) -> bool {
        let h = &self.config.hud;
        match kind {
            AlertKind::Volume { .. } => h.volume,
            AlertKind::Brightness { .. } => h.brightness,
            AlertKind::Seek { .. } => true,
            AlertKind::Mic { .. } => h.microphone,
            AlertKind::OutputDevice { .. } => h.audio_device,
            AlertKind::Power { .. } => h.power,
            AlertKind::LowBattery { .. } => h.low_battery,
            AlertKind::EnergySaver { .. } => h.energy_saver,
            AlertKind::Network { .. } => h.network,
            AlertKind::Unlocked => h.unlock,
            AlertKind::KeyLock { .. } => h.key_lock,
            AlertKind::Notification { .. } => self.config.notifications.enabled,
            AlertKind::Privacy { .. } => self.config.privacy.alert,
            AlertKind::Focus { .. } => self.config.focus.alert,
            AlertKind::Notice { .. } | AlertKind::TuckHint => true,
            AlertKind::Update { .. } => self.config.general.check_updates,
            AlertKind::Custom { .. } => self.config.api.enabled,
            AlertKind::Airplane { .. } => h.airplane,
            AlertKind::Radio { .. } => h.radios,
            AlertKind::NightLight { .. } => h.night_light,
            AlertKind::PowerMode { .. } => h.power_mode,
            AlertKind::BatteryFull => h.power,
        }
    }

    /// Klik pada pil (bukan tombol). Mode "open_app" (seperti iPhone): klik membuka app media,
    /// tahan untuk expand; aktivitas lain tetap expand.
    /// Sentuhan selalu seperti iPhone: ketuk membuka app, tahan membuka island.
    fn click_pill(&mut self, in_bubble: bool, touch: bool, now: f64, effects: &mut Vec<Effect>) {
        // Pemberitahuan versi baru: klik di mana saja pada pil membuka halaman release.
        if let Some(Alert {
            kind: AlertKind::Update { url, .. },
            ..
        }) = &self.alert
        {
            effects.push(Effect::OpenUrl(url.clone()));
            self.alert = None;
            self.recompute(now);
            return;
        }
        let collapsed = !matches!(
            self.presentation,
            Presentation::Expanded(_) | Presentation::Alert(_)
        );
        if (touch || self.config.island.click == ClickAction::OpenApp)
            && collapsed
            && self.expand_target(in_bubble, now) == Some(ActivityKind::Media)
            && let Some(m) = &self.media
        {
            effects.push(Effect::OpenSource(m.app_id.clone()));
            return;
        }
        self.toggle_expand(in_bubble, now);
    }

    /// Daftar hotkey yang perlu didaftarkan (teks tidak valid dilaporkan sebagai error).
    pub fn hotkeys(&self) -> (Vec<(Hotkey, HotkeySpec)>, Vec<String>) {
        let k = &self.config.hotkeys;
        let mut list = Vec::new();
        let mut errors = Vec::new();
        for (key, text) in [
            (Hotkey::Quit, &k.quit),
            (Hotkey::Stopwatch, &k.stopwatch),
            (Hotkey::Timer, &k.timer),
            (Hotkey::Expand, &k.expand),
            (Hotkey::Debug, &k.debug),
            // Terakhir: kombinasi yang sudah dipilih pengguna untuk hal lain tetap menang.
            (Hotkey::Hide, &k.hide),
        ] {
            match HotkeySpec::parse(text) {
                Ok(Some(spec)) if !list.iter().any(|(_, s)| *s == spec) => list.push((key, spec)),
                Ok(Some(_)) => errors.push(i18n::hotkey_invalid(text)),
                Ok(None) => {}
                Err(e) => {
                    eprintln!("[hotkey] {text}: {e}");
                    errors.push(i18n::hotkey_invalid(text));
                }
            }
        }
        (list, errors)
    }

    // ---------------------------------------------------------------- Fase 5

    fn alert_blocked(&self) -> bool {
        self.fullscreen || self.expanded.is_some() || matches!(self.presentation, Presentation::Expanded(_))
    }

    /// Notifikasi Windows baru → banner. Banner yang sedang tampil tidak disela (kecuali
    /// panggilan); sisanya antre. Saat Focus aktif hanya panggilan yang ditampilkan.
    pub fn on_notification(&mut self, ev: NotificationEvent, now: f64) {
        let n = &self.config.notifications;
        let mut ev = ev;
        ev.is_call &= n.calls;
        let silenced = self.focus == Some(true) && self.config.focus.silence_notifications && !ev.is_call;
        if !n.enabled || silenced || n.is_muted(&ev.app_name) || !self.passes(ev.is_call) {
            return;
        }
        if !n.show_content && !ev.is_call {
            ev.title = i18n::s().new_notification.into();
            ev.body.clear();
        }
        let icon = ev.icon.map(|art| {
            let id = art.id;
            self.notification_icons.insert(id, art);
            id
        });
        let kind = AlertKind::Notification {
            id: ev.id,
            app_id: ev.app_id,
            app: ev.app_name,
            title: ev.title,
            body: ev.body,
            icon,
            call: ev.is_call,
        };
        let showing_banner = self
            .alert
            .as_ref()
            .is_some_and(|a| matches!(a.kind, AlertKind::Notification { .. }));
        if !self.alert_blocked() && (ev.is_call || !showing_banner) {
            if ev.is_call
                && let Some(a) = self
                    .alert
                    .take_if(|a| matches!(a.kind, AlertKind::Notification { .. }))
            {
                self.notification_queue.push_front((a.kind, a.since));
            }
            self.show_alert(kind, now);
        } else {
            if self.notification_queue.len() >= NOTIFICATION_QUEUE {
                self.notification_queue.pop_front();
            }
            self.notification_queue.push_back((kind, now));
        }
    }

    /// Banner berikutnya dari antrean (yang terlalu lama menunggu dibuang).
    fn next_notification(&mut self, now: f64) {
        if self.alert.is_some() || self.alert_blocked() {
            return;
        }
        while let Some((kind, at)) = self.notification_queue.pop_front() {
            let max_wait = if matches!(kind, AlertKind::Notification { call: true, .. }) {
                15.0
            } else {
                30.0
            };
            if now - at <= max_wait {
                self.show_alert(kind, now);
                return;
            }
        }
    }

    /// Tutup alert yang sedang tampil (demo).
    pub fn dismiss_alert(&mut self, now: f64) {
        if self.alert.take().is_some() {
            self.recompute(now);
            self.dirty = true;
        }
    }

    /// Kamera/mikrofon/perekaman layar: titik indikator selama dipakai + alert saat mulai.
    pub fn on_privacy(&mut self, state: PrivacyState, now: f64) {
        let old = std::mem::replace(&mut self.privacy, state);
        if std::mem::replace(&mut self.privacy_ready, true) {
            for kind in [PrivacyKind::Camera, PrivacyKind::Screen, PrivacyKind::Microphone] {
                if old.apps(kind).is_empty()
                    && let Some(app) = self.privacy.apps(kind).first()
                {
                    let app = app.clone();
                    self.show_alert(AlertKind::Privacy { kind, app }, now);
                    break;
                }
            }
        }
        self.recompute(now);
        self.dirty = true;
    }

    /// Sesi Focus Windows. Panggilan pertama hanya acuan.
    pub fn on_focus(&mut self, active: bool, now: f64) {
        if self.focus.replace(active).is_some_and(|prev| prev != active) {
            self.show_alert(AlertKind::Focus { active }, now);
        }
    }

    /// File sedang diseret di atas island: island membuka "Lepas file di sini".
    pub fn set_drop_hover(&mut self, on: bool, now: f64) {
        if !self.config.shelf.enabled && on {
            return;
        }
        if on == self.drop_hover {
            return;
        }
        self.drop_hover = on;
        if on {
            self.alert = None;
            self.hidden.retain(|(k, _)| *k != ActivityKind::Shelf);
            self.expanded = Some(ActivityKind::Shelf);
            self.collapse_at = None;
        } else if self.send.is_some() {
            self.expanded = Some(ActivityKind::Send);
        } else if self.shelf.is_empty() {
            if self.expanded == Some(ActivityKind::Shelf) {
                self.expanded = None;
            }
        } else {
            self.collapse_at = Some(now + self.config.island.auto_collapse);
        }
        self.recompute(now);
        self.dirty = true;
    }

    /// File dilepas di island → masuk shelf; island terbuka sebentar menampilkannya.
    pub fn add_files(&mut self, files: Vec<ShelfFile>, now: f64) {
        if !self.config.shelf.enabled {
            return;
        }
        self.drop_hover = false;
        if self.shelf.is_empty() {
            self.shelf_since = now;
        }
        for f in files {
            if !self.shelf.iter().any(|s| s.path == f.path) {
                self.shelf.push(f);
            }
        }
        if self.shelf.len() > SHELF_MAX {
            let extra = self.shelf.len() - SHELF_MAX;
            self.shelf.drain(..extra);
        }
        if self.shelf.is_empty() {
            self.expanded = None;
        } else {
            self.hidden.retain(|(k, _)| *k != ActivityKind::Shelf);
            self.expanded = Some(ActivityKind::Shelf);
            self.collapse_at = Some(now + SHELF_PEEK);
        }
        self.recompute(now);
        self.dirty = true;
    }

    /// Thumbnail file shelf selesai dibaca (thread latar).
    pub fn set_shelf_icon(&mut self, id: u64, art: Artwork) {
        if let Some(f) = self.shelf.iter_mut().find(|f| f.id == id) {
            f.icon = Some(art);
            self.dirty = true;
        }
    }

    pub fn clear_shelf(&mut self, now: f64) {
        self.shelf.clear();
        self.stop_send(now);
        if self.expanded == Some(ActivityKind::Shelf) {
            self.expanded = None;
        }
        self.recompute(now);
        self.dirty = true;
    }

    /// File shelf mulai indeks ubin `i` (ubin terakhir "+N lagi" mewakili sisanya).
    fn shelf_paths_from(&self, i: usize, all_rest: bool) -> Vec<PathBuf> {
        let more = all_rest && i == view::SHELF_TILES - 1 && self.shelf.len() > view::SHELF_TILES;
        let end = if more {
            self.shelf.len()
        } else {
            (i + 1).min(self.shelf.len())
        };
        self.shelf
            .get(i..end)
            .map_or_else(Vec::new, |s| s.iter().map(|f| f.path.clone()).collect())
    }

    /// Status timer/stopwatch untuk disimpan (lihat `state.rs`).
    pub fn saved_state(&self, now: f64) -> SavedState {
        SavedState {
            timer: self
                .timer
                .filter(|_| self.ringing_since.is_none())
                .map(|(t, _)| (t.duration, t.remaining(now), t.is_running())),
            stopwatch: self.stopwatch.map(|(s, _)| (s.elapsed(now), s.is_running())),
            last_timer: self.last_timer,
            tuck_hints: self.tuck_hints,
        }
    }

    /// Pulihkan status yang disimpan `ago` detik lalu.
    pub fn restore(&mut self, s: SavedState, ago: f64, now: f64) {
        // Yang lebih dulu berjalan tetap di pil, yang belakangan di lingkaran (seperti sebelum ditutup).
        let ago = ago.max(0.0);
        self.last_timer = s.last_timer.max(10.0);
        self.tuck_hints = s.tuck_hints;
        if let Some((duration, remaining, running)) = s.timer {
            let left = if running { remaining - ago } else { remaining };
            // Habis saat island mati: berdering jika belum lama, selain itu dibuang.
            if left > -RING_TIMEOUT / 2.0 {
                let since = now - (duration - left).max(0.0);
                self.timer = Some((Countdown::restored(duration, left.max(0.0), running, now), since));
            }
        }
        if let Some((elapsed, running)) = s.stopwatch {
            let elapsed = if running { elapsed + ago } else { elapsed };
            self.stopwatch = Some((Stopwatch::restored(elapsed, running, now), now - elapsed));
        }
        self.recompute(now);
        self.dirty = true;
    }

    /// `true` sekali setelah timer/stopwatch berubah (main menyimpan ke disk).
    pub fn take_state_changed(&mut self) -> bool {
        std::mem::take(&mut self.state_changed)
    }

    /// Roda mouse di atas island → volume (di atas timer: ubah sisa waktu).
    pub fn on_wheel(&mut self, delta: i32, now: f64) -> Vec<Effect> {
        if matches!(self.presentation, Presentation::Hidden | Presentation::Tucked) || delta == 0 {
            return Vec::new();
        }
        // Di atas timer (compact/expanded): roda mengubah sisa waktu per menit.
        if matches!(
            self.presentation,
            Presentation::Compact(ActivityKind::Timer) | Presentation::Expanded(ActivityKind::Timer)
        ) && self.ringing_since.is_none()
            && let Some((t, _)) = &mut self.timer
        {
            t.adjust(delta as f64 / 120.0 * TIMER_WHEEL_STEP, now);
            self.last_timer = t.duration;
            self.timer_quarter = -1;
            self.state_changed = true;
            self.dirty = true;
            return Vec::new();
        }
        if !self.config.island.scroll_volume {
            return Vec::new();
        }
        vec![Effect::Volume(delta as f32 / 120.0 * VOLUME_STEP)]
    }

    /// Shift+scroll di atas island → maju/mundur dalam lagu, di mana pun lagunya tampil.
    pub fn on_shift_wheel(&mut self, delta: i32, now: f64, unix_now: f64) -> Vec<Effect> {
        if matches!(self.presentation, Presentation::Hidden | Presentation::Tucked) || delta == 0 {
            return Vec::new();
        }
        let Some(m) = self.media.as_mut().filter(|m| m.can_seek && m.duration > 0.0) else {
            return Vec::new();
        };
        let step = delta as f64 / 120.0 * SEEK_STEP;
        let target = (m.position_at(unix_now) + step).clamp(0.0, m.duration);
        m.position = target;
        m.position_unix = unix_now;
        let duration = m.duration;
        self.seek = Some((target, now + SEEK_SETTLE));
        self.dirty = true;
        self.show_alert(
            AlertKind::Seek {
                position: target,
                duration,
                forward: delta > 0,
            },
            now,
        );
        Vec::new()
    }

    fn toggle_expand(&mut self, in_bubble: bool, now: f64) {
        if matches!(self.presentation, Presentation::Alert(_)) {
            // Klik pada alert = tutup alert.
            self.alert = None;
            self.recompute(now);
            return;
        }
        let next = if matches!(self.presentation, Presentation::Expanded(_)) {
            None
        } else {
            self.expand_target(in_bubble, now)
        };
        self.set_expanded(next, now);
    }

    fn media_toggle(&mut self, now: f64, unix_now: f64, effects: &mut Vec<Effect>) {
        let Some(m) = &mut self.media else { return };
        if !m.can_toggle {
            return;
        }
        // Optimistis: ikon langsung berganti; GSMTC akan mengonfirmasi.
        m.position = m.position_at(unix_now);
        m.position_unix = unix_now;
        m.status = if m.is_playing() {
            PlaybackStatus::Paused
        } else {
            PlaybackStatus::Playing
        };
        self.media_idle_since = if m.is_playing() { None } else { Some(now) };
        effects.push(Effect::Media(MediaCommand::TogglePlayPause));
        self.recompute(now);
        self.dirty = true;
    }

    // ---------------------------------------------------------------- input

    fn progress_value(&self, x: f32, now: f64) -> Option<f32> {
        let f = self.scene.frame_of(Key::of("progress"), now)?;
        Some(((x - f.x) / f.w.max(1.0)).clamp(0.0, 1.0))
    }

    pub fn on_move(&mut self, x: f32, y: f32, now: f64) -> Vec<Effect> {
        let mut effects = Vec::new();
        if self.click_through() {
            return effects;
        }
        self.peek_until = None;
        if self.log_changes && !self.hovering {
            println!("[{now:7.3}] hover masuk ({x:.0}, {y:.0})");
        }
        // Ubin file shelf diseret → drag-and-drop file keluar island.
        if let Some(p) = &self.press
            && !p.touch // seret file butuh tombol mouse; dengan jari cukup ketuk untuk membuka
            && let Some(Action::ShelfFile(i)) = p.action
            && (x - p.start_x).hypot(y - p.start_y) > DRAG_START
        {
            let paths = self.shelf_paths_from(i as usize, true);
            self.press = None;
            self.shape.set_pressed(false, now, &self.motion);
            if !paths.is_empty() {
                effects.push(Effect::DragOut(paths));
            }
            self.dirty = true;
            return effects;
        }
        // Swipe horizontal pada pil compact/split → island ikut bergeser (efek karet).
        let swipeable = self.config.island.swipe_to_hide
            && matches!(
                self.presentation,
                Presentation::Compact(_) | Presentation::Split { .. }
            );
        let drag = self
            .press
            .as_ref()
            .filter(|_| self.scrub.is_none())
            .and_then(|p| {
                let (dx, dy) = (x - p.start_x, y - p.start_y);
                let start = if p.touch { TOUCH_SLOP } else { DRAG_START };
                p.drag.or_else(|| {
                    if self.lifts(p, dx, y) {
                        Some(Drag::Lift)
                    } else if swipeable && dx.abs() > start && (!p.touch || dx.abs() > dy.abs()) {
                        Some(Drag::Side)
                    } else {
                        None
                    }
                })
            });
        if let (Some(drag), Some(p)) = (drag, &mut self.press) {
            if p.drag.replace(drag).is_none() {
                p.long_fired = true;
                self.shape.set_pressed(false, now, &self.motion);
            }
            match drag {
                Drag::Side => self.shape.set_drag(x - p.start_x),
                Drag::Lift => self.shape.set_lift(y - p.start_y),
            }
            self.dirty = true;
            return effects;
        }
        if let Some(p) = &mut self.press
            && p.touch
            && !p.moved
            && self.scrub.is_none()
            && (x - p.start_x).hypot(y - p.start_y) > TOUCH_SLOP
        {
            p.moved = true;
            p.long_fired = true;
            self.shape.set_pressed(false, now, &self.motion);
            self.dirty = true;
        }
        // Mouse tertangkap selama tombolnya ditekan: di luar island klik dan tahan batal.
        let outside = self.scrub.is_none() && !self.inside(x, y, now);
        if let Some(p) = self.press.as_mut().filter(|p| !p.touch && outside) {
            p.long_fired = true;
            self.shape.set_pressed(false, now, &self.motion);
            self.shape.set_hover(false, now, &self.motion);
            self.hovering = false;
            self.dirty = true;
            return effects;
        }
        if !self.hovering {
            self.hovering = true;
            self.shape.set_hover(true, now, &self.motion);
        }
        self.collapse_at = None;
        let hovered = self.scene.hit(x, y, now).map(|h| h.0);
        if hovered != self.hovered {
            self.hovered = hovered;
            self.dirty = true;
        }
        if self.scrub.is_some() {
            self.scrub = self.progress_value(x, now).or(self.scrub);
            self.dirty = true;
        }
        effects
    }

    /// Jari atau pena pada island: ketuk, tahan, geser ke samping (sembunyikan aktivitas), geser ke
    /// atas (tutup kartu, lalu sembunyikan island). `x`/`y` dalam DIP kanvas.
    pub fn on_touch(&mut self, phase: TouchPhase, x: f32, y: f32, now: f64, unix_now: f64) -> Vec<Effect> {
        let mut effects = Vec::new();
        match phase {
            TouchPhase::Down if self.click_through() => self.peek(now),
            TouchPhase::Down => {
                self.collapse_at = None;
                self.peek_until = None;
                // Banner tidak hilang selagi disentuh; tanpa pembesaran hover milik mouse.
                self.hovering = true;
                effects = self.on_down(Button::Left, x, y, now);
                if let Some(p) = &mut self.press {
                    p.touch = true;
                }
            }
            TouchPhase::Move if self.press.is_some() => effects = self.on_move(x, y, now),
            TouchPhase::Move => {}
            TouchPhase::Up => {
                let press = self.press.as_ref();
                // Pil diam tidak punya isi untuk dibuka: tahan = menu (timer, stopwatch, Settings).
                let menu = self.presentation == Presentation::Idle
                    && press.is_some_and(|p| !p.moved && p.drag.is_none() && now - p.at >= LONG_PRESS);
                effects = self.on_up(Button::Left, x, y, now, unix_now);
                if menu {
                    effects.push(Effect::ContextMenu { touch: true });
                }
                self.end_touch(now);
            }
            TouchPhase::Cancel => {
                self.press = None;
                self.scrub = None;
                self.shape.set_pressed(false, now, &self.motion);
                self.release_drags(now);
                self.end_touch(now);
            }
        }
        effects
    }

    fn end_touch(&mut self, now: f64) {
        self.hovering = false;
        self.hovered = None;
        self.shape.set_hover(false, now, &self.motion);
        let delay = self.config.island.auto_collapse.max(TOUCH_COLLAPSE);
        self.collapse_after(delay, now);
        self.leave_peek(delay, now);
        self.dirty = true;
    }

    fn release_drags(&mut self, now: f64) {
        self.shape.release_drag(now, &self.motion);
        self.shape.release_lift(now, &self.motion);
    }

    /// Titik ini di dalam area klik island.
    fn inside(&self, x: f32, y: f32, now: f64) -> bool {
        let r = self.hit_bounds(now).inflate(4.0);
        (r.x..=r.right()).contains(&x) && y <= r.bottom() && (y >= r.y || self.reaches_edge())
    }

    /// Alarm timer yang berdering tetap terbuka sampai dihentikan.
    fn ringing_open(&self) -> bool {
        self.ringing_since.is_some() && self.presentation == Presentation::Expanded(ActivityKind::Timer)
    }

    fn collapse_after(&mut self, delay: f64, now: f64) {
        if matches!(self.presentation, Presentation::Expanded(_))
            && self.scrub.is_none()
            && !self.ringing_open()
            && !self.send_pinned()
        {
            self.collapse_at = Some(now + delay);
        }
    }

    pub fn on_leave(&mut self, now: f64) {
        // Kursor mouse pergi selagi jari menyentuh island: biarkan sentuhannya selesai dulu.
        if self.press.as_ref().is_some_and(|p| p.touch) {
            return;
        }
        if self.press.as_ref().is_some_and(|p| p.drag.is_some()) {
            self.release_drags(now);
        }
        self.hovering = false;
        self.hovered = None;
        self.shape.set_hover(false, now, &self.motion);
        if self.press.is_some() && self.scrub.is_none() {
            self.press = None;
            self.shape.set_pressed(false, now, &self.motion);
        }
        self.collapse_after(self.config.island.auto_collapse, now);
        self.leave_peek(self.config.island.auto_collapse, now);
        self.dirty = true;
    }

    pub fn on_down(&mut self, button: Button, x: f32, y: f32, now: f64) -> Vec<Effect> {
        if button != Button::Left || self.click_through() {
            return Vec::new();
        }
        self.shape.set_pressed(true, now, &self.motion);
        let hit = self.scene.hit(x, y, now);
        let in_bubble = self
            .shape
            .target()
            .bubble_rect()
            .is_some_and(|b| b.inflate(4.0).contains(x, y));
        self.press = Some(Press {
            key: hit.map(|h| h.0),
            action: hit.map(|h| h.1),
            at: now,
            long_fired: false,
            in_bubble,
            start_x: x,
            start_y: y,
            drag: None,
            touch: false,
            moved: false,
        });
        if hit.map(|h| h.1) == Some(Action::MediaSeek) {
            self.scrub = self.progress_value(x, now);
        }
        self.dirty = true;
        Vec::new()
    }

    pub fn on_up(&mut self, button: Button, x: f32, y: f32, now: f64, unix_now: f64) -> Vec<Effect> {
        let mut effects = Vec::new();
        if self.click_through() {
            return effects;
        }
        match button {
            Button::Right => effects.push(Effect::ContextMenu { touch: false }),
            Button::Middle => self.media_toggle(now, unix_now, &mut effects),
            Button::Left => {
                self.shape.set_pressed(false, now, &self.motion);
                let Some(press) = self.press.take() else {
                    self.release_drags(now);
                    return effects;
                };
                if let Some(drag) = press.drag {
                    match drag {
                        Drag::Side if (x - press.start_x).abs() >= SWIPE_HIDE => self.hide_primary(now),
                        Drag::Side => {}
                        Drag::Lift => self.end_lift(&press, y, now),
                    }
                    self.release_drags(now);
                    self.dirty = true;
                    return effects;
                }
                if let Some(value) = self.scrub.take() {
                    if let Some(m) = &mut self.media {
                        let target = value as f64 * m.duration;
                        m.position = target;
                        m.position_unix = unix_now;
                        effects.push(Effect::Media(MediaCommand::Seek(target)));
                    }
                } else if !press.long_fired && self.inside(x, y, now) {
                    let still_on = self.scene.hit(x, y, now).map(|h| h.0);
                    match press.action {
                        Some(action) if still_on == press.key => {
                            self.perform(action, now, unix_now, &mut effects)
                        }
                        Some(_) => {}
                        None => self.click_pill(press.in_bubble, press.touch, now, &mut effects),
                    }
                }
            }
        }
        self.dirty = true;
        effects
    }

    fn perform(&mut self, action: Action, now: f64, unix_now: f64, effects: &mut Vec<Effect>) {
        match action {
            Action::MediaToggle => self.media_toggle(now, unix_now, effects),
            Action::MediaNext => effects.push(Effect::Media(MediaCommand::Next)),
            Action::MediaPrevious => effects.push(Effect::Media(MediaCommand::Previous)),
            Action::MediaSeek => {}
            Action::OpenSource => {
                if let Some(m) = &self.media {
                    effects.push(Effect::OpenSource(m.app_id.clone()));
                }
                self.set_expanded(None, now);
            }
            Action::StopwatchToggle => {
                if let Some((sw, _)) = &mut self.stopwatch {
                    sw.toggle(now);
                    self.state_changed = true;
                }
            }
            Action::StopwatchStop => self.stop_stopwatch(now),
            Action::TimerToggle => self.toggle_timer(now),
            Action::TimerCancel => self.cancel_timer(now),
            Action::TimerRepeat => self.repeat_timer(now),
            Action::DismissNotification => self.dismiss_alert(now),
            Action::OpenHotspotSettings => effects.push(Effect::OpenUri("ms-settings:network-mobilehotspot")),
            Action::OpenNotification => {
                if let Some(a) = self.alert.take() {
                    if let AlertKind::Notification { app_id, .. } = a.kind {
                        effects.push(Effect::OpenSource(app_id));
                    }
                    self.recompute(now);
                }
            }
            Action::ShelfShare => self.start_send(now, effects),
            Action::SendClose => self.stop_send(now),
            Action::SendOther => {
                effects.push(Effect::Share(self.send_paths()));
                self.stop_send(now);
            }
            Action::SendFirewall => effects.push(Effect::OpenUri("windowsdefender://network")),
            Action::ShelfClear => self.clear_shelf(now),
            Action::ExternalButton { handle, button } => {
                if let Some(e) = self.external_by_handle(handle)
                    && let Some(id) = e.buttons.get(button as usize)
                {
                    let event = IpcEvent::Action {
                        id: e.id.clone(),
                        button: id.clone(),
                    };
                    self.ipc_events.push(event);
                }
            }
            Action::ExternalOpen(handle) => {
                if let Some(e) = self.external_by_handle(handle) {
                    let event = IpcEvent::Tap { id: e.id.clone() };
                    self.ipc_events.push(event);
                }
            }
            Action::ShelfFile(i) => {
                if let Some(path) = self.shelf_paths_from(i as usize, false).pop() {
                    effects.push(Effect::OpenFile(path));
                    self.set_expanded(None, now);
                }
            }
        }
    }

    pub fn on_hotkey(&mut self, key: Hotkey, now: f64) -> Vec<Effect> {
        match key {
            Hotkey::Hide => self.toggle_tuck(now),
            Hotkey::Quit => return vec![Effect::Quit],
            Hotkey::Stopwatch => {
                if self.stopwatch.is_some() {
                    self.stop_stopwatch(now)
                } else {
                    self.start_stopwatch(now)
                }
            }
            Hotkey::Timer => {
                if self.timer.is_some() {
                    self.toggle_timer(now)
                } else {
                    self.start_timer(self.last_timer, now)
                }
            }
            Hotkey::Expand => self.toggle_expand(false, now),
            Hotkey::Debug => self.debug = !self.debug,
        }
        self.dirty = true;
        Vec::new()
    }

    /// Teks petunjuk hotkey di menu ("\tCtrl+Alt+S"), kosong bila hotkey dimatikan/tidak valid.
    fn hint(spec: &str) -> String {
        match HotkeySpec::parse(spec) {
            Ok(Some(h)) => format!("\t{h}"),
            _ => String::new(),
        }
    }

    fn tuck_item(&self) -> MenuItem {
        let s = i18n::s();
        let text = if self.tucked() {
            s.show_island
        } else {
            s.hide_island
        };
        MenuItem::new(
            MENU_TUCK,
            format!("{text}{}", Self::hint(&self.config.hotkeys.hide)),
        )
    }

    /// Menu klik kanan pada island.
    pub fn menu_items(&self) -> Vec<MenuItem> {
        let s = i18n::s();
        let keys = &self.config.hotkeys;
        let mut items = vec![self.tuck_item(), MenuItem::separator()];
        if let Some(m) = &self.media {
            items.push(MenuItem::new(MENU_OPEN, i18n::open_app(&m.app_name)));
            items.push(MenuItem::new(
                MENU_TOGGLE,
                if m.is_playing() { s.pause } else { s.play },
            ));
        }
        let sw = if self.stopwatch.is_some() {
            s.stop_stopwatch
        } else {
            s.start_stopwatch
        };
        items.push(MenuItem::new(
            MENU_STOPWATCH,
            format!("{sw}{}", Self::hint(&keys.stopwatch)),
        ));
        match &self.timer {
            None => {
                for (i, minutes) in self.config.timer.presets.iter().enumerate() {
                    let hint = if (*minutes as f64 * 60.0 - self.last_timer).abs() < 0.5 {
                        Self::hint(&keys.timer)
                    } else {
                        String::new()
                    };
                    items.push(MenuItem::new(
                        MENU_TIMER_PRESET + i as u32,
                        format!("{}{hint}", i18n::timer_minutes(*minutes)),
                    ));
                }
            }
            Some((t, _)) => {
                let label = if t.is_running() {
                    s.pause_timer
                } else {
                    s.resume_timer
                };
                if self.ringing_since.is_none() {
                    items.push(MenuItem::new(
                        MENU_TIMER_TOGGLE,
                        format!("{label}{}", Self::hint(&keys.timer)),
                    ));
                }
                items.push(MenuItem::new(MENU_TIMER_CANCEL, s.cancel_timer));
            }
        }
        if self.primary_activity().is_some() {
            items.push(MenuItem::new(MENU_HIDE, s.hide_activity));
        }
        if !self.hidden.is_empty() {
            items.push(MenuItem::new(MENU_UNHIDE, s.show_hidden));
        }
        if self.send.is_some() {
            items.push(MenuItem::new(MENU_SEND_STOP, s.send_stop));
        }
        if !self.shelf.is_empty() {
            items.push(MenuItem::new(
                MENU_SHELF_CLEAR,
                i18n::clear_shelf(self.shelf.len()),
            ));
        }
        let banners = if self.config.notifications.enabled {
            s.banners_off
        } else {
            s.banners_on
        };
        items.push(MenuItem::new(MENU_NOTIFICATIONS, banners));
        items.push(MenuItem::separator());
        items.push(MenuItem::new(MENU_SETTINGS, s.settings));
        items.push(MenuItem::new(
            MENU_QUIT,
            format!("{}{}", s.quit, Self::hint(&keys.quit)),
        ));
        items
    }

    /// Menu klik kanan pada ikon tray.
    pub fn tray_menu_items(&self) -> Vec<MenuItem> {
        let s = i18n::s();
        vec![
            MenuItem::new(MENU_SETTINGS, s.settings),
            self.tuck_item(),
            MenuItem::new(MENU_OPEN_CONFIG, s.open_config),
            MenuItem::new(MENU_AUTOSTART, s.start_with_windows).checked(self.config.general.autostart),
            MenuItem::separator(),
            MenuItem::new(MENU_RESTART, s.restart_island),
            MenuItem::new(MENU_QUIT, s.quit),
        ]
    }

    /// Ubah config dari menu → simpan (hot reload menerapkannya kembali, tanpa efek ganda).
    fn change_config(&mut self, now: f64, effects: &mut Vec<Effect>, f: impl FnOnce(&mut Config)) {
        let mut config = self.config.clone();
        f(&mut config);
        self.apply_config(config.clone(), now);
        effects.push(Effect::SaveConfig(Box::new(config)));
    }

    pub fn on_menu(&mut self, id: u32, now: f64, unix_now: f64) -> Vec<Effect> {
        let mut effects = Vec::new();
        match id {
            MENU_OPEN => {
                if let Some(m) = &self.media {
                    effects.push(Effect::OpenSource(m.app_id.clone()));
                }
            }
            MENU_TOGGLE => self.media_toggle(now, unix_now, &mut effects),
            MENU_STOPWATCH => effects.extend(self.on_hotkey(Hotkey::Stopwatch, now)),
            MENU_TIMER_TOGGLE => self.toggle_timer(now),
            MENU_TIMER_CANCEL => self.cancel_timer(now),
            MENU_HIDE => self.hide_primary(now),
            MENU_UNHIDE => self.unhide_all(now),
            MENU_SHELF_CLEAR => self.clear_shelf(now),
            MENU_SEND_STOP => self.stop_send(now),
            MENU_NOTIFICATIONS => self.change_config(now, &mut effects, |c| {
                c.notifications.enabled = !c.notifications.enabled
            }),
            MENU_SETTINGS => effects.push(Effect::OpenSettings),
            MENU_OPEN_CONFIG => effects.push(Effect::OpenConfig),
            MENU_TUCK => self.toggle_tuck(now),
            MENU_AUTOSTART => {
                self.change_config(now, &mut effects, |c| c.general.autostart = !c.general.autostart)
            }
            id if (MENU_TIMER_PRESET..MENU_TIMER_PRESET + 16).contains(&id) => {
                if let Some(minutes) = self.config.timer.presets.get((id - MENU_TIMER_PRESET) as usize) {
                    self.start_timer(*minutes as f64 * 60.0, now);
                }
            }
            MENU_RESTART => effects.push(Effect::Restart),
            MENU_QUIT => effects.push(Effect::Quit),
            _ => {}
        }
        self.dirty = true;
        effects
    }

    // ---------------------------------------------------------------- waktu

    /// Timer: long-press, auto-collapse, media hilang/menganggur, detik stopwatch, timer
    /// hitung mundur. Mengembalikan efek (mis. suara alarm).
    pub fn tick(&mut self, now: f64) -> Vec<Effect> {
        let mut effects = Vec::new();
        self.tick_timer(now, &mut effects);
        self.tick_absorb(now);
        self.tick_swap(now);
        self.tick_externals(now);
        self.tick_send(now);
        self.tick_tuck(now);
        if let Some((target, at)) = self.seek
            && now >= at
        {
            self.seek = None;
            self.seek_guard = now + SEEK_GUARD;
            effects.push(Effect::Media(MediaCommand::Seek(target)));
        }
        self.expire_hidden(now);
        if let Some(t) = self.media_gone_since
            && now - t >= MEDIA_GONE_GRACE
        {
            self.media = None;
            self.media_gone_since = None;
            self.media_idle_since = None;
        }
        if let Some(p) = &mut self.press
            && !p.long_fired
            && self.scrub.is_none()
            && now - p.at >= LONG_PRESS
        {
            p.long_fired = true;
            let in_bubble = p.in_bubble;
            if !matches!(self.presentation, Presentation::Expanded(_)) {
                self.shape.set_pressed(false, now, &self.motion);
                self.expanded = self.expand_target(in_bubble, now);
            }
        }
        if let Some(t) = self.collapse_at
            && now >= t
        {
            self.collapse_at = None;
            self.expanded = None;
        }
        if let Some((sw, _)) = &self.stopwatch {
            let second = sw.elapsed(now).floor() as i64;
            if second != self.stopwatch_second {
                self.stopwatch_second = second;
                self.dirty = true;
            }
        }
        // Kursor di atas banner notifikasi / pemberitahuan versi baru → tetap tampil.
        if self.hovering
            && let Some(a) = &mut self.alert
            && matches!(a.kind, AlertKind::Notification { .. } | AlertKind::Update { .. })
        {
            a.until = a.until.max(now + BANNER_HOLD);
        }
        if let Some(a) = &self.alert {
            if now >= a.until {
                self.alert = None;
            } else if a.kind == AlertKind::Unlocked && !self.unlock_open && now - a.since >= UNLOCK_STAGE {
                // Tahap kedua animasi unlock: gembok terbuka.
                self.unlock_open = true;
                self.dirty = true;
            }
        }
        self.next_notification(now);
        self.show_pending_update(now);
        self.retain_notification_icons();
        self.recompute(now);
        effects
    }

    /// Waktu terdekat (jam aplikasi) saat `tick` perlu dipanggil lagi.
    pub fn next_deadline(&self, now: f64) -> Option<f64> {
        let mut d: Option<f64> = None;
        let mut add = |t: f64| d = Some(d.map_or(t, |x: f64| x.min(t)));
        if let Some((t, _)) = &self.timer {
            match self.ringing_since {
                Some(since) => {
                    add(self.last_ring + RING_REPEAT);
                    add(since + RING_TIMEOUT);
                }
                None if t.is_running() => {
                    if let Some(end) = t.ends_at() {
                        add(end);
                    }
                    let r = t.remaining(now) * 4.0;
                    add(now + ((r - r.floor()) / 4.0).max(0.005));
                }
                None => {}
            }
        }
        for (_, until) in &self.hidden {
            if let Hidden::Until(t) = until {
                add(*t);
            }
        }
        for e in &self.externals {
            add(e.updated + e.ttl);
            if let Some(t) = e.ending_at {
                add(t);
            }
        }
        if let Some(a) = &self.alert {
            add(a.until);
            if a.kind == AlertKind::Unlocked && !self.unlock_open {
                add(a.since + UNLOCK_STAGE);
            }
        }
        if let Some(t) = self.collapse_at {
            add(t);
        }
        if let Some(t) = self.peek_until {
            add(t);
        }
        if let Some((t, _)) = self.swap {
            add(t);
        }
        if let Some(t) = self.send_deadline(now) {
            add(t);
        }
        if let Some(t) = self.absorb {
            add(if now < t { t } else { t + ABSORB_SWELL });
        }
        if let Some((_, t)) = self.seek {
            add(t);
        }
        if let Some(p) = &self.press
            && !p.long_fired
            && self.scrub.is_none()
        {
            add(p.at + LONG_PRESS);
        }
        if let Some(t) = self.media_gone_since {
            add(t + MEDIA_GONE_GRACE);
        }
        if let (Some(t), Some(m)) = (self.media_idle_since, &self.media)
            && !m.is_playing()
            && now - t < self.config.media.linger
        {
            add(t + self.config.media.linger);
        }
        if let Some((sw, _)) = &self.stopwatch
            && sw.is_running()
        {
            add(now + (1.0 - sw.elapsed(now).fract()).max(0.01));
        }
        d
    }

    // ---------------------------------------------------------------- frame

    pub fn needs_frame(&self, now: f64) -> bool {
        self.dirty || self.is_animating(now)
    }

    pub fn is_animating(&self, now: f64) -> bool {
        self.shape.is_animating(now) || self.scene.is_animating(now)
    }

    /// Konten yang butuh frame penuh terus-menerus (≈60 fps): marquee & progress saat media
    /// expanded, stopwatch expanded yang berjalan. Bar visualizer TIDAK termasuk (lihat
    /// `bars_live`): bar dianimasikan DWM tanpa frame penuh.
    pub fn live_frames(&self) -> bool {
        match self.presentation {
            Presentation::Expanded(ActivityKind::Media) => true,
            Presentation::Expanded(ActivityKind::Stopwatch) => {
                self.stopwatch.as_ref().is_some_and(|(s, _)| s.is_running())
            }
            Presentation::Hidden | Presentation::Tucked | Presentation::Alert(_) => false,
            p if p.shows(ActivityKind::Send) => self.send_live(),
            _ => false,
        }
    }

    /// Bar visualizer terlihat dan musik diputar → level audio perlu dikirim terus.
    pub fn bars_live(&self) -> bool {
        if !self.config.media.visualizer {
            return false;
        }
        matches!(
            self.presentation,
            Presentation::Compact(ActivityKind::Media)
                | Presentation::Split {
                    primary: ActivityKind::Media,
                    ..
                }
                | Presentation::Expanded(ActivityKind::Media)
        ) && self.media.as_ref().is_some_and(|m| m.is_playing())
    }

    /// Capture audio hanya saat bar visualizer terlihat dan musik diputar.
    pub fn audio_wanted(&self) -> bool {
        self.bars_live()
    }

    /// Semua gambar yang mungkin digambar: album art, ikon notifikasi, thumbnail shelf.
    pub fn images(&self) -> Vec<&Artwork> {
        let mut list: Vec<&Artwork> = self
            .media
            .as_ref()
            .and_then(|m| m.artwork.as_ref())
            .into_iter()
            .collect();
        list.extend(self.notification_icons.values());
        list.extend(self.shelf.iter().filter_map(|f| f.icon.as_ref()));
        list.extend(self.send_code.as_ref());
        list.extend(self.externals.iter().flat_map(|e| e.images.iter()));
        if self
            .alert
            .as_ref()
            .is_some_and(|a| matches!(a.kind, AlertKind::Custom { .. }))
        {
            list.extend(self.alert_images.iter());
        }
        list
    }

    /// Buang ikon notifikasi yang tidak lagi dipakai banner tampil/antre.
    fn retain_notification_icons(&mut self) {
        if self.notification_icons.is_empty() {
            return;
        }
        let icon_of = |k: &AlertKind| match k {
            AlertKind::Notification { icon, .. } => *icon,
            _ => None,
        };
        let mut used: Vec<u64> = self
            .notification_queue
            .iter()
            .filter_map(|(k, _)| icon_of(k))
            .collect();
        used.extend(self.alert.as_ref().and_then(|a| icon_of(&a.kind)));
        self.notification_icons.retain(|id, _| used.contains(id));
    }

    pub fn hovered(&self) -> Option<Key> {
        self.hovered
    }

    pub fn pressed_key(&self) -> Option<Key> {
        self.press.as_ref().and_then(|p| p.key)
    }

    pub fn scrubbing(&self) -> bool {
        self.scrub.is_some()
    }

    /// Bangun ulang layout dan sinkronkan scene.
    pub fn update_scene(&mut self, now: f64, unix_now: f64) {
        let externals: Vec<ExternalView> = self.externals.iter().map(|e| e.view.clone()).collect();
        let shelf: Vec<ShelfFileView> = self
            .shelf
            .iter()
            .map(|f| ShelfFileView {
                id: f.id,
                name: f.name.clone(),
                has_icon: f.icon.is_some(),
            })
            .collect();
        let stopwatch = self.stopwatch.map(|(s, _)| StopwatchView {
            elapsed: s.elapsed(now),
            running: s.is_running(),
        });
        let send = self.send_view(now);
        let vm = ViewModel {
            media: self.media.as_ref(),
            now_unix: unix_now,
            scrub: self.scrub,
            stopwatch,
            timer: self.timer_view(now),
            shelf: (!self.shelf.is_empty() || self.drop_hover).then_some(shelf.as_slice()),
            privacy: self.privacy.strongest(),
            externals: &externals,
            hotspot: self
                .hotspot
                .filter(|_| self.config.hud.hotspot)
                .map(|(clients, _)| HotspotView { clients }),
            send: send.as_ref(),
            alert: self.alert.as_ref(),
            now,
        };
        // Saat ganti isi, tata letak memakai ukuran akhir (bukan ukuran diam sementara).
        let target = self.swap.map_or_else(|| self.shape.target(), |(_, t)| t);
        let mut layout = view::build(self.presentation, &target, &vm);
        if !self.config.media.visualizer {
            layout.retain(|n| n.key != Key::of("bars"));
        }
        let transition = Transition {
            area: target.area(),
            live: self.shape.live_area(now),
            morph: self.morph,
            appear_delay: self.appear_delay.take().unwrap_or(0.0),
            replace: std::mem::take(&mut self.replace_content),
        };
        self.scene.sync(layout, transition, now, &self.motion);
    }

    pub fn geometry(&self, now: f64) -> ShapeGeometry {
        self.shape.geometry(now)
    }

    /// Warna garis tipis: warna titik privasi bila kamera, mikrofon, atau perekam layar dipakai.
    pub fn line_color(&self) -> Color {
        self.privacy
            .strongest()
            .filter(|_| self.config.privacy.indicator)
            .map_or(Color::LINE, view::privacy_color)
    }

    /// Node yang digambar: isi yang muncul/keluar menempel ke tepi bentuk yang sedang bergerak.
    pub fn placed(&self, now: f64) -> Vec<Placed<'_>> {
        self.scene.placed_in(now, &self.shape.live_area(now))
    }

    pub fn fully_hidden(&self, now: f64) -> bool {
        self.shape.fully_hidden(now)
    }

    /// Bentuk yang terlihat sudah sampai (sisa getaran pegas tinggal beberapa piksel).
    fn shape_arrived(&self, now: f64) -> bool {
        let b = self.shape.geometry(now).bounds();
        let t = self.shape.target().bounds().inflate(4.0);
        self.swap.is_none() && b.x >= t.x && b.y >= t.y && b.right() <= t.right() && b.bottom() <= t.bottom()
    }

    /// Selama transisi: gabungan bentuk awal & akhir.
    fn hit_transition(&self, now: f64) -> Option<Rect> {
        self.hit_transition
            .filter(|_| self.shape.is_animating(now) && !self.shape_arrived(now))
    }

    fn hit_bounds(&self, now: f64) -> Rect {
        self.hit_transition(now)
            .unwrap_or_else(|| self.shape.target().bounds())
    }

    /// Area klik: bentuk akhir; selama transisi, gabungan bentuk awal & akhir (jendela hit
    /// tidak terlihat, jadi tidak perlu dipindah tiap frame). Tersembunyi: hanya sensor tepi atas,
    /// sejak saat itu juga.
    pub fn hit_shape(&mut self, now: f64) -> HitShape {
        if self.click_through() {
            self.hit_transition = None;
            return HitShape {
                pill: Rect::new((CANVAS_W - EDGE_W) / 2.0, self.screen_top(), EDGE_W, LINE_H),
                radius: 0.0,
                bubble: None,
                to_edge: true,
                sensor: true,
            };
        }
        let to_edge = self.reaches_edge();
        if let Some(r) = self.hit_transition(now) {
            return HitShape {
                pill: r,
                radius: (r.h / 2.0).min(17.0),
                bubble: None,
                to_edge,
                sensor: false,
            };
        }
        self.hit_transition = None;
        let t = self.shape.target();
        HitShape {
            pill: t.pill_rect(),
            radius: (t.h / 2.0).min(t.w / 2.0).min(42.0),
            bubble: t.bubble_rect(),
            to_edge,
            sensor: false,
        }
    }

    pub fn after_frame(&mut self, now: f64) {
        self.scene.collect(now);
        self.shape.settle(now);
        self.dirty = false;
        if self.send.is_none() && !self.is_animating(now) {
            self.send_code = None;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    pub(super) fn media(status: PlaybackStatus) -> MediaSnapshot {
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
            position: 10.0,
            duration: 200.0,
            position_unix: 0.0,
            rate: 1.0,
            artwork: None,
        }
    }

    #[test]
    fn playing_media_shows_compact_then_click_expands() {
        let mut app = App::new(Motion::default());
        app.on_media(Some(media(PlaybackStatus::Playing)), 0.0);
        assert_eq!(app.presentation(), Presentation::Compact(ActivityKind::Media));
        app.update_scene(0.0, 0.0);
        app.after_frame(5.0);
        // Klik di tengah pil (bukan tombol) → expand.
        let r = ShapeTarget::for_presentation(app.presentation()).pill_rect();
        app.on_down(Button::Left, r.center_x(), r.center_y(), 5.0);
        app.on_up(Button::Left, r.center_x(), r.center_y(), 5.05, 0.0);
        assert_eq!(app.presentation(), Presentation::Expanded(ActivityKind::Media));
    }

    #[test]
    fn paused_media_lingers_then_hides() {
        let mut app = App::new(Motion::default());
        app.on_media(Some(media(PlaybackStatus::Paused)), 0.0);
        assert_eq!(app.presentation(), Presentation::Compact(ActivityKind::Media));
        assert_eq!(app.next_deadline(1.0), Some(app.config.media.linger));
        app.tick(app.config.media.linger + 0.1);
        assert_eq!(app.presentation(), Presentation::Idle);
    }

    #[test]
    fn media_switch_is_respected_for_every_song() {
        let with = |enabled: bool| {
            let mut c = Config::default();
            c.media.enabled = enabled;
            c
        };
        let playing = |title: &str| {
            let mut m = media(PlaybackStatus::Playing);
            m.title = title.into();
            Some(m)
        };
        // Dimatikan sejak island mulai: lagu tidak pernah tampil, juga setelah ganti lagu.
        let mut app = App::new(Motion::default());
        app.apply_config(with(false), 0.0);
        app.on_media(playing("Satu"), 1.0);
        assert_eq!(app.presentation(), Presentation::Idle);
        app.on_media(playing("Dua"), 2.0);
        assert_eq!(app.presentation(), Presentation::Idle);
        assert!(app.menu_items().iter().all(|i| i.id != MENU_TOGGLE));
        // Dinyalakan → lagu yang sedang diputar langsung tampil.
        app.apply_config(with(true), 3.0);
        assert_eq!(app.presentation(), Presentation::Compact(ActivityKind::Media));
        assert_eq!(app.media.as_ref().map(|m| m.title.as_str()), Some("Dua"));
        // Dimatikan saat memutar, lalu pengaturan lain berubah: tetap diam, dan tetap diingat.
        app.apply_config(with(false), 4.0);
        app.apply_config(with(false), 5.0);
        assert_eq!(app.presentation(), Presentation::Idle);
        app.apply_config(with(true), 6.0);
        assert_eq!(app.presentation(), Presentation::Compact(ActivityKind::Media));
        // Lagu berhenti selama dimatikan → tidak ada yang tampil saat dinyalakan.
        app.apply_config(with(false), 7.0);
        app.on_media(None, 8.0);
        app.apply_config(with(true), 9.0);
        assert_eq!(app.presentation(), Presentation::Idle);
    }

    #[test]
    fn restart_keeps_the_order_of_timer_and_stopwatch() {
        for timer_first in [true, false] {
            let mut app = App::new(Motion::default());
            if timer_first {
                app.start_timer(300.0, 0.0);
                app.start_stopwatch(5.0);
            } else {
                app.start_stopwatch(0.0);
                app.start_timer(300.0, 5.0);
            }
            let before = app.presentation();
            assert!(matches!(before, Presentation::Split { .. }));
            let mut back = App::new(Motion::default());
            back.restore(app.saved_state(20.0), 3.0, 0.5);
            assert_eq!(back.presentation(), before, "timer dulu: {timer_first}");
        }
    }

    #[test]
    fn media_gone_waits_for_grace_period() {
        let mut app = App::new(Motion::default());
        app.on_media(Some(media(PlaybackStatus::Playing)), 0.0);
        app.on_media(None, 1.0);
        app.tick(1.5);
        assert_eq!(app.presentation(), Presentation::Compact(ActivityKind::Media));
        app.tick(1.0 + MEDIA_GONE_GRACE + 0.01);
        assert_eq!(app.presentation(), Presentation::Idle);
    }

    #[test]
    fn stopwatch_with_media_splits_and_leave_collapses() {
        let mut app = App::new(Motion::default());
        app.on_media(Some(media(PlaybackStatus::Playing)), 0.0);
        app.start_stopwatch(1.0);
        assert!(matches!(app.presentation(), Presentation::Split { .. }));
        app.set_expanded(Some(ActivityKind::Stopwatch), 2.0);
        assert_eq!(
            app.presentation(),
            Presentation::Expanded(ActivityKind::Stopwatch)
        );
        app.on_leave(3.0);
        app.tick(3.0 + app.config.island.auto_collapse + 0.01);
        assert!(matches!(app.presentation(), Presentation::Split { .. }));
    }

    #[test]
    fn fullscreen_hides_island() {
        let mut app = App::new(Motion::default());
        app.on_media(Some(media(PlaybackStatus::Playing)), 0.0);
        app.set_fullscreen(true, 1.0);
        assert_eq!(app.presentation(), Presentation::Hidden);
        assert!(!app.audio_wanted());
        app.set_fullscreen(false, 2.0);
        assert_eq!(app.presentation(), Presentation::Compact(ActivityKind::Media));
    }

    #[test]
    fn toggle_is_optimistic() {
        let mut app = App::new(Motion::default());
        app.on_media(Some(media(PlaybackStatus::Playing)), 0.0);
        let effects = app.on_up(Button::Middle, 0.0, 0.0, 1.0, 100.0);
        assert_eq!(effects, vec![Effect::Media(MediaCommand::TogglePlayPause)]);
        assert!(!app.media.as_ref().unwrap().is_playing());
    }
}

#[cfg(test)]
mod demo_sequence {
    use super::*;
    use crate::demo::{self, SCRIPT};

    /// Jalankan seluruh skenario; kembalikan log (waktu, presentasi, alert).
    fn run_all() -> Vec<(f64, Presentation, Option<String>)> {
        let mut app = App::new(Motion::default());
        let (mut track, mut log, mut t, mut step) = (1, Vec::new(), 0.0, 0);
        while let Some(&(at, s)) = SCRIPT.get(step) {
            while t >= at && step < SCRIPT.len() {
                let s = SCRIPT[step].1;
                step += 1;
                if !demo::apply(s, &mut app, t, 1000.0 + t, &mut track, &mut 0.0) {
                    return log;
                }
                if step < SCRIPT.len() && t < SCRIPT[step].0 {
                    break;
                }
            }
            let _ = s;
            app.tick(t);
            app.update_scene(t, 1000.0 + t);
            app.after_frame(t);
            let alert = app
                .alert
                .as_ref()
                .map(|a| format!("{:?}", a.kind).chars().take(40).collect());
            if log
                .last()
                .map(|(_, p, a): &(f64, Presentation, Option<String>)| (*p, a.clone()))
                != Some((app.presentation(), alert.clone()))
            {
                log.push((t, app.presentation(), alert));
            }
            t += 1.0 / 60.0;
        }
        log
    }

    #[test]
    fn demo_full_script() {
        let log = run_all();
        for (t, p, a) in &log {
            println!("{t:6.2} {p:?} {a:?}");
        }
    }

    #[test]
    fn demo_script_presentations() {
        let mut app = App::new(Motion::default());
        let mut track = 1;
        let mut log = Vec::new();
        let mut t = 0.0;
        let mut step = 0;
        while t < 11.5 {
            while let Some(&(at, s)) = SCRIPT.get(step) {
                if t < at {
                    break;
                }
                step += 1;
                demo::apply(s, &mut app, t, 1000.0 + t, &mut track, &mut 0.0);
            }
            app.tick(t);
            app.update_scene(t, 1000.0 + t);
            app.after_frame(t);
            if log.last().map(|(_, p)| *p) != Some(app.presentation()) {
                log.push((t, app.presentation()));
            }
            t += 1.0 / 144.0;
        }
        for (t, p) in &log {
            println!("{t:6.2} {p:?}");
        }
        assert!(
            log.iter()
                .any(|(_, p)| *p == Presentation::Expanded(ActivityKind::Stopwatch))
        );
    }
}

#[cfg(test)]
mod hud_tests {
    use super::*;
    use island_core::AlertSize;

    fn power(ac: bool, percent: u8, saver: bool) -> PowerStatus {
        PowerStatus {
            battery: true,
            ac,
            percent: Some(percent),
            saver,
        }
    }

    #[test]
    fn first_power_sample_is_only_a_baseline() {
        let mut app = App::new(Motion::default());
        app.on_power(power(true, 80, false), 0.0);
        assert_eq!(app.presentation(), Presentation::Idle);
        app.on_power(power(false, 80, false), 1.0);
        assert_eq!(app.presentation(), Presentation::Alert(AlertSize::Large));
        assert_eq!(
            app.alert.as_ref().unwrap().kind,
            AlertKind::Power {
                charging: false,
                percent: Some(80)
            }
        );
    }

    #[test]
    fn low_battery_only_when_crossing_threshold() {
        let mut app = App::new(Motion::default());
        app.on_power(power(false, 22, false), 0.0);
        app.on_power(power(false, 21, false), 1.0);
        assert!(app.alert.is_none());
        app.on_power(power(false, 20, false), 2.0);
        assert_eq!(
            app.alert.as_ref().unwrap().kind,
            AlertKind::LowBattery { percent: 20 }
        );
    }

    #[test]
    fn alert_expires_and_returns_to_previous_presentation() {
        let mut app = App::new(Motion::default());
        app.start_stopwatch(0.0);
        assert_eq!(app.presentation(), Presentation::Compact(ActivityKind::Stopwatch));
        app.show_alert(
            AlertKind::Volume {
                level: 0.4,
                muted: false,
            },
            1.0,
        );
        assert_eq!(app.presentation(), Presentation::Alert(AlertSize::Large));
        // Perubahan volume beruntun memperpanjang alert yang sama.
        app.show_alert(
            AlertKind::Volume {
                level: 0.5,
                muted: false,
            },
            2.0,
        );
        app.tick(3.0);
        assert!(app.alert.is_some());
        app.tick(3.7);
        assert_eq!(app.presentation(), Presentation::Compact(ActivityKind::Stopwatch));
    }

    #[test]
    fn alert_never_interrupts_expanded_or_fullscreen() {
        let mut app = App::new(Motion::default());
        app.start_stopwatch(0.0);
        app.set_expanded(Some(ActivityKind::Stopwatch), 0.5);
        app.show_alert(AlertKind::Mic { muted: true }, 1.0);
        assert_eq!(
            app.presentation(),
            Presentation::Expanded(ActivityKind::Stopwatch)
        );
        app.set_expanded(None, 2.0);
        app.set_fullscreen(true, 2.0);
        app.show_alert(AlertKind::Mic { muted: true }, 3.0);
        assert_eq!(app.presentation(), Presentation::Hidden);
    }

    #[test]
    fn wheel_maps_to_volume_steps() {
        let mut app = App::new(Motion::default());
        assert_eq!(app.on_wheel(120, 0.0), vec![Effect::Volume(VOLUME_STEP)]);
        assert_eq!(app.on_wheel(-240, 0.0), vec![Effect::Volume(-2.0 * VOLUME_STEP)]);
    }
}

#[cfg(test)]
mod multi_tests {
    use super::*;

    fn media() -> MediaSnapshot {
        MediaSnapshot {
            app_id: "Spotify.exe".into(),
            app_name: "Spotify".into(),
            title: "Lagu".into(),
            artist: "Artis".into(),
            album: String::new(),
            status: PlaybackStatus::Playing,
            can_toggle: true,
            can_next: true,
            can_previous: true,
            can_seek: true,
            position: 10.0,
            duration: 200.0,
            position_unix: 0.0,
            rate: 1.0,
            artwork: None,
        }
    }

    fn split(primary: ActivityKind, secondary: ActivityKind) -> Presentation {
        Presentation::Split { primary, secondary }
    }

    #[test]
    fn three_activities_queue_and_promote() {
        let mut app = App::new(Motion::default());
        app.on_media(Some(media()), 0.0);
        app.start_timer(60.0, 1.0);
        app.start_stopwatch(2.0);
        assert_eq!(
            app.presentation(),
            split(ActivityKind::Media, ActivityKind::Timer)
        );
        app.cancel_timer(3.0);
        assert_eq!(
            app.presentation(),
            split(ActivityKind::Media, ActivityKind::Stopwatch)
        );
    }

    #[test]
    fn ringing_timer_takes_over_and_plays_sound_until_stopped() {
        let mut app = App::new(Motion::default());
        app.on_media(Some(media()), 0.0);
        app.start_stopwatch(0.5);
        app.start_timer(5.0, 1.0);
        let effects = app.tick(6.0);
        assert_eq!(effects, vec![Effect::Sound(Sound::TimerDone)]);
        assert_eq!(app.presentation(), Presentation::Expanded(ActivityKind::Timer));
        // Kursor keluar tidak menutup alarm.
        app.on_leave(6.5);
        assert!(app.tick(7.0).is_empty(), "belum waktunya bunyi ulang");
        assert_eq!(app.presentation(), Presentation::Expanded(ActivityKind::Timer));
        // Suara diulang tiap RING_REPEAT detik.
        assert_eq!(app.tick(8.6), vec![Effect::Sound(Sound::TimerDone)]);
        assert_eq!(app.presentation(), Presentation::Expanded(ActivityKind::Timer));
        app.cancel_timer(10.0);
        assert_eq!(
            app.presentation(),
            split(ActivityKind::Media, ActivityKind::Stopwatch)
        );
    }

    #[test]
    fn ringing_stops_by_itself_after_timeout() {
        let mut app = App::new(Motion::default());
        app.start_timer(1.0, 0.0);
        app.tick(1.0);
        app.tick(1.0 + RING_TIMEOUT + 0.1);
        assert_eq!(app.presentation(), Presentation::Idle);
    }

    #[test]
    fn swipe_hides_primary_until_media_changes() {
        let mut app = App::new(Motion::default());
        app.on_media(Some(media()), 0.0);
        app.start_stopwatch(1.0);
        app.update_scene(1.0, 0.0);
        app.after_frame(5.0);
        let (x, y) = app.pill_center();
        app.on_down(Button::Left, x, y, 5.0);
        assert!(app.on_move(x + 20.0, y, 5.05).is_empty());
        assert!(app.geometry(5.05).shift_x > 1.0, "mengikuti kursor");
        assert!(app.on_up(Button::Left, x + 60.0, y, 5.1, 0.0).is_empty());
        assert_eq!(app.presentation(), Presentation::Compact(ActivityKind::Stopwatch));
        // Lagu berganti → media muncul lagi.
        let mut next = media();
        next.title = "Lagu lain".into();
        app.on_media(Some(next), 6.0);
        app.tick(6.0);
        assert_eq!(
            app.presentation(),
            split(ActivityKind::Media, ActivityKind::Stopwatch)
        );
    }

    #[test]
    fn short_drag_is_not_a_swipe() {
        let mut app = App::new(Motion::default());
        app.on_media(Some(media()), 0.0);
        app.update_scene(0.0, 0.0);
        app.after_frame(5.0);
        let (x, y) = app.pill_center();
        app.on_down(Button::Left, x, y, 5.0);
        app.on_move(x + 20.0, y, 5.05);
        app.on_up(Button::Left, x + 20.0, y, 5.1, 0.0);
        assert_eq!(app.presentation(), Presentation::Compact(ActivityKind::Media));
    }

    #[test]
    fn alert_over_split_returns_to_split() {
        let mut app = App::new(Motion::default());
        app.on_media(Some(media()), 0.0);
        app.start_timer(600.0, 0.5);
        app.show_alert(
            AlertKind::Volume {
                level: 0.3,
                muted: false,
            },
            1.0,
        );
        assert!(matches!(app.presentation(), Presentation::Alert(_)));
        app.tick(3.0);
        assert_eq!(
            app.presentation(),
            split(ActivityKind::Media, ActivityKind::Timer)
        );
    }
}

#[cfg(test)]
mod drag_tests {
    use super::*;

    #[test]
    fn drag_offset_returns_to_center_after_release() {
        let mut app = App::new(Motion::default());
        app.start_stopwatch(0.0);
        app.start_timer(600.0, 0.1);
        app.update_scene(0.2, 0.0);
        app.after_frame(5.0);
        let center = app.geometry(5.0).cx;
        let (x, y) = app.pill_center();
        app.on_down(Button::Left, x, y, 5.0);
        app.on_move(x + 30.0, y, 5.05);
        let during = app.geometry(5.06).cx;
        assert!(during > center + 10.0, "pil ikut seretan: {during} vs {center}");
        app.on_up(Button::Left, x + 68.0, y, 5.1, 0.0);
        for i in 0..400 {
            let t = 5.1 + i as f64 / 144.0;
            app.tick(t);
            app.update_scene(t, 0.0);
            app.after_frame(t);
        }
        let g = app.geometry(9.0);
        let target = ShapeTarget::for_presentation(app.presentation())
            .pill_rect()
            .center_x();
        assert!(g.shift_x.abs() < 0.05, "shift_x tersisa {}", g.shift_x);
        assert!((g.cx - target).abs() < 0.1, "cx {} target {}", g.cx, target);
    }
}

#[cfg(test)]
mod phase5_tests {
    use super::*;
    use island_core::AlertSize;
    use island_providers::notifications::NotificationEvent;

    fn notif(id: u32, call: bool) -> NotificationEvent {
        NotificationEvent {
            id,
            app_id: "WhatsApp".into(),
            app_name: "WhatsApp".into(),
            title: format!("Pesan {id}"),
            body: "Halo".into(),
            icon: None,
            is_call: call,
        }
    }

    fn banner_id(app: &App) -> Option<u32> {
        match app.alert.as_ref().map(|a| &a.kind) {
            Some(AlertKind::Notification { id, .. }) => Some(*id),
            _ => None,
        }
    }

    fn file(name: &str) -> ShelfFile {
        let path = PathBuf::from(format!("C:\\tmp\\{name}"));
        ShelfFile {
            id: island_providers::files::file_id(&path),
            name: name.into(),
            path,
            icon: None,
        }
    }

    #[test]
    fn notifications_queue_and_calls_jump_ahead() {
        let mut app = App::new(Motion::default());
        app.on_notification(notif(1, false), 0.0);
        assert_eq!(app.presentation(), Presentation::Alert(AlertSize::Banner));
        app.on_notification(notif(2, false), 0.5);
        assert_eq!(banner_id(&app), Some(1), "banner tampil tidak disela");
        // Panggilan menyela; banner 1 kembali ke depan antrean.
        app.on_notification(notif(3, true), 1.0);
        assert_eq!(banner_id(&app), Some(3));
        app.tick(1.0 + 15.1);
        assert_eq!(banner_id(&app), Some(1));
        app.tick(16.1 + 5.1);
        assert_eq!(banner_id(&app), Some(2));
        app.tick(21.2 + 5.1);
        assert_eq!(banner_id(&app), None);
    }

    #[test]
    fn hover_keeps_banner_and_click_opens_app() {
        let mut app = App::new(Motion::default());
        app.on_notification(notif(1, false), 0.0);
        let (x, y) = app.pill_center();
        app.on_move(x, y, 0.5);
        app.tick(6.0);
        assert_eq!(banner_id(&app), Some(1), "kursor di atas banner → tetap");
        app.update_scene(1.0, 0.0);
        app.update_scene(6.0, 0.0);
        app.on_down(Button::Left, x, y, 6.0);
        let effects = app.on_up(Button::Left, x, y, 6.05, 0.0);
        assert!(
            effects.contains(&Effect::OpenSource("WhatsApp".into())),
            "{effects:?}"
        );
        assert_eq!(banner_id(&app), None);
    }

    #[test]
    fn focus_silences_banners_but_not_calls() {
        let mut app = App::new(Motion::default());
        app.on_focus(false, 0.0);
        assert!(app.alert.is_none(), "status awal hanya acuan");
        app.on_focus(true, 1.0);
        assert_eq!(
            app.alert.as_ref().unwrap().kind,
            AlertKind::Focus { active: true }
        );
        app.tick(10.0);
        app.on_notification(notif(1, false), 10.0);
        assert_eq!(banner_id(&app), None);
        app.on_notification(notif(2, true), 11.0);
        assert_eq!(banner_id(&app), Some(2));
        app.config.notifications.enabled = false;
        app.on_notification(notif(4, true), 30.0);
        assert!(app.notification_queue.is_empty());
    }

    #[test]
    fn privacy_indicator_widens_pill_and_alerts_once() {
        let mut app = App::new(Motion::default());
        let idle_w = app.shape.target().w;
        app.on_privacy(PrivacyState::default(), 0.0);
        let mut s = PrivacyState::default();
        s.microphone.push("Zoom".into());
        app.on_privacy(s.clone(), 1.0);
        assert_eq!(
            app.alert.as_ref().unwrap().kind,
            AlertKind::Privacy {
                kind: PrivacyKind::Microphone,
                app: "Zoom".into()
            }
        );
        app.tick(10.0);
        assert!(app.shape.target().indicator);
        assert_eq!(app.shape.target().w, idle_w + island_core::shape::INDICATOR_W);
        app.on_privacy(s, 11.0);
        assert!(app.alert.is_none(), "status sama → tanpa alert baru");
        app.on_privacy(PrivacyState::default(), 12.0);
        assert!(!app.shape.target().indicator);
    }

    #[test]
    fn shelf_drop_flow_and_drag_out() {
        let mut app = App::new(Motion::default());
        app.set_drop_hover(true, 0.0);
        assert_eq!(app.presentation(), Presentation::Expanded(ActivityKind::Shelf));
        app.set_drop_hover(false, 0.5);
        assert_eq!(app.presentation(), Presentation::Idle, "batal → kembali idle");
        app.set_drop_hover(true, 1.0);
        app.add_files(vec![file("a.pdf"), file("b.png"), file("a.pdf")], 1.2);
        assert_eq!(app.shelf.len(), 2, "duplikat diabaikan");
        assert_eq!(app.presentation(), Presentation::Expanded(ActivityKind::Shelf));
        app.tick(1.2 + SHELF_PEEK + 0.01);
        assert_eq!(app.presentation(), Presentation::Compact(ActivityKind::Shelf));
        // Buka lagi, tekan ubin pertama lalu seret → drag keluar.
        app.set_expanded(Some(ActivityKind::Shelf), 5.0);
        app.update_scene(5.0, 0.0);
        let tile = app
            .scene
            .placed(6.0)
            .iter()
            .find(|p| p.node.action == Some(Action::ShelfFile(0)))
            .map(|p| p.node.frame)
            .expect("ubin file");
        let (x, y) = (tile.center_x(), tile.center_y());
        app.on_down(Button::Left, x, y, 6.0);
        let effects = app.on_move(x + 20.0, y + 10.0, 6.05);
        assert_eq!(
            effects,
            vec![Effect::DragOut(vec![PathBuf::from("C:\\tmp\\a.pdf")])]
        );
        app.clear_shelf(7.0);
        assert_eq!(app.presentation(), Presentation::Idle);
    }

    #[test]
    fn timer_wheel_and_persistence() {
        let mut app = App::new(Motion::default());
        app.start_timer(300.0, 0.0);
        assert!(app.take_state_changed());
        assert_eq!(
            app.on_wheel(240, 10.0),
            Vec::new(),
            "roda di atas timer bukan volume"
        );
        let saved = app.saved_state(10.0);
        let (d, r, running) = saved.timer.unwrap();
        assert!((r - 410.0).abs() < 1e-6 && running && d == 420.0, "{saved:?}");
        app.start_stopwatch(10.0);
        let saved = app.saved_state(20.0);

        // Island ditutup 100 dtk lalu dibuka lagi.
        let mut back = App::new(Motion::default());
        back.restore(saved, 100.0, 0.0);
        let (t, _) = back.timer.unwrap();
        assert!((t.remaining(0.0) - 300.0).abs() < 1e-6);
        assert!((back.stopwatch.unwrap().0.elapsed(0.0) - 110.0).abs() < 1e-6);
        assert_eq!(back.last_timer, 420.0);

        // Timer yang lama habis dibuang; yang baru habis langsung berdering.
        let mut late = App::new(Motion::default());
        late.restore(
            SavedState {
                timer: Some((60.0, 5.0, true)),
                ..saved
            },
            3600.0,
            0.0,
        );
        assert!(late.timer.is_none());
        let mut ring = App::new(Motion::default());
        ring.restore(
            SavedState {
                timer: Some((60.0, 5.0, true)),
                stopwatch: None,
                ..saved
            },
            10.0,
            0.0,
        );
        let effects = ring.tick(0.01);
        assert!(effects.contains(&Effect::Sound(Sound::TimerDone)));
    }
}

#[cfg(test)]
mod phase6_tests {
    use super::*;
    use island_config::ClickAction;
    use island_core::i18n::{self, Lang};
    use island_providers::notifications::NotificationEvent;

    fn playing() -> MediaSnapshot {
        MediaSnapshot {
            status: PlaybackStatus::Playing,
            ..tests::media(PlaybackStatus::Playing)
        }
    }

    fn with(f: impl FnOnce(&mut Config)) -> App {
        let mut app = App::new(Motion::default());
        let mut c = Config::default();
        f(&mut c);
        app.apply_config(c, 0.0);
        app
    }

    fn notif(app_name: &str) -> NotificationEvent {
        NotificationEvent {
            id: 1,
            app_id: app_name.into(),
            app_name: app_name.into(),
            title: "Rahasia".into(),
            body: "Isi pesan".into(),
            icon: None,
            is_call: false,
        }
    }

    #[test]
    fn hud_toggles_filter_alerts() {
        let mut app = with(|c| c.hud.volume = false);
        app.on_system(
            SystemEvent::Volume {
                level: 0.5,
                muted: false,
            },
            1.0,
        );
        assert!(app.alert.is_none());
        app.on_system(SystemEvent::Mic { muted: true }, 1.0);
        assert!(app.alert.is_some(), "HUD lain tetap tampil");
    }

    #[test]
    fn notification_filters_and_hidden_content() {
        let mut app = with(|c| c.notifications.muted_apps = vec!["Teams".into()]);
        app.on_notification(notif("teams"), 1.0);
        assert!(app.alert.is_none(), "app dibisukan");
        let mut app = with(|c| {
            c.notifications.show_content = false;
            c.notifications.duration = 9.0;
        });
        app.on_notification(notif("WhatsApp"), 1.0);
        let a = app.alert.as_ref().unwrap();
        match &a.kind {
            AlertKind::Notification { title, body, .. } => {
                assert_eq!(title, i18n::s().new_notification);
                assert!(body.is_empty());
            }
            other => panic!("{other:?}"),
        }
        assert!((a.until - a.since - 9.0).abs() < 1e-9, "durasi dari config");
        // Panggilan dimatikan → diperlakukan sebagai notifikasi biasa.
        let mut app = with(|c| c.notifications.calls = false);
        let mut call = notif("WhatsApp");
        call.is_call = true;
        app.on_notification(call, 1.0);
        assert!(matches!(
            app.alert.as_ref().unwrap().kind,
            AlertKind::Notification { call: false, .. }
        ));
    }

    #[test]
    fn open_app_click_mode() {
        let mut app = with(|c| c.island.click = ClickAction::OpenApp);
        app.on_media(Some(playing()), 0.0);
        app.update_scene(0.0, 0.0);
        app.update_scene(1.0, 0.0);
        let (x, y) = app.pill_center();
        // Klik di tengah (di antara art & bar): bukan tombol → buka app.
        app.on_down(Button::Left, x, y, 1.0);
        let effects = app.on_up(Button::Left, x, y, 1.05, 0.0);
        assert!(
            effects.iter().any(|e| matches!(e, Effect::OpenSource(_))),
            "{effects:?}"
        );
        assert_eq!(app.presentation(), Presentation::Compact(ActivityKind::Media));
        // Tahan tetap membuka island.
        app.on_down(Button::Left, x, y, 2.0);
        app.tick(2.0 + LONG_PRESS + 0.01);
        assert_eq!(app.presentation(), Presentation::Expanded(ActivityKind::Media));
    }

    #[test]
    fn scroll_swipe_visualizer_and_fullscreen_settings() {
        let mut app = with(|c| {
            c.island.scroll_volume = false;
            c.island.swipe_to_hide = false;
            c.media.visualizer = false;
            c.island.hide_in_fullscreen = false;
        });
        app.on_media(Some(playing()), 0.0);
        assert!(app.on_wheel(120, 0.5).is_empty());
        assert!(!app.bars_live() && !app.audio_wanted());
        app.update_scene(1.0, 0.0);
        assert!(app.placed(2.0).iter().all(|p| p.node.key != Key::of("bars")));
        let (x, y) = app.pill_center();
        app.on_down(Button::Left, x, y, 3.0);
        app.on_move(x + 60.0, y, 3.05);
        assert_eq!(app.geometry(3.05).shift_x, 0.0, "tidak bisa diseret");
        app.on_up(Button::Left, x + 60.0, y, 3.1, 0.0);
        app.set_fullscreen(true, 4.0);
        assert_ne!(
            app.presentation(),
            Presentation::Hidden,
            "fullscreen tidak menyembunyikan"
        );
        // Config diubah lagi → fullscreen yang tersimpan langsung berlaku.
        let c = Config::default();
        app.apply_config(c, 5.0);
        assert_eq!(app.presentation(), Presentation::Hidden);
    }

    #[test]
    fn menus_follow_language() {
        let mut app = App::new(Motion::default());
        assert!(app.tray_menu_items().iter().any(|i| i.id == MENU_RESTART));
        assert_eq!(app.on_menu(MENU_RESTART, 0.0, 0.0), vec![Effect::Restart]);

        std::thread::spawn(|| {
            i18n::set_lang(Lang::En);
            let app = App::new(Motion::default());
            let menu = app.tray_menu_items();
            assert!(menu.iter().any(|m| m.text == "Start with Windows"));
            let items = app.menu_items();
            assert!(
                items.iter().any(|m| m.text == "Timer 5 minutes\tCtrl+Alt+T"),
                "{items:?}"
            );
            assert!(items.iter().any(|m| m.text == "Quit\tCtrl+Alt+Q"));
        })
        .join()
        .unwrap();
    }

    #[test]
    fn menu_toggles_save_config_and_hotkeys_validate() {
        let mut app = App::new(Motion::default());
        let effects = app.on_menu(MENU_NOTIFICATIONS, 1.0, 0.0);
        assert!(!app.config.notifications.enabled);
        assert!(matches!(&effects[..], [Effect::SaveConfig(c)] if !c.notifications.enabled));
        let effects = app.on_menu(MENU_AUTOSTART, 1.0, 0.0);
        assert!(matches!(&effects[..], [Effect::SaveConfig(c)] if c.general.autostart));
        assert_eq!(app.on_menu(MENU_SETTINGS, 1.0, 0.0), vec![Effect::OpenSettings]);

        let app = with(|c| {
            c.hotkeys.debug = String::new();
            c.hotkeys.expand = "Ctrl+Foo".into();
            c.hotkeys.timer = "Ctrl+Alt+S".into();
        });
        let (list, problems) = app.hotkeys();
        assert_eq!(
            list.len(),
            3,
            "quit + stopwatch + hide (timer duplikat, expand tidak valid, debug mati)"
        );
        assert_eq!(problems.len(), 2);
        // Preset timer dari config → id menu.
        let mut app = with(|c| c.timer.presets = vec![2, 45]);
        app.on_menu(MENU_TIMER_PRESET + 1, 1.0, 0.0);
        assert_eq!(app.saved_state(1.0).timer.map(|t| t.0), Some(45.0 * 60.0));
    }
}

#[cfg(test)]
mod phase7_tests {
    use super::*;
    use island_core::view::SlotView;

    fn view(buttons: &[&str]) -> ExternalView {
        ExternalView {
            handle: 0,
            tint: island_core::Color::GREEN,
            compact_leading: SlotView {
                glyph: Some(view::Glyph::Tray),
                ..Default::default()
            },
            compact_trailing: SlotView {
                text: Some("10%".into()),
                ..Default::default()
            },
            minimal: SlotView::default(),
            leading: SlotView::default(),
            trailing: SlotView::default(),
            title: "Build".into(),
            subtitle: String::new(),
            bottom_text: String::new(),
            progress: Some(0.1),
            buttons: buttons.iter().map(|s| s.to_string()).collect(),
        }
    }

    fn start(app: &mut App, id: &str, priority: island_ipc::Priority, now: f64) -> Result<(), ApiError> {
        app.ipc_upsert(
            id.into(),
            view(&["Stop"]),
            vec!["stop".into()],
            priority,
            60.0,
            Vec::new(),
            now,
        )
    }

    #[test]
    fn upsert_update_end_and_limits() {
        let mut app = App::new(Motion::default());
        start(&mut app, "a", island_ipc::Priority::Normal, 0.0).unwrap();
        let kind = app.presentation();
        assert!(matches!(
            kind,
            Presentation::Compact(ActivityKind::External { buttons: true, .. })
        ));
        // Update dengan id sama → handle tetap, tanpa tombol → bentuk berubah.
        app.ipc_upsert(
            "a".into(),
            view(&[]),
            vec![],
            island_ipc::Priority::Normal,
            60.0,
            Vec::new(),
            1.0,
        )
        .unwrap();
        let Presentation::Compact(ActivityKind::External { handle, buttons }) = app.presentation() else {
            panic!()
        };
        assert!(!buttons);
        assert_eq!(handle, 1);
        for i in 1..MAX_ACTIVITIES {
            start(&mut app, &format!("x{i}"), island_ipc::Priority::Low, 2.0).unwrap();
        }
        assert_eq!(
            start(&mut app, "lebih", island_ipc::Priority::Low, 2.0)
                .unwrap_err()
                .code,
            ErrorCode::Limit
        );
        assert_eq!(
            app.ipc_end("hantu", 0.0, 3.0).unwrap_err().code,
            ErrorCode::NotFound
        );
        app.ipc_end("a", 1.5, 3.0).unwrap();
        assert_eq!(app.next_deadline(3.0).map(|d| d <= 4.5), Some(true));
        app.tick(4.6);
        assert!(app.externals.iter().all(|e| e.id != "a"));
        let events = app.take_ipc_events();
        assert!(events.contains(&IpcEvent::Ended {
            id: "a".into(),
            reason: "ended".into()
        }));
    }

    #[test]
    fn ttl_buttons_hide_and_disable_emit_events() {
        let mut app = App::new(Motion::default());
        start(&mut app, "b", island_ipc::Priority::High, 0.0).unwrap();
        app.set_expanded(app.expand_target(false, 0.1), 0.1);
        app.update_scene(0.1, 0.0);
        app.update_scene(1.0, 0.0);
        let button = app
            .placed(1.0)
            .iter()
            .find(|p| matches!(p.node.action, Some(Action::ExternalButton { .. })))
            .map(|p| p.node.frame)
            .expect("tombol");
        let (x, y) = (button.center_x(), button.center_y());
        app.on_down(Button::Left, x, y, 1.0);
        app.on_up(Button::Left, x, y, 1.05, 0.0);
        assert_eq!(
            app.take_ipc_events(),
            vec![IpcEvent::Action {
                id: "b".into(),
                button: "stop".into()
            }]
        );
        // Swipe/sembunyikan → event hidden.
        app.set_expanded(None, 2.0);
        app.hide_primary(2.0);
        assert_eq!(app.take_ipc_events(), vec![IpcEvent::Hidden { id: "b".into() }]);
        // TTL: tidak di-update 60 dtk → berakhir.
        app.tick(61.0);
        assert_eq!(
            app.take_ipc_events(),
            vec![IpcEvent::Ended {
                id: "b".into(),
                reason: "ttl".into()
            }]
        );
        // API dimatikan → aktivitas berakhir & permintaan ditolak.
        start(&mut app, "c", island_ipc::Priority::Normal, 70.0).unwrap();
        let mut c = app.config.clone();
        c.api.enabled = false;
        app.apply_config(c, 71.0);
        assert_eq!(
            app.take_ipc_events(),
            vec![IpcEvent::Ended {
                id: "c".into(),
                reason: "disabled".into()
            }]
        );
        assert_eq!(
            start(&mut app, "d", island_ipc::Priority::Normal, 72.0)
                .unwrap_err()
                .code,
            ErrorCode::Disabled
        );
    }

    #[test]
    fn api_alert_uses_requested_duration() {
        let mut app = App::new(Motion::default());
        let kind = AlertKind::Custom {
            title: "Halo".into(),
            text: String::new(),
            icon: None,
            image: None,
            tint: island_core::Color::WHITE,
        };
        app.ipc_alert(kind, 7.0, Vec::new(), 1.0).unwrap();
        let a = app.alert.as_ref().unwrap();
        assert!((a.until - 8.0).abs() < 1e-9);
    }
}

#[cfg(test)]
mod choreography_tests {
    use super::*;

    #[test]
    fn switching_content_goes_through_idle_like_iphone() {
        let mut app = App::new(Motion::default());
        app.on_media(Some(tests::media(PlaybackStatus::Playing)), 0.0);
        app.tick(2.0);
        assert_eq!(app.shape.target().w, 200.0, "compact musik iPhone ±200 pt");
        // Alert lain datang: mengecil ke ukuran diam dulu…
        app.show_alert(AlertKind::Mic { muted: true }, 2.0);
        assert_eq!(
            app.presentation(),
            Presentation::Alert(island_core::AlertSize::Medium)
        );
        assert_eq!(app.shape.target().w, 126.0);
        assert!(
            app.next_deadline(2.0)
                .is_some_and(|d| d <= 2.0 + SWAP_HOLD + 1e-9)
        );
        // …lalu melebar ke alert.
        app.tick(2.0 + SWAP_HOLD + 0.001);
        assert_eq!(app.shape.target().w, 260.0);
        // Volume yang terus berubah (alert sejenis) tidak mengulang animasi ganti isi.
        app.show_alert(
            AlertKind::Volume {
                level: 0.5,
                muted: false,
            },
            5.0,
        );
        app.tick(5.0 + SWAP_HOLD + 0.01);
        let w = app.shape.target().w;
        app.show_alert(
            AlertKind::Volume {
                level: 0.6,
                muted: false,
            },
            5.5,
        );
        assert_eq!(app.shape.target().w, w);
        assert!(app.swap.is_none());
    }

    #[test]
    fn content_waits_for_shape_but_opens_immediately_on_click() {
        assert_eq!(
            App::content_delay(Presentation::Idle, Presentation::Compact(ActivityKind::Media)),
            CONTENT_LAG
        );
        assert!(
            App::content_delay(
                Presentation::Compact(ActivityKind::Media),
                Presentation::Expanded(ActivityKind::Media)
            ) < 0.05
        );
        assert!(!App::is_swap(
            Presentation::Compact(ActivityKind::Media),
            Presentation::Split {
                primary: ActivityKind::Media,
                secondary: ActivityKind::Timer
            }
        ));
        assert!(App::is_swap(
            Presentation::Compact(ActivityKind::Media),
            Presentation::Compact(ActivityKind::Timer)
        ));
        assert!(!App::is_swap(
            Presentation::Idle,
            Presentation::Compact(ActivityKind::Media)
        ));
    }
}

#[cfg(test)]
mod quick_tests {
    use super::*;

    fn alert_kind(app: &App) -> Option<AlertKind> {
        app.alert.as_ref().map(|a| a.kind.clone())
    }

    #[test]
    fn first_values_are_baselines_and_changes_alert() {
        let mut app = App::new(Motion::default());
        app.on_quick(QuickEvent::Airplane(false), 0.0);
        app.on_quick(QuickEvent::NightLight(false), 0.0);
        app.on_quick(QuickEvent::PowerMode(EffectiveMode::Balanced), 0.0);
        assert_eq!(alert_kind(&app), None, "nilai awal hanya acuan");
        app.on_quick(QuickEvent::NightLight(true), 1.0);
        assert_eq!(alert_kind(&app), Some(AlertKind::NightLight { on: true }));
        app.on_quick(QuickEvent::PowerMode(EffectiveMode::Performance), 5.0);
        assert_eq!(
            alert_kind(&app),
            Some(AlertKind::PowerMode {
                mode: PowerMode::Performance
            })
        );
    }

    #[test]
    fn airplane_mode_swallows_the_radio_and_network_alerts_it_causes() {
        let mut app = App::new(Motion::default());
        app.on_quick(QuickEvent::Airplane(false), 0.0);
        app.on_quick(QuickEvent::Bluetooth(true), 0.0);
        app.on_quick(QuickEvent::Wifi(true), 0.0);
        app.on_quick(QuickEvent::Airplane(true), 10.0);
        app.on_quick(QuickEvent::Wifi(false), 10.3);
        app.on_quick(QuickEvent::Bluetooth(false), 10.4);
        app.on_system(
            SystemEvent::Network {
                connected: false,
                wifi: true,
                name: String::new(),
            },
            11.0,
        );
        assert_eq!(alert_kind(&app), Some(AlertKind::Airplane { on: true }));
        // Lama setelahnya, menyalakan Bluetooth sendiri tetap memunculkan alert.
        app.on_quick(QuickEvent::Bluetooth(true), 30.0);
        assert_eq!(
            alert_kind(&app),
            Some(AlertKind::Radio {
                kind: RadioKind::Bluetooth,
                on: true
            })
        );
    }

    #[test]
    fn energy_saver_and_game_mode_do_not_show_power_mode() {
        let mut app = App::new(Motion::default());
        app.on_quick(QuickEvent::PowerMode(EffectiveMode::Balanced), 0.0);
        app.on_quick(QuickEvent::PowerMode(EffectiveMode::Saver), 1.0);
        app.on_quick(QuickEvent::PowerMode(EffectiveMode::Balanced), 2.0);
        app.on_quick(QuickEvent::PowerMode(EffectiveMode::Other), 3.0);
        assert_eq!(alert_kind(&app), None);
    }

    #[test]
    fn hotspot_is_a_low_priority_activity_with_device_count() {
        let mut app = App::new(Motion::default());
        app.on_quick(
            QuickEvent::Hotspot {
                on: false,
                clients: 0,
            },
            0.0,
        );
        app.tick(0.5);
        assert_eq!(app.presentation(), Presentation::Idle);
        app.on_quick(QuickEvent::Hotspot { on: true, clients: 1 }, 1.0);
        app.tick(1.5);
        assert_eq!(app.presentation(), Presentation::Compact(ActivityKind::Hotspot));
        // Musik diputar: musik jadi utama, hotspot jadi lingkaran kecil.
        app.on_media(Some(tests::media(PlaybackStatus::Playing)), 2.0);
        app.tick(2.5);
        assert_eq!(
            app.presentation(),
            Presentation::Split {
                primary: ActivityKind::Media,
                secondary: ActivityKind::Hotspot
            }
        );
        app.on_quick(
            QuickEvent::Hotspot {
                on: false,
                clients: 0,
            },
            3.0,
        );
        app.tick(3.5);
        assert_eq!(app.presentation(), Presentation::Compact(ActivityKind::Media));
    }

    #[test]
    fn full_battery_alert_while_charging() {
        let mut app = App::new(Motion::default());
        let status = |percent| PowerStatus {
            battery: true,
            ac: true,
            percent: Some(percent),
            saver: false,
        };
        app.on_power(status(98), 0.0);
        app.on_power(status(99), 10.0);
        assert_eq!(alert_kind(&app), None);
        app.on_power(status(100), 20.0);
        assert_eq!(alert_kind(&app), Some(AlertKind::BatteryFull));
    }
}

#[cfg(test)]
mod update_tests {
    use super::*;

    const URL: &str = "https://github.com/febriosein/rust-island/releases/tag/v1.0.0";

    fn update_shown(app: &App) -> bool {
        app.alert
            .as_ref()
            .is_some_and(|a| matches!(a.kind, AlertKind::Update { .. }))
    }

    fn click_pill(app: &mut App, now: f64) -> Vec<Effect> {
        app.update_scene(now, 0.0);
        let (x, y) = app.pill_center();
        app.on_down(Button::Left, x, y, now);
        app.on_up(Button::Left, x, y, now + 0.05, 0.0)
    }

    #[test]
    fn click_opens_release_page() {
        let mut app = App::new(Motion::default());
        app.on_update("1.0.0".into(), URL.into(), 0.0);
        assert_eq!(
            app.alert.as_ref().map(|a| a.kind.clone()),
            Some(AlertKind::Update {
                version: "1.0.0".into(),
                url: URL.into(),
            })
        );
        assert_eq!(
            app.presentation(),
            Presentation::Alert(island_core::AlertSize::Large)
        );
        app.update_scene(1.0, 0.0);
        let effects = click_pill(&mut app, 1.5);
        assert!(effects.contains(&Effect::OpenUrl(URL.into())), "{effects:?}");
        assert!(app.alert.is_none(), "alert tertutup setelah diklik");
        // Tidak muncul lagi dengan sendirinya.
        app.tick(2.0);
        assert!(app.alert.is_none());
    }

    #[test]
    fn hover_keeps_it_then_it_times_out() {
        let mut app = App::new(Motion::default());
        app.on_update("1.0.0".into(), URL.into(), 0.0);
        let (x, y) = app.pill_center();
        app.on_move(x, y, 0.5);
        app.tick(10.0);
        assert!(update_shown(&app), "kursor di atasnya → tetap tampil");
        app.on_leave(10.0);
        app.tick(10.0 + BANNER_HOLD + 0.1);
        assert!(!update_shown(&app));
    }

    #[test]
    fn waits_until_the_island_is_free() {
        let mut app = App::new(Motion::default());
        // Alert lain sedang tampil: tidak disela.
        app.show_alert(AlertKind::Unlocked, 0.0);
        app.on_update("1.0.0".into(), URL.into(), 0.1);
        assert_eq!(
            app.alert.as_ref().map(|a| a.kind.clone()),
            Some(AlertKind::Unlocked)
        );
        app.tick(2.5);
        assert!(update_shown(&app), "muncul setelah alert lain selesai");

        // App layar penuh: menunggu sampai selesai.
        let mut app = App::new(Motion::default());
        app.set_fullscreen(true, 0.0);
        app.on_update("1.0.0".into(), URL.into(), 0.0);
        app.tick(1.0);
        assert!(!update_shown(&app));
        app.set_fullscreen(false, 30.0);
        app.tick(30.0);
        assert!(update_shown(&app));
    }

    #[test]
    fn switched_off_in_config() {
        let mut app = App::new(Motion::default());
        let mut c = Config::default();
        c.general.check_updates = false;
        app.apply_config(c.clone(), 0.0);
        app.on_update("1.0.0".into(), URL.into(), 0.0);
        app.tick(0.1);
        assert!(app.alert.is_none() && app.pending_update.is_none());

        // Dimatikan saat menunggu / sedang tampil → dibuang.
        let mut app = App::new(Motion::default());
        app.set_fullscreen(true, 0.0);
        app.on_update("1.0.0".into(), URL.into(), 0.0);
        assert!(app.pending_update.is_some());
        app.apply_config(c.clone(), 1.0);
        app.set_fullscreen(false, 2.0);
        app.tick(2.0);
        assert!(app.alert.is_none() && app.pending_update.is_none());

        let mut app = App::new(Motion::default());
        app.on_update("1.0.0".into(), URL.into(), 0.0);
        assert!(update_shown(&app));
        app.apply_config(c, 1.0);
        assert!(app.alert.is_none());
    }
}

#[cfg(test)]
mod touch_and_seek_tests {
    use super::*;

    fn playing() -> App {
        let mut app = App::new(Motion::default());
        app.on_media(Some(tests::media(PlaybackStatus::Playing)), 0.0);
        app.update_scene(0.0, 0.0);
        app.update_scene(1.0, 0.0);
        app
    }

    fn seeks(effects: &[Effect]) -> Vec<f64> {
        effects
            .iter()
            .filter_map(|e| match e {
                Effect::Media(MediaCommand::Seek(t)) => Some(*t),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn touch_tap_opens_app_and_hold_expands() {
        let mut app = playing();
        let (x, y) = app.pill_center();
        app.on_touch(TouchPhase::Down, x, y, 2.0, 0.0);
        // Getaran kecil jari masih ketukan.
        app.on_touch(TouchPhase::Move, x + 4.0, y + 3.0, 2.02, 0.0);
        let effects = app.on_touch(TouchPhase::Up, x + 4.0, y + 3.0, 2.1, 0.0);
        assert_eq!(effects, vec![Effect::OpenSource("Spotify.exe".into())]);
        assert_eq!(app.presentation(), Presentation::Compact(ActivityKind::Media));

        app.on_touch(TouchPhase::Down, x, y, 3.0, 0.0);
        app.tick(3.0 + LONG_PRESS + 0.01);
        assert_eq!(app.presentation(), Presentation::Expanded(ActivityKind::Media));
        assert!(app.on_touch(TouchPhase::Up, x, y, 4.0, 0.0).is_empty());
        assert_eq!(
            app.presentation(),
            Presentation::Expanded(ActivityKind::Media),
            "mengangkat jari tidak menutup"
        );
        // Tidak ada kursor yang keluar: island menutup sendiri setelah beberapa saat.
        app.tick(4.0 + TOUCH_COLLAPSE - 0.1);
        assert_eq!(app.presentation(), Presentation::Expanded(ActivityKind::Media));
        app.tick(4.0 + TOUCH_COLLAPSE + 0.1);
        assert_eq!(app.presentation(), Presentation::Compact(ActivityKind::Media));
    }

    #[test]
    fn touch_swipes_hide_and_close() {
        let mut app = playing();
        let (x, y) = app.pill_center();
        app.on_touch(TouchPhase::Down, x, y, 2.0, 0.0);
        for dx in [8.0, 30.0, 60.0] {
            let e = app.on_touch(TouchPhase::Move, x + dx, y + 2.0, 2.05, 0.0);
            assert!(e.is_empty(), "{e:?}");
        }
        app.on_touch(TouchPhase::Up, x + 60.0, y, 2.1, 0.0);
        assert_eq!(
            app.presentation(),
            Presentation::Idle,
            "geser samping = sembunyikan"
        );

        let mut app = playing();
        app.set_expanded(Some(ActivityKind::Media), 2.0);
        app.update_scene(3.0, 0.0);
        app.on_touch(TouchPhase::Down, x, 100.0, 4.0, 0.0);
        app.on_touch(TouchPhase::Move, x, 100.0 - TOUCH_CLOSE - 5.0, 4.05, 0.0);
        let e = app.on_touch(TouchPhase::Up, x, 100.0 - TOUCH_CLOSE - 5.0, 4.1, 0.0);
        assert!(e.is_empty(), "geseran bukan ketukan tombol: {e:?}");
        assert_eq!(app.presentation(), Presentation::Compact(ActivityKind::Media));
    }

    #[test]
    fn sliding_off_or_cancel_does_nothing() {
        let mut app = playing();
        let (x, y) = app.pill_center();
        app.on_touch(TouchPhase::Down, x, y, 2.0, 0.0);
        app.on_touch(TouchPhase::Move, x, y + 30.0, 2.05, 0.0);
        app.tick(2.0 + LONG_PRESS + 0.1);
        assert_eq!(
            app.presentation(),
            Presentation::Compact(ActivityKind::Media),
            "geseran bukan tahan"
        );
        assert!(app.on_touch(TouchPhase::Up, x, y + 30.0, 3.0, 0.0).is_empty());

        app.on_touch(TouchPhase::Down, x, y, 4.0, 0.0);
        assert!(app.on_touch(TouchPhase::Cancel, x, y, 4.05, 0.0).is_empty());
        app.tick(4.0 + LONG_PRESS + 0.1);
        assert_eq!(app.presentation(), Presentation::Compact(ActivityKind::Media));
        assert!(!app.hovering && app.press.is_none());
    }

    /// Setelah island tampak menutup, area bekasnya harus segera bisa diklik app di bawahnya
    /// (pegas masih bergetar di bawah 1 px jauh lebih lama).
    #[test]
    fn click_area_shrinks_as_soon_as_the_island_looks_closed() {
        let mut app = playing();
        let compact = app.hit_shape(1.5).pill;
        app.set_expanded(Some(ActivityKind::Media), 2.0);
        app.update_scene(4.0, 0.0);
        app.after_frame(4.0);
        assert!(app.hit_shape(4.0).pill.h > 100.0);
        app.set_expanded(None, 5.0);
        assert!(app.hit_shape(5.1).pill.h > 100.0, "masih mengecil");
        assert!(app.is_animating(5.6), "pegas belum diam");
        assert_eq!(app.hit_shape(5.6).pill, compact);
    }

    #[test]
    fn mouse_leaving_during_touch_keeps_the_touch() {
        let mut app = playing();
        let (x, y) = app.pill_center();
        app.on_touch(TouchPhase::Down, x, y, 2.0, 0.0);
        app.on_leave(2.1);
        app.tick(2.0 + LONG_PRESS + 0.01);
        assert_eq!(app.presentation(), Presentation::Expanded(ActivityKind::Media));
    }

    #[test]
    fn hold_on_idle_pill_opens_menu() {
        let mut app = App::new(Motion::default());
        app.update_scene(0.0, 0.0);
        let (x, y) = app.pill_center();
        app.on_touch(TouchPhase::Down, x, y, 1.0, 0.0);
        app.tick(1.6);
        let e = app.on_touch(TouchPhase::Up, x, y, 1.7, 0.0);
        assert_eq!(e, vec![Effect::ContextMenu { touch: true }]);
        app.on_touch(TouchPhase::Down, x, y, 3.0, 0.0);
        assert!(
            app.on_touch(TouchPhase::Up, x, y, 3.1, 0.0).is_empty(),
            "ketuk biasa"
        );
    }

    #[test]
    fn touch_scrubs_the_song() {
        let mut app = playing();
        app.set_expanded(Some(ActivityKind::Media), 2.0);
        app.update_scene(2.0, 0.0);
        app.update_scene(4.0, 0.0);
        let f = app.scene.frame_of(Key::of("progress"), 4.0).unwrap();
        let y = f.center_y();
        app.on_touch(TouchPhase::Down, f.x + 2.0, y, 4.0, 0.0);
        app.on_touch(TouchPhase::Move, f.center_x(), y, 4.1, 0.0);
        let e = app.on_touch(TouchPhase::Up, f.center_x(), y, 4.2, 0.0);
        let at = seeks(&e);
        assert_eq!(at.len(), 1, "{e:?}");
        assert!((at[0] - 100.0).abs() < 1.0, "tengah lagu 200 dtk: {at:?}");
    }

    #[test]
    fn shift_scroll_seeks_once_after_the_wheel_settles() {
        let mut app = playing();
        // Posisi awal 10 dtk, dua notch maju = 20 dtk.
        assert!(app.on_shift_wheel(120, 2.0, 0.0).is_empty());
        assert!(app.on_shift_wheel(120, 2.1, 0.0).is_empty());
        assert!(matches!(
            app.alert.as_ref().unwrap().kind,
            AlertKind::Seek { position, forward: true, .. } if position == 20.0
        ));
        assert!(seeks(&app.tick(2.15)).is_empty(), "roda belum diam");
        assert!(app.next_deadline(2.15).unwrap() <= 2.1 + SEEK_SETTLE + 1e-9);
        assert_eq!(seeks(&app.tick(2.1 + SEEK_SETTLE + 0.01)), vec![20.0]);
        assert!(seeks(&app.tick(3.5)).is_empty(), "dikirim sekali");
        // Tidak melewati awal lagu.
        app.on_shift_wheel(-120 * 10, 5.0, 0.0);
        assert_eq!(seeks(&app.tick(6.0)), vec![0.0]);
    }

    #[test]
    fn stale_position_right_after_seek_is_ignored() {
        let mut app = playing();
        app.on_shift_wheel(240, 2.0, 0.0);
        app.on_media(Some(tests::media(PlaybackStatus::Playing)), 2.05);
        assert_eq!(app.media.as_ref().unwrap().position, 20.0, "belum dikirim");
        app.tick(2.2);
        app.on_media(Some(tests::media(PlaybackStatus::Playing)), 2.3);
        assert_eq!(app.media.as_ref().unwrap().position, 20.0, "baru dikirim");
        app.on_media(Some(tests::media(PlaybackStatus::Playing)), 5.0);
        assert_eq!(app.media.as_ref().unwrap().position, 10.0, "pemutar yang benar");
        // Ganti lagu membatalkan seek yang tertunda.
        app.on_shift_wheel(120, 6.0, 0.0);
        let next = MediaSnapshot {
            title: "Lagu lain".into(),
            ..tests::media(PlaybackStatus::Playing)
        };
        app.on_media(Some(next), 6.05);
        assert!(seeks(&app.tick(7.0)).is_empty());
    }

    #[test]
    fn shift_scroll_needs_a_seekable_song() {
        let mut app = App::new(Motion::default());
        assert!(app.on_shift_wheel(120, 1.0, 0.0).is_empty());
        assert!(app.alert.is_none() && app.seek.is_none());
        let mut m = tests::media(PlaybackStatus::Playing);
        m.can_seek = false;
        app.on_media(Some(m), 1.0);
        app.on_shift_wheel(120, 2.0, 0.0);
        assert!(app.alert.is_none() && app.seek.is_none());
        // Timer yang sedang tampil tidak ikut berubah oleh Shift+scroll.
        let mut app = playing();
        app.start_timer(300.0, 1.0);
        app.on_shift_wheel(120, 2.0, 0.0);
        assert_eq!(app.timer.as_ref().unwrap().0.duration, 300.0);
        assert!(app.seek.is_some());
    }
}

#[cfg(test)]
mod absorb_tests {
    use super::tests::media;
    use super::*;

    fn with_art(status: PlaybackStatus) -> MediaSnapshot {
        let pixels = vec![255u8; 4 * 4 * 4];
        MediaSnapshot {
            artwork: Some(Artwork {
                id: 7,
                size: 4,
                pixels: std::sync::Arc::new(pixels),
                dominant: [255, 255, 255],
            }),
            ..media(status)
        }
    }

    fn width(app: &App, t: f64) -> f32 {
        app.geometry(t).hw * 2.0
    }

    #[test]
    fn island_waits_for_the_artwork_then_swells_and_opens() {
        let mut app = App::new(Motion::default());
        let song = with_art(PlaybackStatus::Playing);
        assert!(app.absorb_source(Some(&song), 10.0).is_some());
        app.begin_absorb(10.45);
        app.on_media(Some(song), 10.0);
        assert_eq!(app.presentation(), Presentation::Compact(ActivityKind::Media));
        // Selama terbang: tetap diam, bangun lagi tepat saat sampul tiba.
        app.tick(10.2);
        assert_eq!((width(&app, 10.4), app.geometry(10.4).hh * 2.0), (126.0, 37.0));
        assert!(app.next_deadline(10.2).is_some_and(|d| (d - 10.45).abs() < 1e-9));
        // Tiba: membengkak vertikal, belum melebar.
        app.tick(10.45);
        let peak = app.geometry(10.45 + ABSORB_SWELL);
        assert!(peak.hh * 2.0 > 48.0 && peak.hw * 2.0 < 126.5, "{peak:?}");
        app.tick(10.45 + ABSORB_SWELL);
        app.tick(10.45 + ABSORB_OPEN + 0.001);
        // Melebar melewati ukuran compact ±15%, lalu diam tepat di ukurannya.
        let target = ShapeTarget::for_presentation(app.presentation()).w;
        let widest = (0..200)
            .map(|i| width(&app, 10.6 + i as f64 * 0.005))
            .fold(0.0f32, f32::max);
        let over = (widest - target) / (target - 126.0);
        assert!((0.10..0.20).contains(&over), "lewat {over}");
        assert!((width(&app, 14.0) - target).abs() < 0.05);
        assert!((app.geometry(14.0).hh * 2.0 - 37.0).abs() < 0.05);
    }

    #[test]
    fn opening_during_the_flight_does_not_wait() {
        let mut app = App::new(Motion::default());
        app.begin_absorb(10.45);
        app.on_media(Some(with_art(PlaybackStatus::Playing)), 10.0);
        app.set_expanded(Some(ActivityKind::Media), 10.1);
        assert!(app.absorb.is_none() && app.swap.is_none());
        app.tick(10.5);
        assert!(width(&app, 10.5) > 300.0, "langsung terbuka");
        assert!(
            (app.geometry(13.0).hh * 2.0 - 196.0).abs() < 0.05,
            "tanpa bengkak"
        );
    }

    #[test]
    fn only_new_music_from_a_calm_island_is_absorbed() {
        let playing = with_art(PlaybackStatus::Playing);
        let calm = App::new(Motion::default());
        assert!(calm.absorb_source(None, 5.0).is_none());
        assert!(
            calm.absorb_source(Some(&with_art(PlaybackStatus::Paused)), 5.0)
                .is_none()
        );
        assert!(
            calm.absorb_source(Some(&media(PlaybackStatus::Playing)), 5.0)
                .is_none(),
            "tanpa sampul"
        );
        // Lagu berikutnya di app yang sama: bukan awal musik.
        let mut app = App::new(Motion::default());
        app.on_media(Some(playing.clone()), 5.0);
        assert!(app.absorb_source(Some(&playing), 6.0).is_none());
        // Dimatikan di Settings, animasi dikurangi, dijeda, aktivitas lain sedang tampil.
        let mut app = App::new(Motion::default());
        let mut config = Config::default();
        config.media.absorb = false;
        app.apply_config(config, 5.0);
        assert!(app.absorb_source(Some(&playing), 6.0).is_none());
        let app = App::new(Motion { reduced: true });
        assert!(app.absorb_source(Some(&playing), 6.0).is_none());
        let mut app = App::new(Motion::default());
        app.start_stopwatch(5.0);
        assert!(app.absorb_source(Some(&playing), 6.0).is_none());
    }
}
