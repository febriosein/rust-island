//! Tampilan (view) tiap aktivitas: fungsi murni dari data → daftar node berposisi.
//!
//! Setiap node punya `Key`. Node dengan key sama di dua tampilan (mis. album art di compact
//! dan expanded) dianimasikan berpindah & membesar (matched geometry); key yang memuat
//! identitas konten (mis. judul + id lagu) membuat konten lama memudar dan yang baru masuk.

mod send;

use std::hash::{DefaultHasher, Hash, Hasher};

pub use send::{SendNetwork, SendProblem, SendStage, SendView};

use crate::color::vivid_tint;
use crate::i18n;
use crate::shape::INDICATOR_W;
use crate::{
    ActivityKind, Alert, AlertKind, Color, LockKey, MediaSnapshot, PowerMode, Presentation, PrivacyKind,
    RadioKind, Rect, ShapeTarget, format,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Key(pub u64);

impl Key {
    pub fn of(v: impl Hash) -> Key {
        let mut h = DefaultHasher::new();
        v.hash(&mut h);
        Key(h.finish())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TextStyle {
    Title,
    Subtitle,
    /// Seukuran Title tapi reguler (artis lagu, seperti iOS Body).
    BodyLarge,
    Time,
    BigTime,
    Label,
    Counter,
    Body,
    Mini,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Align {
    Leading,
    Center,
    Trailing,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Glyph {
    Play,
    Pause,
    Next,
    Previous,
    Stop,
    Stopwatch,
    Music,
    SpeakerMute,
    Speaker0,
    Speaker1,
    Speaker2,
    Speaker3,
    Sun,
    Mic,
    MicOff,
    Headphones,
    Bolt,
    Leaf,
    Wifi,
    WifiOff,
    Ethernet,
    LockClosed,
    LockOpen,
    CapsLock,
    NumLock,
    Close,
    Repeat,
    Bell,
    Phone,
    /// Gagang telepon mendatar (tolak panggilan).
    PhoneDown,
    Tray,
    Share,
    Camera,
    Document,
    Screen,
    Moon,
    /// Titik bulat penuh (indikator privasi).
    Dot,
    Check,
    Warning,
    Airplane,
    Bluetooth,
    /// Matahari terbenam (lampu malam).
    NightLight,
    /// Pengukur (mode daya).
    Gauge,
    /// Dua cincin bertaut (hotspot seluler, seperti iPhone).
    Hotspot,
    ArrowUp,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    MediaToggle,
    MediaNext,
    MediaPrevious,
    MediaSeek,
    OpenSource,
    StopwatchToggle,
    StopwatchStop,
    TimerToggle,
    TimerCancel,
    TimerRepeat,
    OpenNotification,
    /// Tolak panggilan / tutup banner tanpa membuka app.
    DismissNotification,
    /// Buka pengaturan hotspot seluler Windows.
    OpenHotspotSettings,
    ShelfShare,
    ShelfClear,
    /// Tutup kartu kirim ke HP dan hentikan pengirimannya.
    SendClose,
    /// Kirim file shelf ke HP lewat kode QR (panel Bagikan Windows: [`Action::SendOther`]).
    SendOther,
    /// Buka pengaturan Windows Firewall.
    SendFirewall,
    /// Klik / seret file ke-n di shelf.
    ShelfFile(u8),
    /// Tombol ke-`button` milik aktivitas API `handle`.
    ExternalButton {
        handle: u16,
        button: u8,
    },
    /// Ketuk konten aktivitas API (event "tap" ke klien).
    ExternalOpen(u16),
}

#[derive(Clone, Debug, PartialEq)]
pub enum Content {
    Text {
        text: String,
        style: TextStyle,
        color: Color,
        align: Align,
        marquee: bool,
    },
    /// Album art; `corner` = rasio radius terhadap lebar (0.5 = lingkaran).
    Artwork {
        id: u64,
        corner: f32,
    },
    Glyph {
        glyph: Glyph,
        color: Color,
        background: Option<Color>,
    },
    /// Visualizer bar; tinggi bar diambil renderer dari level audio.
    Bars {
        tint: Color,
        active: bool,
    },
    Progress {
        value: f32,
        tint: Color,
    },
    /// Cincin progress (timer): `value` = sisa 0..1, digambar searah jarum jam dari atas.
    Ring {
        value: f32,
        color: Color,
    },
    /// Ikon baterai dengan isi sesuai level 0..1.
    Battery {
        level: f32,
        color: Color,
    },
    /// Latar tombol berbentuk kapsul.
    Pill {
        color: Color,
    },
    /// Avatar inisial gaya kontak iOS: lingkaran abu-abu bergradasi dengan inisial putih.
    Monogram {
        initials: String,
    },
}

#[derive(Clone, Debug, PartialEq)]
pub struct Node {
    pub key: Key,
    pub frame: Rect,
    pub content: Content,
    pub action: Option<Action>,
}

impl Node {
    fn new(key: Key, frame: Rect, content: Content) -> Self {
        Self {
            key,
            frame,
            content,
            action: None,
        }
    }

    fn action(mut self, action: Option<Action>) -> Self {
        self.action = action;
        self
    }
}

/// Satu file di shelf.
#[derive(Clone, Debug, PartialEq)]
pub struct ShelfFileView {
    /// Id gambar ikon/thumbnail (juga identitas file).
    pub id: u64,
    pub name: String,
    pub has_icon: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TimerView {
    pub remaining: f64,
    /// Sisa sebagai fraksi 0..1.
    pub fraction: f32,
    pub running: bool,
    pub ringing: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct StopwatchView {
    pub elapsed: f64,
    pub running: bool,
}

/// Hotspot seluler untuk tampilan.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HotspotView {
    pub clients: u32,
}

pub struct ViewModel<'a> {
    pub media: Option<&'a MediaSnapshot>,
    pub now_unix: f64,
    /// Nilai 0..1 saat user menggeser progress bar.
    pub scrub: Option<f32>,
    pub stopwatch: Option<StopwatchView>,
    pub timer: Option<TimerView>,
    pub shelf: Option<&'a [ShelfFileView]>,
    /// Indikator privasi yang sedang aktif (kamera > layar > mikrofon).
    pub privacy: Option<PrivacyKind>,
    /// Aktivitas dari API (app/skrip lain).
    pub externals: &'a [ExternalView],
    /// Hotspot seluler yang sedang menyala.
    pub hotspot: Option<HotspotView>,
    /// File yang sedang dikirim ke HP.
    pub send: Option<&'a SendView>,
    pub alert: Option<&'a Alert>,
    /// Jam aplikasi (untuk animasi bertahap, mis. gembok membuka).
    pub now: f64,
}

impl ViewModel<'_> {
    pub fn external(&self, handle: u16) -> Option<&ExternalView> {
        self.externals.iter().find(|e| e.handle == handle)
    }

    pub fn media_tint(&self) -> Color {
        self.media
            .and_then(|m| m.artwork.as_ref())
            .map_or(Color::WHITE, |a| vivid_tint(a.dominant))
    }
}

pub const BARS_W: f32 = 25.0;
const ART_CORNER: f32 = 0.27;

pub fn build(p: Presentation, target: &ShapeTarget, vm: &ViewModel) -> Vec<Node> {
    let pill = target.pill_rect();
    if !target.indicator {
        return build_shape(p, pill, target, vm);
    }
    // Titik privasi di ujung kanan pil (seperti indikator kamera/mikrofon iPhone); konten
    // compact memakai sisa lebarnya.
    let content = Rect::new(pill.x, pill.y, pill.w - INDICATOR_W, pill.h);
    let mut nodes = build_shape(p, content, target, vm);
    if let Some(kind) = vm.privacy {
        nodes.push(Node::new(
            Key::of("privacy-dot"),
            Rect::new(pill.right() - INDICATOR_W - 2.0, pill.center_y() - 4.0, 8.0, 8.0),
            Content::Glyph {
                glyph: Glyph::Dot,
                color: privacy_color(kind),
                background: None,
            },
        ));
    }
    nodes
}

pub fn privacy_color(kind: PrivacyKind) -> Color {
    match kind {
        PrivacyKind::Camera => Color::GREEN,
        PrivacyKind::Microphone => Color::ORANGE,
        PrivacyKind::Screen => Color::RED,
    }
}

fn build_shape(p: Presentation, pill: Rect, target: &ShapeTarget, vm: &ViewModel) -> Vec<Node> {
    match p {
        Presentation::Hidden | Presentation::Tucked | Presentation::Idle => Vec::new(),
        Presentation::Compact(kind) => compact(kind, pill, vm),
        Presentation::Split { primary, secondary } => {
            let mut nodes = compact(primary, pill, vm);
            if let Some(b) = target.bubble_rect() {
                nodes.extend(minimal(secondary, b, vm));
            }
            nodes
        }
        Presentation::Expanded(kind) => expanded(kind, pill, vm),
        Presentation::Alert(_) => vm.alert.map_or_else(Vec::new, |a| alert_nodes(a, pill, vm.now)),
    }
}

fn compact(kind: ActivityKind, r: Rect, vm: &ViewModel) -> Vec<Node> {
    if kind == ActivityKind::Hotspot {
        return vm.hotspot.map_or_else(Vec::new, |h| hotspot_compact(h, r));
    }
    if kind == ActivityKind::Send {
        return vm.send.map_or_else(Vec::new, |s| send::compact(s, r));
    }
    if let ActivityKind::External { handle, .. } = kind {
        return vm
            .external(handle)
            .map_or_else(Vec::new, |e| external_compact(e, r));
    }
    if kind == ActivityKind::Shelf {
        return vm.shelf.map_or_else(Vec::new, |f| shelf_compact(f, r));
    }
    if kind == ActivityKind::Timer {
        return vm.timer.map_or_else(Vec::new, |t| timer_compact(t, r));
    }
    match (kind, vm.media, vm.stopwatch) {
        (ActivityKind::Media, Some(m), _) => vec![
            artwork(
                m,
                Rect::new(r.x + 7.0, r.center_y() - 12.0, 24.0, 24.0),
                ART_CORNER,
                vm,
            ),
            bars(
                vm,
                Rect::new(r.right() - 14.0 - BARS_W, r.center_y() - 8.0, BARS_W, 16.0),
                m.is_playing(),
            ),
        ],
        (ActivityKind::Stopwatch, _, Some(sw)) => vec![
            Node::new(
                Key::of("sw-icon"),
                Rect::new(r.x + 10.0, r.center_y() - 10.0, 20.0, 20.0),
                Content::Glyph {
                    glyph: Glyph::Stopwatch,
                    color: Color::ORANGE,
                    background: None,
                },
            ),
            text(
                "sw-time",
                Rect::new(r.right() - 14.0 - 96.0, r.y, 96.0, r.h),
                format::clock(sw.elapsed),
                TextStyle::Counter,
                Color::ORANGE,
                Align::Trailing,
            ),
        ],
        _ => Vec::new(),
    }
}

fn minimal(kind: ActivityKind, b: Rect, vm: &ViewModel) -> Vec<Node> {
    if let ActivityKind::External { handle, .. } = kind {
        return vm.external(handle).map_or_else(Vec::new, |e| {
            let inner = b.inflate(-7.0);
            slot_nodes(
                ("x-min", handle),
                &e.minimal,
                inner,
                b,
                TextStyle::Mini,
                Align::Center,
                e.tint,
            )
        });
    }
    if kind == ActivityKind::Hotspot {
        return vec![Node::new(
            Key::of("hotspot-icon"),
            Rect::new(b.x + 8.0, b.y + 8.0, b.w - 16.0, b.h - 16.0),
            Content::Glyph {
                glyph: Glyph::Hotspot,
                color: Color::GREEN,
                background: None,
            },
        )];
    }
    if kind == ActivityKind::Send {
        return vm.send.map_or_else(Vec::new, |s| vec![send::minimal(s, b)]);
    }
    if kind == ActivityKind::Shelf {
        return vec![Node::new(
            Key::of("shelf-icon"),
            Rect::new(b.x + 8.0, b.y + 8.0, b.w - 16.0, b.h - 16.0),
            Content::Glyph {
                glyph: Glyph::Tray,
                color: Color::WHITE,
                background: None,
            },
        )];
    }
    if kind == ActivityKind::Timer {
        return vm.timer.map_or_else(Vec::new, |t| {
            vec![ring(
                "timer-ring",
                Rect::new(b.x + 5.0, b.y + 5.0, b.w - 10.0, b.h - 10.0),
                t,
            )]
        });
    }
    match (kind, vm.media, vm.stopwatch) {
        (ActivityKind::Media, Some(m), _) => {
            vec![artwork(
                m,
                Rect::new(b.x + 4.0, b.y + 4.0, b.w - 8.0, b.h - 8.0),
                0.5,
                vm,
            )]
        }
        (ActivityKind::Stopwatch, _, Some(sw)) => vec![text(
            "sw-mini",
            b.inflate(-2.5),
            format::clock(sw.elapsed),
            TextStyle::Mini,
            Color::ORANGE,
            Align::Center,
        )],
        _ => Vec::new(),
    }
}

fn expanded(kind: ActivityKind, r: Rect, vm: &ViewModel) -> Vec<Node> {
    if kind == ActivityKind::Hotspot {
        return vm.hotspot.map_or_else(Vec::new, |h| hotspot_expanded(h, r));
    }
    if kind == ActivityKind::Send {
        return vm.send.map_or_else(Vec::new, |s| send::expanded(s, r));
    }
    if let ActivityKind::External { handle, .. } = kind {
        return vm
            .external(handle)
            .map_or_else(Vec::new, |e| external_expanded(e, r));
    }
    if kind == ActivityKind::Shelf {
        return vm.shelf.map_or_else(Vec::new, |f| shelf_expanded(f, r));
    }
    if kind == ActivityKind::Timer {
        return vm.timer.map_or_else(Vec::new, |t| timer_expanded(t, r));
    }
    match (kind, vm.media, vm.stopwatch) {
        (ActivityKind::Media, Some(m), _) => media_expanded(m, r, vm),
        (ActivityKind::Stopwatch, _, Some(sw)) => stopwatch_expanded(sw, r),
        _ => Vec::new(),
    }
}

/// Lebar kolom waktu di kiri dan kanan bar: muat sisa waktu terpanjang lagu ini ("-10:34",
/// "-1:02:05"). Dari durasi, bukan posisi, supaya bar tidak berubah panjang selagi lagu berjalan.
fn time_column(duration: f64) -> f32 {
    let longest: f32 = format::remaining(0.0, duration)
        .chars()
        .map(|c| match c {
            '0'..='9' => 7.7,
            '-' => 8.2,
            _ => 3.8,
        })
        .sum();
    (longest + 1.5).max(40.0)
}

fn media_expanded(m: &MediaSnapshot, r: Rect, vm: &ViewModel) -> Vec<Node> {
    // Proporsi diukur dari kartu musik iPhone (372×196 pt): padding 21, artwork 66, judul+artis
    // rata tengah terhadap artwork, progress di y 116, kontrol di 36 pt dari bawah, jarak 72.
    let pad = 21.0;
    let track = m.track_key();
    let art = Rect::new(r.x + pad, r.y + pad, 66.0, 66.0);
    let bars_rect = Rect::new(r.right() - pad - BARS_W, art.center_y() - 20.0, BARS_W, 18.0);
    let text_x = art.right() + 16.0;
    let text_w = bars_rect.x - 12.0 - text_x;

    let mut nodes = vec![
        artwork(m, art, ART_CORNER, vm).action(Some(Action::OpenSource)),
        bars(vm, bars_rect, m.is_playing()),
        text(
            ("title", track),
            Rect::new(text_x, art.center_y() - 22.0, text_w, 22.0),
            m.title.clone(),
            TextStyle::Title,
            Color::WHITE,
            Align::Leading,
        )
        .marquee(),
        text(
            ("artist", track),
            Rect::new(text_x, art.center_y() + 1.0, text_w, 22.0),
            if m.artist.is_empty() {
                m.app_name.clone()
            } else {
                m.artist.clone()
            },
            TextStyle::BodyLarge,
            Color::DIM,
            Align::Leading,
        ),
    ];

    // Baris progress (disembunyikan untuk siaran langsung tanpa durasi).
    let row_y = r.y + 108.0;
    if m.duration > 0.0 {
        let pos = vm
            .scrub
            .map_or_else(|| m.position_at(vm.now_unix), |s| s as f64 * m.duration);
        let time_w = time_column(m.duration);
        let bar_x = r.x + pad + time_w + 4.0;
        let bar_w = r.w - 2.0 * (pad + time_w + 4.0);
        nodes.push(text(
            "elapsed",
            Rect::new(r.x + pad, row_y, time_w, 16.0),
            format::clock(pos),
            TextStyle::Time,
            Color::DIM,
            Align::Leading,
        ));
        nodes.push(
            Node::new(
                Key::of("progress"),
                Rect::new(bar_x, row_y, bar_w, 16.0),
                Content::Progress {
                    value: (pos / m.duration) as f32,
                    tint: Color::WHITE.with_alpha(0.6),
                },
            )
            .action(m.can_seek.then_some(Action::MediaSeek)),
        );
        nodes.push(text(
            "remaining",
            Rect::new(r.right() - pad - time_w, row_y, time_w, 16.0),
            format::remaining(pos, m.duration),
            TextStyle::Time,
            Color::DIM,
            Align::Trailing,
        ));
    }

    // Kontrol.
    let cy = r.bottom() - 36.0;
    let cx = r.center_x();
    let button = |key: &'static str, glyph: Glyph, x: f32, size: f32, enabled: bool, action: Action| {
        Node::new(
            Key::of((key, glyph as u8)),
            Rect::new(x - size / 2.0, cy - size / 2.0, size, size),
            Content::Glyph {
                glyph,
                color: if enabled { Color::WHITE } else { Color::DISABLED },
                background: None,
            },
        )
        .action(enabled.then_some(action))
    };
    nodes.push(button(
        "prev",
        Glyph::Previous,
        cx - 72.0,
        54.0,
        m.can_previous,
        Action::MediaPrevious,
    ));
    let glyph = if m.is_playing() { Glyph::Pause } else { Glyph::Play };
    nodes.push(button(
        "toggle",
        glyph,
        cx,
        60.0,
        m.can_toggle,
        Action::MediaToggle,
    ));
    nodes.push(button(
        "next",
        Glyph::Next,
        cx + 72.0,
        54.0,
        m.can_next,
        Action::MediaNext,
    ));
    nodes
}

/// Banner timer/stopwatch gaya iPhone (kapsul 372×80): dua tombol bulat di kiri, label kecil +
/// angka besar di kanan (seperti Live Activity Timer di iPhone).
#[allow(clippy::too_many_arguments)]
fn clock_banner(
    r: Rect,
    key: &'static str,
    label: &str,
    label_color: Color,
    time: String,
    time_color: Color,
    left: (Glyph, Color, Color, Action),
    right: (Glyph, Color, Color, Action),
) -> Vec<Node> {
    let pad = 14.0;
    let size = 48.0;
    let cy = r.center_y();
    let button = |slot: &'static str, (glyph, color, bg, action): (Glyph, Color, Color, Action), x: f32| {
        Node::new(
            Key::of((key, slot, glyph as u8)),
            Rect::new(x, cy - size / 2.0, size, size),
            Content::Glyph {
                glyph,
                color,
                background: Some(bg),
            },
        )
        .action(Some(action))
    };
    // Lebar angka BigTime (Inter 36 pt, tabular, setelah tracking): ±22 DIP per digit, ±10 per pemisah.
    let digits = time.chars().filter(|c| c.is_ascii_digit()).count() as f32;
    let seps = time.chars().count() as f32 - digits;
    let time_w = (digits * 22.0 + seps * 10.0 + 4.0).min(r.w - 2.0 * (pad + size) - 30.0);
    let time_x = r.right() - 20.0 - time_w;
    let first = r.x + pad;
    let label_x = first + 2.0 * size + 20.0;
    let label_w = time_x - 8.0 - label_x;
    let mut nodes = vec![
        button("left", left, first),
        button("right", right, first + size + 10.0),
        text(
            (key, "time"),
            Rect::new(time_x, cy - 28.0, time_w, 56.0),
            time,
            TextStyle::BigTime,
            time_color,
            Align::Trailing,
        ),
    ];
    // Angka panjang (stopwatch lewat 1 jam) memakan ruang label: label dihilangkan daripada
    // terpotong jadi "S…".
    if label_w >= CLOCK_LABEL_MIN_W {
        nodes.push(text(
            (key, "label", label_color.r.to_bits()),
            Rect::new(label_x, cy - 4.0, label_w, 22.0),
            label.to_string(),
            TextStyle::Subtitle,
            label_color,
            Align::Trailing,
        ));
    }
    nodes
}

/// Lebar minimum label di kapsul timer/stopwatch ("Stopwatch", "Timer selesai").
const CLOCK_LABEL_MIN_W: f32 = 64.0;

fn stopwatch_expanded(sw: StopwatchView, r: Rect) -> Vec<Node> {
    let toggle = if sw.running { Glyph::Pause } else { Glyph::Play };
    clock_banner(
        r,
        "sw",
        i18n::s().stopwatch,
        Color::DIM,
        format::stopwatch(sw.elapsed),
        Color::WHITE,
        (
            toggle,
            Color::ORANGE,
            Color::ORANGE.with_alpha(0.18),
            Action::StopwatchToggle,
        ),
        (Glyph::Close, Color::WHITE, Color::FILL, Action::StopwatchStop),
    )
}

/// Jeda sebelum gembok terbuka pada alert unlock (ala Face ID).
pub const UNLOCK_STAGE: f64 = 0.35;

fn alert_nodes(a: &Alert, r: Rect, now: f64) -> Vec<Node> {
    let pad = 14.0;
    let icon = |glyph: Glyph, color: Color| {
        Node::new(
            Key::of(("alert-icon", glyph as u8)),
            Rect::new(r.x + 14.0, r.center_y() - 10.0, 20.0, 20.0),
            Content::Glyph {
                glyph,
                color,
                background: None,
            },
        )
    };
    let label_x = r.x + 42.0;
    let label = |key: &dyn Fn() -> Key, s: String, color: Color, right: f32| Node {
        key: key(),
        frame: Rect::new(label_x, r.y, (right - label_x).max(10.0), r.h),
        content: Content::Text {
            text: s,
            style: TextStyle::Label,
            color,
            align: Align::Leading,
            marquee: false,
        },
        action: None,
    };
    let trailing = |key: &'static str, s: String, color: Color, w: f32| {
        text(
            key,
            Rect::new(r.right() - pad - w, r.y, w, r.h),
            s,
            TextStyle::Label,
            color,
            Align::Trailing,
        )
    };
    let percent = |v: f32| format!("{}%", (v.clamp(0.0, 1.0) * 100.0).round() as i32);
    // Sakelar gaya iPhone (seperti Focus): ikon berwarna di kiri, nama putih, status di kanan
    // berwarna sama saat aktif (abu-abu saat mati).
    let toggle = |glyph: Glyph, accent: Color, title: &str, on: bool| {
        let color = if on { accent } else { Color::DIM };
        let status = capitalized(if on { i18n::s().on } else { i18n::s().off });
        vec![
            icon(glyph, color),
            label(
                &|| Key::of(("alert-label", title)),
                title.to_string(),
                Color::WHITE,
                r.right() - pad - 64.0 - 8.0,
            ),
            trailing("alert-status", status, color, 64.0),
        ]
    };
    let level_bar = |value: f32| {
        Node::new(
            Key::of("alert-level"),
            Rect::new(
                label_x,
                r.center_y() - 8.0,
                r.right() - pad - 46.0 - 8.0 - label_x,
                16.0,
            ),
            Content::Progress {
                value,
                tint: Color::WHITE,
            },
        )
    };
    let battery = |level: f32, color: Color| {
        Node::new(
            Key::of("alert-battery"),
            Rect::new(r.right() - pad - 27.0, r.center_y() - 6.5, 27.0, 13.0),
            Content::Battery { level, color },
        )
    };
    let battery_text = |s: String, color: Color| {
        text(
            "alert-value",
            Rect::new(r.right() - pad - 27.0 - 6.0 - 44.0, r.y, 44.0, r.h),
            s,
            TextStyle::Label,
            color,
            Align::Trailing,
        )
    };

    match &a.kind {
        AlertKind::Volume { level, muted } => {
            let value = if *muted { 0.0 } else { *level };
            let glyph = match value {
                _ if *muted => Glyph::SpeakerMute,
                v if v <= 0.001 => Glyph::Speaker0,
                v if v < 0.34 => Glyph::Speaker1,
                v if v < 0.67 => Glyph::Speaker2,
                _ => Glyph::Speaker3,
            };
            vec![
                icon(glyph, Color::WHITE),
                level_bar(value),
                trailing("alert-value", percent(value), Color::DIM, 46.0),
            ]
        }
        AlertKind::Brightness { level } => vec![
            icon(Glyph::Sun, Color::WHITE),
            level_bar(*level),
            trailing("alert-value", percent(*level), Color::DIM, 46.0),
        ],
        AlertKind::Seek {
            position,
            duration,
            forward,
        } => {
            // Lagu di atas satu jam (podcast, mix) butuh tempat untuk "1:23:45".
            let time_w = if *duration >= 3600.0 { 64.0 } else { 46.0 };
            vec![
                icon(if *forward { Glyph::Next } else { Glyph::Previous }, Color::WHITE),
                Node::new(
                    Key::of("alert-level"),
                    Rect::new(
                        label_x,
                        r.center_y() - 8.0,
                        r.right() - pad - time_w - 8.0 - label_x,
                        16.0,
                    ),
                    Content::Progress {
                        value: (position / duration.max(1.0)).clamp(0.0, 1.0) as f32,
                        tint: Color::WHITE,
                    },
                ),
                trailing("alert-value", format::clock(*position), Color::DIM, time_w),
            ]
        }
        // Gaya "Silent" iPhone: lencana kapsul merah berisi ikon putih + teks status merah.
        AlertKind::Mic { muted: true } => {
            // Ukuran lencana iPhone ±53×23 pt, 9 pt dari tepi kiri.
            let badge = Rect::new(r.x + 9.0, r.center_y() - 12.0, 52.0, 24.0);
            vec![
                Node::new(Key::of("alert-badge"), badge, Content::Pill { color: Color::RED }),
                Node::new(
                    Key::of(("alert-icon", Glyph::MicOff as u8)),
                    Rect::new(badge.center_x() - 9.0, badge.center_y() - 9.0, 18.0, 18.0),
                    Content::Glyph {
                        glyph: Glyph::MicOff,
                        color: Color::WHITE,
                        background: None,
                    },
                ),
                trailing("alert-status", i18n::s().mic_muted.into(), Color::RED, r.w - 84.0),
            ]
        }
        AlertKind::Mic { muted: false } => vec![
            icon(Glyph::Mic, Color::WHITE),
            trailing("alert-status", i18n::s().mic_on.into(), Color::WHITE, r.w - 70.0),
        ],
        AlertKind::OutputDevice { name, headphones } => {
            let (glyph, status) = if *headphones {
                (Glyph::Headphones, i18n::s().device_connected)
            } else {
                (Glyph::Speaker3, i18n::s().device_active)
            };
            vec![
                icon(glyph, Color::WHITE),
                label(
                    &|| Key::of(("alert-label", name)),
                    name.clone(),
                    Color::WHITE,
                    r.right() - pad - 80.0 - 8.0,
                ),
                trailing("alert-status", status.into(), Color::GREEN, 80.0),
            ]
        }
        AlertKind::Power { charging, percent: p } => {
            let level = p.map_or(1.0, |v| v as f32 / 100.0);
            let (color, s) = if *charging {
                (Color::GREEN, i18n::s().charging)
            } else {
                (Color::WHITE, i18n::s().not_charging)
            };
            // iPhone: "Charging" putih di kiri (tanpa ikon), persen + baterai hijau di kanan.
            let mut nodes = vec![
                text(
                    ("alert-label", *charging),
                    Rect::new(r.x + pad + 4.0, r.y, r.w - 2.0 * pad - 4.0 - 84.0, r.h),
                    s.into(),
                    TextStyle::Label,
                    Color::WHITE,
                    Align::Leading,
                ),
                battery(level, color),
            ];
            if let Some(v) = p {
                nodes.push(battery_text(format!("{v}%"), color));
            }
            nodes
        }
        AlertKind::LowBattery { percent: p } => vec![
            label(
                &|| Key::of("alert-label-low"),
                i18n::s().low_battery.into(),
                Color::RED,
                r.right() - pad - 80.0,
            ),
            battery(*p as f32 / 100.0, Color::RED),
            battery_text(format!("{p}%"), Color::RED),
        ]
        .into_iter()
        .map(|mut n| {
            // Tanpa ikon: label mulai dari kiri.
            if let Content::Text { .. } = n.content
                && n.key == Key::of("alert-label-low")
            {
                n.frame.x = r.x + pad + 4.0;
                n.frame.w += 42.0 - pad - 4.0;
            }
            n
        })
        .collect(),
        AlertKind::EnergySaver { on } => {
            let (color, s) = if *on {
                (Color::ORANGE, i18n::s().energy_saver_on)
            } else {
                (Color::DIM, i18n::s().energy_saver_off)
            };
            vec![
                icon(Glyph::Leaf, color),
                label(
                    &|| Key::of(("alert-label", *on)),
                    s.into(),
                    Color::WHITE,
                    r.right() - pad,
                ),
            ]
        }
        AlertKind::Network {
            connected,
            wifi,
            name,
        } => {
            let glyph = match (*connected, *wifi) {
                (true, true) => Glyph::Wifi,
                (true, false) => Glyph::Ethernet,
                (false, _) => Glyph::WifiOff,
            };
            let (title, status, color) = if *connected {
                (
                    if name.is_empty() {
                        i18n::s().network.to_string()
                    } else {
                        name.clone()
                    },
                    i18n::s().connected,
                    Color::GREEN,
                )
            } else {
                (i18n::s().internet.to_string(), i18n::s().disconnected, Color::RED)
            };
            // Muat "Disconnected" (98 DIP) dan "Tersambung" (89 DIP).
            let status_w = 104.0;
            vec![
                icon(glyph, if *connected { Color::WHITE } else { Color::RED }),
                label(
                    &|| Key::of(("alert-label", &title)),
                    title.clone(),
                    Color::WHITE,
                    r.right() - pad - status_w - 8.0,
                ),
                trailing("alert-status", status.into(), color, status_w),
            ]
        }
        AlertKind::Unlocked => {
            let open = now - a.since >= UNLOCK_STAGE;
            let mut nodes = vec![icon(
                if open { Glyph::LockOpen } else { Glyph::LockClosed },
                Color::WHITE,
            )];
            if open {
                nodes.push(label(
                    &|| Key::of("alert-unlocked"),
                    i18n::s().unlocked.into(),
                    Color::WHITE,
                    r.right() - pad,
                ));
            }
            nodes
        }
        AlertKind::KeyLock { key, on } => {
            let (glyph, name) = match key {
                LockKey::Caps => (Glyph::CapsLock, "Caps Lock"),
                LockKey::Num => (Glyph::NumLock, "Num Lock"),
            };
            let state = if *on { i18n::s().on } else { i18n::s().off };
            vec![
                icon(glyph, if *on { Color::WHITE } else { Color::DIM }),
                label(
                    &|| Key::of(("alert-label", *on)),
                    format!("{name} {state}"),
                    Color::WHITE,
                    r.right() - pad,
                ),
            ]
        }
        AlertKind::Notification {
            id,
            app,
            title,
            body,
            icon,
            call,
            ..
        } => notification_nodes(r, *id, app, title, body, *icon, *call),
        AlertKind::Privacy { kind, app } => {
            let (glyph, what) = match kind {
                PrivacyKind::Camera => (Glyph::Camera, i18n::s().camera_in_use),
                PrivacyKind::Microphone => (Glyph::Mic, i18n::s().mic_in_use),
                PrivacyKind::Screen => (Glyph::Screen, i18n::s().screen_recording),
            };
            let color = privacy_color(*kind);
            vec![
                icon(glyph, color),
                label(
                    &|| Key::of(("alert-privacy", *kind as u8)),
                    what.to_string(),
                    Color::WHITE,
                    r.right() - pad - 110.0 - 8.0,
                ),
                trailing("alert-status", app.clone(), Color::DIM, 110.0),
            ]
        }
        AlertKind::Custom {
            title,
            text,
            icon,
            image,
            tint,
        } if !text.is_empty() => custom_banner(r, title, text, *icon, *image, *tint),
        AlertKind::Custom {
            title,
            icon: glyph,
            image,
            tint,
            ..
        } => {
            let mut nodes = Vec::new();
            let frame = Rect::new(r.x + 14.0, r.center_y() - 10.0, 20.0, 20.0);
            match (image, glyph) {
                (Some(id), _) => nodes.push(Node::new(
                    Key::of("alert-icon"),
                    frame,
                    Content::Artwork {
                        id: *id,
                        corner: 0.22,
                    },
                )),
                (None, Some(g)) => nodes.push(icon(*g, *tint)),
                (None, None) => {}
            }
            let x = if nodes.is_empty() { r.x + pad } else { label_x };
            nodes.push(text(
                ("alert-custom", title),
                Rect::new(x, r.y, r.right() - pad - x, r.h),
                title.clone(),
                TextStyle::Label,
                Color::WHITE,
                Align::Leading,
            ));
            nodes
        }
        AlertKind::Notice { text, warning } => vec![
            icon(Glyph::Bell, if *warning { Color::ORANGE } else { Color::WHITE }),
            label(
                &|| Key::of(("alert-notice", text)),
                text.clone(),
                Color::WHITE,
                r.right() - pad,
            ),
        ],
        AlertKind::TuckHint => vec![
            icon(Glyph::ArrowUp, Color::WHITE),
            label(
                &|| Key::of("alert-tuck"),
                i18n::s().tuck_hint.to_string(),
                Color::WHITE,
                r.right() - pad,
            ),
        ],
        AlertKind::Update { version, .. } => vec![
            icon(Glyph::Bell, Color::BLUE),
            label(
                &|| Key::of(("alert-update", version)),
                i18n::update_available(version),
                Color::WHITE,
                r.right() - pad,
            ),
        ],
        AlertKind::Airplane { on } => toggle(Glyph::Airplane, Color::ORANGE, i18n::s().airplane, *on),
        AlertKind::Radio { kind, on } => match kind {
            RadioKind::Bluetooth => toggle(Glyph::Bluetooth, Color::BLUE, i18n::s().bluetooth, *on),
            RadioKind::Wifi => toggle(
                if *on { Glyph::Wifi } else { Glyph::WifiOff },
                Color::BLUE,
                i18n::s().wifi,
                *on,
            ),
        },
        AlertKind::NightLight { on } => toggle(Glyph::NightLight, Color::ORANGE, i18n::s().night_light, *on),
        AlertKind::PowerMode { mode } => {
            let (glyph, color, name) = match mode {
                PowerMode::Efficiency => (Glyph::Leaf, Color::GREEN, i18n::s().power_efficiency),
                PowerMode::Balanced => (Glyph::Gauge, Color::WHITE, i18n::s().power_balanced),
                PowerMode::Performance => (Glyph::Gauge, Color::ORANGE, i18n::s().power_performance),
            };
            vec![
                icon(glyph, color),
                label(
                    &|| Key::of("alert-power-mode"),
                    i18n::s().power_mode.into(),
                    Color::WHITE,
                    r.right() - pad - 120.0 - 8.0,
                ),
                trailing("alert-status", name.into(), color, 120.0),
            ]
        }
        // Seperti "Charging" iPhone: teks putih di kiri, 100% + baterai penuh hijau di kanan.
        AlertKind::BatteryFull => vec![
            text(
                "alert-label",
                Rect::new(r.x + pad + 4.0, r.y, r.w - 2.0 * pad - 4.0 - 84.0, r.h),
                i18n::s().battery_full.into(),
                TextStyle::Label,
                Color::WHITE,
                Align::Leading,
            ),
            battery(1.0, Color::GREEN),
            battery_text("100%".into(), Color::GREEN),
        ],
        // iPhone: bulan berwarna di kiri, status singkat ("On") berwarna sama di kanan.
        AlertKind::Focus { active } => {
            let (color, s) = if *active {
                (Color::INDIGO, i18n::s().on)
            } else {
                (Color::DIM, i18n::s().off)
            };
            let mut status = s.to_string();
            if let Some(first) = status.get(..1) {
                status = first.to_uppercase() + &status[1..];
            }
            vec![
                icon(Glyph::Moon, color),
                trailing("alert-focus", status, color, r.w - 70.0),
            ]
        }
    }
}

fn ring(key: &'static str, frame: Rect, t: TimerView) -> Node {
    let color = if t.ringing { Color::RED } else { Color::ORANGE };
    Node::new(
        Key::of(key),
        frame,
        Content::Ring {
            value: t.fraction,
            color,
        },
    )
}

fn timer_compact(t: TimerView, r: Rect) -> Vec<Node> {
    let color = if t.ringing { Color::RED } else { Color::ORANGE };
    vec![
        ring(
            "timer-ring",
            Rect::new(r.x + 9.0, r.center_y() - 10.0, 20.0, 20.0),
            t,
        ),
        text(
            "timer-time",
            Rect::new(r.right() - 14.0 - 96.0, r.y, 96.0, r.h),
            format::clock(t.remaining.ceil()),
            TextStyle::Counter,
            color,
            Align::Trailing,
        ),
    ]
}

fn timer_expanded(t: TimerView, r: Rect) -> Vec<Node> {
    let close = (Glyph::Close, Color::WHITE, Color::FILL, Action::TimerCancel);
    let (label, color, left) = if t.ringing {
        // Ulangi (oranye) + hentikan (abu-abu), seperti alarm timer iPhone.
        (
            i18n::s().timer_done,
            Color::RED,
            (
                Glyph::Repeat,
                Color::ORANGE,
                Color::ORANGE.with_alpha(0.18),
                Action::TimerRepeat,
            ),
        )
    } else {
        let glyph = if t.running { Glyph::Pause } else { Glyph::Play };
        (
            i18n::s().timer,
            Color::ORANGE,
            (
                glyph,
                Color::ORANGE,
                Color::ORANGE.with_alpha(0.18),
                Action::TimerToggle,
            ),
        )
    };
    clock_banner(
        r,
        "timer",
        label,
        color,
        format::clock(t.remaining.ceil()),
        color,
        left,
        close,
    )
}

/// Huruf pertama kapital ("aktif" → "Aktif").
fn capitalized(s: &str) -> String {
    let mut c = s.chars();
    c.next()
        .map_or_else(String::new, |f| f.to_uppercase().chain(c).collect())
}

/// Inisial kontak gaya iOS: huruf pertama kata pertama & terakhir ("Andi Nugroho" → "AN").
/// `None` bila nama tidak berisi huruf (mis. nomor telepon).
pub fn initials(name: &str) -> Option<String> {
    let words: Vec<char> = name
        .split_whitespace()
        .filter_map(|w| w.chars().find(|c| c.is_alphabetic()))
        .collect();
    let first = *words.first()?;
    let mut s: String = first.to_uppercase().collect();
    if words.len() > 1 {
        s.extend(words[words.len() - 1].to_uppercase());
    }
    Some(s)
}

fn notification_nodes(
    r: Rect,
    id: u32,
    app: &str,
    title: &str,
    body: &str,
    icon: Option<u64>,
    call: bool,
) -> Vec<Node> {
    // Banner iPhone: avatar ±48 pt di tengah vertikal, label abu-abu kecil, nama besar putih.
    let pad = 15.0;
    let art = Rect::new(r.x + pad, r.center_y() - 24.0, 48.0, 48.0);
    let x = art.right() + 12.0;
    let mut nodes = Vec::new();
    if call {
        // Panggilan masuk: ikon telepon hijau, tombol buka app.
        nodes.push(Node::new(
            Key::of(("notif-icon", id)),
            art,
            // Seperti iOS: avatar inisial penelepon; nomor tanpa nama → ikon telepon.
            match initials(title) {
                Some(initials) => Content::Monogram { initials },
                None => Content::Glyph {
                    glyph: Glyph::Phone,
                    color: Color::GREEN,
                    background: Some(Color::GREEN.with_alpha(0.2)),
                },
            },
        ));
        // Tombol iPhone: tolak (merah) lalu angkat (hijau), 50 pt, jarak 11 pt.
        let button = Rect::new(r.right() - pad - 50.0, r.center_y() - 25.0, 50.0, 50.0);
        let decline = Rect::new(button.x - 11.0 - 50.0, button.y, 50.0, 50.0);
        nodes.push(
            Node::new(
                Key::of(("notif-decline", id)),
                decline,
                Content::Glyph {
                    glyph: Glyph::PhoneDown,
                    color: Color::WHITE,
                    background: Some(Color::RED),
                },
            )
            .action(Some(Action::DismissNotification)),
        );
        nodes.push(
            Node::new(
                Key::of(("notif-answer", id)),
                button,
                Content::Glyph {
                    glyph: Glyph::Phone,
                    color: Color::WHITE,
                    background: Some(Color::GREEN),
                },
            )
            .action(Some(Action::OpenNotification)),
        );
        let w = decline.x - 10.0 - x;
        nodes.push(text(
            ("notif-app", id),
            Rect::new(x, r.y + 17.0, w, 18.0),
            i18n::call_from(app),
            TextStyle::Subtitle,
            Color::DIM,
            Align::Leading,
        ));
        nodes.push(text(
            ("notif-title", id),
            Rect::new(x, r.y + 37.0, w, 24.0),
            title.to_string(),
            TextStyle::Title,
            Color::WHITE,
            Align::Leading,
        ));
        return nodes;
    }
    match icon {
        Some(icon) => nodes.push(Node::new(
            Key::of(("notif-icon", id)),
            art,
            Content::Artwork {
                id: icon,
                corner: 0.22,
            },
        )),
        None => nodes.push(Node::new(
            Key::of(("notif-icon", id)),
            art,
            Content::Glyph {
                glyph: Glyph::Bell,
                color: Color::WHITE,
                background: Some(Color::WHITE.with_alpha(0.14)),
            },
        )),
    }
    let w = r.right() - pad - x;
    nodes.push(text(
        ("notif-app", id),
        Rect::new(x, r.y + 10.0, w, 16.0),
        app.to_string(),
        TextStyle::Time,
        Color::DIM,
        Align::Leading,
    ));
    nodes.push(text(
        ("notif-title", id),
        Rect::new(x, r.y + 26.0, w, 22.0),
        title.to_string(),
        TextStyle::Title,
        Color::WHITE,
        Align::Leading,
    ));
    if !body.is_empty() {
        nodes.push(text(
            ("notif-body", id),
            Rect::new(x, r.y + 48.0, w, 19.0),
            body.to_string(),
            TextStyle::Subtitle,
            Color::new(1.0, 1.0, 1.0, 0.75),
            Align::Leading,
        ));
    }
    // Seluruh banner bisa diklik untuk membuka app.
    for n in &mut nodes {
        n.action = Some(Action::OpenNotification);
    }
    nodes
}

/// Hotspot seluler (seperti Personal Hotspot iPhone): cincin hijau di kiri, jumlah perangkat di
/// kanan.
fn hotspot_compact(h: HotspotView, r: Rect) -> Vec<Node> {
    let mut nodes = vec![Node::new(
        Key::of("hotspot-icon"),
        Rect::new(r.x + 10.0, r.center_y() - 11.0, 22.0, 22.0),
        Content::Glyph {
            glyph: Glyph::Hotspot,
            color: Color::GREEN,
            background: None,
        },
    )];
    if h.clients > 0 {
        nodes.push(text(
            "hotspot-count",
            Rect::new(r.right() - 16.0 - 40.0, r.y, 40.0, r.h),
            h.clients.to_string(),
            TextStyle::Counter,
            Color::GREEN,
            Align::Trailing,
        ));
    }
    nodes
}

/// Kartu hotspot: ikon dalam lingkaran hijau, nama, dan jumlah perangkat. Ketuk = buka
/// pengaturan hotspot Windows.
fn hotspot_expanded(h: HotspotView, r: Rect) -> Vec<Node> {
    let pad = 21.0;
    let icon = Rect::new(r.x + pad, r.center_y() - 26.0, 52.0, 52.0);
    let x = icon.right() + 14.0;
    let w = r.right() - pad - x;
    let mut nodes = vec![
        Node::new(
            Key::of("hotspot-icon"),
            icon,
            Content::Glyph {
                glyph: Glyph::Hotspot,
                color: Color::GREEN,
                background: Some(Color::GREEN.with_alpha(0.18)),
            },
        ),
        text(
            "hotspot-title",
            Rect::new(x, r.center_y() - 22.0, w, 22.0),
            i18n::s().hotspot.into(),
            TextStyle::Title,
            Color::WHITE,
            Align::Leading,
        ),
        text(
            "hotspot-sub",
            Rect::new(x, r.center_y() + 1.0, w, 22.0),
            if h.clients > 0 {
                i18n::devices_connected(h.clients)
            } else {
                i18n::s().hotspot_idle.into()
            },
            TextStyle::Subtitle,
            Color::DIM,
            Align::Leading,
        ),
    ];
    for n in &mut nodes {
        n.action = Some(Action::OpenHotspotSettings);
    }
    nodes
}

fn shelf_compact(files: &[ShelfFileView], r: Rect) -> Vec<Node> {
    vec![
        Node::new(
            Key::of("shelf-icon"),
            Rect::new(r.x + 10.0, r.center_y() - 10.0, 20.0, 20.0),
            Content::Glyph {
                glyph: Glyph::Tray,
                color: Color::WHITE,
                background: None,
            },
        ),
        text(
            "shelf-count",
            Rect::new(r.right() - 14.0 - 100.0, r.y, 100.0, r.h),
            i18n::files(files.len()),
            TextStyle::Label,
            Color::DIM,
            Align::Trailing,
        ),
    ]
}

/// Maksimal file yang digambar sebagai ubin; sisanya ditulis "+N".
pub const SHELF_TILES: usize = 5;

fn shelf_expanded(files: &[ShelfFileView], r: Rect) -> Vec<Node> {
    let pad = 20.0;
    if files.is_empty() {
        // File sedang diseret di atas island.
        return vec![
            Node::new(
                Key::of("shelf-icon"),
                Rect::new(r.center_x() - 18.0, r.y + 34.0, 36.0, 36.0),
                Content::Glyph {
                    glyph: Glyph::Tray,
                    color: Color::WHITE,
                    background: None,
                },
            ),
            text(
                "shelf-label",
                Rect::new(r.x + pad, r.y + 84.0, r.w - 2.0 * pad, 20.0),
                i18n::s().drop_files_here.into(),
                TextStyle::Label,
                Color::DIM,
                Align::Center,
            ),
        ];
    }
    let mut nodes = vec![text(
        "shelf-label",
        Rect::new(r.x + pad, r.y + 14.0, 200.0, 18.0),
        i18n::shelf_title(files.len()),
        TextStyle::Label,
        Color::DIM,
        Align::Leading,
    )];
    // Tombol bagikan (QR untuk HP) & kosongkan, kanan atas.
    let size = 30.0;
    nodes.push(
        Node::new(
            Key::of("shelf-share"),
            Rect::new(r.right() - pad - size * 2.0 - 8.0, r.y + 9.0, size, size),
            Content::Glyph {
                glyph: Glyph::Share,
                color: Color::WHITE,
                background: Some(Color::FILL),
            },
        )
        .action(Some(Action::ShelfShare)),
    );
    nodes.push(
        Node::new(
            Key::of("shelf-clear"),
            Rect::new(r.right() - pad - size, r.y + 9.0, size, size),
            Content::Glyph {
                glyph: Glyph::Close,
                color: Color::WHITE,
                background: Some(Color::FILL),
            },
        )
        .action(Some(Action::ShelfClear)),
    );
    // Ukuran tile mengikuti lebar kartu dengan jarak tetap, agar label nama tidak bertumpuk.
    let gap = 10.0;
    let tile = (r.w - 2.0 * pad - gap * (SHELF_TILES - 1) as f32) / SHELF_TILES as f32;
    let top = r.y + 48.0;
    for (i, f) in files.iter().take(SHELF_TILES).enumerate() {
        let x = r.x + pad + i as f32 * (tile + gap);
        let icon = Rect::new(x + 6.0, top, tile - 12.0, tile - 12.0);
        let content = if f.has_icon {
            Content::Artwork {
                id: f.id,
                corner: 0.12,
            }
        } else {
            Content::Glyph {
                glyph: Glyph::Document,
                color: Color::WHITE,
                background: None,
            }
        };
        nodes.push(
            Node::new(Key::of(("shelf-file", f.id)), icon, content).action(Some(Action::ShelfFile(i as u8))),
        );
        let more = i == SHELF_TILES - 1 && files.len() > SHELF_TILES;
        let name = if more {
            i18n::more(files.len() - SHELF_TILES + 1)
        } else {
            f.name.clone()
        };
        nodes.push(text(
            ("shelf-name", f.id),
            Rect::new(x - gap / 2.0 + 1.0, top + tile - 8.0, tile + gap - 2.0, 16.0),
            name,
            TextStyle::Time,
            Color::DIM,
            Align::Center,
        ));
    }
    nodes
}

/// Satu wilayah aktivitas API yang siap digambar (lihat `island_ipc::Slot`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SlotView {
    pub glyph: Option<Glyph>,
    /// Id gambar (sudah diunggah renderer).
    pub image: Option<u64>,
    pub text: Option<String>,
    /// 0..1 → cincin progress.
    pub ring: Option<f32>,
    pub color: Option<Color>,
}

impl SlotView {
    pub fn is_empty(&self) -> bool {
        self.glyph.is_none() && self.image.is_none() && self.text.is_none() && self.ring.is_none()
    }
}

/// Aktivitas dari API, versi tampilan.
#[derive(Clone, Debug, PartialEq)]
pub struct ExternalView {
    pub handle: u16,
    pub tint: Color,
    pub compact_leading: SlotView,
    pub compact_trailing: SlotView,
    pub minimal: SlotView,
    pub leading: SlotView,
    pub trailing: SlotView,
    pub title: String,
    pub subtitle: String,
    pub bottom_text: String,
    pub progress: Option<f32>,
    pub buttons: Vec<String>,
}

/// Node untuk satu slot: gambar, teks, cincin (+ ikon di dalamnya), atau ikon.
fn slot_nodes(
    key: impl Hash + Copy,
    slot: &SlotView,
    square: Rect,
    text_frame: Rect,
    style: TextStyle,
    align: Align,
    tint: Color,
) -> Vec<Node> {
    let color = slot.color.unwrap_or(tint);
    if let Some(id) = slot.image {
        return vec![Node::new(
            Key::of((key, "img")),
            square,
            Content::Artwork { id, corner: 0.22 },
        )];
    }
    if let Some(text) = &slot.text {
        return vec![text_node(
            (key, "txt"),
            text_frame,
            text.clone(),
            style,
            color,
            align,
        )];
    }
    let mut nodes = Vec::new();
    if let Some(value) = slot.ring {
        nodes.push(Node::new(
            Key::of((key, "ring")),
            square,
            Content::Ring { value, color },
        ));
    }
    if let Some(glyph) = slot.glyph {
        let frame = if slot.ring.is_some() {
            square.inflate(-square.w * 0.28)
        } else {
            square
        };
        let color = if slot.ring.is_some() { Color::WHITE } else { color };
        nodes.push(Node::new(
            Key::of((key, "icon")),
            frame,
            Content::Glyph {
                glyph,
                color,
                background: None,
            },
        ));
    }
    nodes
}

fn text_node(key: impl Hash, frame: Rect, s: String, style: TextStyle, color: Color, align: Align) -> Node {
    text(key, frame, s, style, color, align)
}

fn external_compact(e: &ExternalView, r: Rect) -> Vec<Node> {
    let h = e.handle;
    let mut nodes = slot_nodes(
        ("x-cl", h),
        &e.compact_leading,
        Rect::new(r.x + 8.0, r.center_y() - 11.0, 22.0, 22.0),
        Rect::new(r.x + 12.0, r.y, 70.0, r.h),
        TextStyle::Label,
        Align::Leading,
        e.tint,
    );
    nodes.extend(slot_nodes(
        ("x-ct", h),
        &e.compact_trailing,
        Rect::new(r.right() - 12.0 - 22.0, r.center_y() - 11.0, 22.0, 22.0),
        Rect::new(r.right() - 14.0 - 120.0, r.y, 120.0, r.h),
        TextStyle::Counter,
        Align::Trailing,
        e.tint,
    ));
    nodes
}

fn external_expanded(e: &ExternalView, r: Rect) -> Vec<Node> {
    let h = e.handle;
    let pad = 20.0;
    let mut nodes = Vec::new();
    let leading = Rect::new(r.x + pad, r.y + 18.0, 48.0, 48.0);
    let text_x = if e.leading.is_empty() {
        r.x + pad
    } else {
        let mut lead = slot_nodes(
            ("x-el", h),
            &e.leading,
            leading,
            Rect::new(leading.x, leading.y, 60.0, 48.0),
            TextStyle::Title,
            Align::Leading,
            e.tint,
        );
        for n in &mut lead {
            n.action = Some(Action::ExternalOpen(h));
            // Ikon tunggal diberi latar bulat berwarna aksen (seperti ikon app di iPhone).
            if let Content::Glyph {
                background, color, ..
            } = &mut n.content
                && e.leading.ring.is_none()
            {
                *background = Some(color.with_alpha(0.18));
            }
        }
        nodes.extend(lead);
        leading.right() + 14.0
    };
    // Ruang teks kanan sesuai panjang teksnya (Counter ±11 DIP per karakter), bukan selalu 110:
    // "62%" cukup ±42 DIP sehingga judul tidak terpotong terlalu dini.
    let trailing_w = e.trailing.text.as_ref().map_or(34.0, |t| {
        (t.chars().count() as f32 * 11.0 + 8.0).clamp(34.0, 110.0)
    });
    let text_right = if e.trailing.is_empty() {
        r.right() - pad
    } else {
        nodes.extend(slot_nodes(
            ("x-et", h),
            &e.trailing,
            Rect::new(r.right() - pad - 34.0, r.y + 20.0, 34.0, 34.0),
            Rect::new(r.right() - pad - trailing_w, r.y + 18.0, trailing_w, 26.0),
            TextStyle::Counter,
            Align::Trailing,
            e.tint,
        ));
        r.right() - pad - trailing_w - 10.0
    };
    let text_w = (text_right - text_x).max(20.0);
    if !e.title.is_empty() {
        nodes.push(
            text(
                ("x-title", h),
                Rect::new(text_x, r.y + 20.0, text_w, 22.0),
                e.title.clone(),
                TextStyle::Title,
                Color::WHITE,
                Align::Leading,
            )
            .action(Some(Action::ExternalOpen(h))),
        );
    }
    if !e.subtitle.is_empty() {
        nodes.push(text(
            ("x-sub", h),
            Rect::new(text_x, r.y + 44.0, text_w, 20.0),
            e.subtitle.clone(),
            TextStyle::Subtitle,
            Color::DIM,
            Align::Leading,
        ));
    }
    let row = r.y + 78.0;
    match (e.progress, e.bottom_text.is_empty()) {
        (Some(value), empty) => {
            let text_w = if empty { 0.0 } else { 72.0 };
            nodes.push(Node::new(
                Key::of(("x-progress", h)),
                Rect::new(r.x + pad, row, r.w - 2.0 * pad - text_w, 22.0),
                Content::Progress { value, tint: e.tint },
            ));
            if !empty {
                nodes.push(text(
                    ("x-bottom", h),
                    Rect::new(r.right() - pad - 64.0, row, 64.0, 22.0),
                    e.bottom_text.clone(),
                    TextStyle::Time,
                    Color::DIM,
                    Align::Trailing,
                ));
            }
        }
        (None, false) => nodes.push(text(
            ("x-bottom", h),
            Rect::new(r.x + pad, row, r.w - 2.0 * pad, 22.0),
            e.bottom_text.clone(),
            TextStyle::Body,
            Color::DIM,
            Align::Leading,
        )),
        (None, true) => {}
    }
    let n = e.buttons.len().min(3);
    if n > 0 {
        let gap = 10.0;
        let w = (r.w - 2.0 * pad - gap * (n - 1) as f32) / n as f32;
        let y = r.bottom() - 14.0 - 32.0;
        for (i, label) in e.buttons.iter().take(3).enumerate() {
            let frame = Rect::new(r.x + pad + i as f32 * (w + gap), y, w, 32.0);
            nodes.push(
                Node::new(
                    Key::of(("x-btn", h, i)),
                    frame,
                    Content::Pill {
                        color: e.tint.with_alpha(0.28),
                    },
                )
                .action(Some(Action::ExternalButton {
                    handle: h,
                    button: i as u8,
                })),
            );
            nodes.push(text(
                ("x-btn-label", h, i),
                frame,
                label.clone(),
                TextStyle::Label,
                Color::WHITE,
                Align::Center,
            ));
        }
    }
    nodes
}

/// Banner alert dari API: ikon/gambar 48 px, judul, teks.
fn custom_banner(
    r: Rect,
    title: &str,
    body: &str,
    glyph: Option<Glyph>,
    image: Option<u64>,
    tint: Color,
) -> Vec<Node> {
    let pad = 14.0;
    let art = Rect::new(r.x + pad, r.y + 14.0, 48.0, 48.0);
    let mut nodes = Vec::new();
    match (image, glyph) {
        (Some(id), _) => nodes.push(Node::new(
            Key::of("custom-icon"),
            art,
            Content::Artwork { id, corner: 0.22 },
        )),
        (None, Some(g)) => nodes.push(Node::new(
            Key::of("custom-icon"),
            art,
            Content::Glyph {
                glyph: g,
                color: tint,
                background: Some(tint.with_alpha(0.18)),
            },
        )),
        (None, None) => {}
    }
    let x = if nodes.is_empty() {
        r.x + pad + 4.0
    } else {
        art.right() + 12.0
    };
    let w = r.right() - pad - x;
    nodes.push(text(
        ("custom-title", title),
        Rect::new(x, r.y + 16.0, w, 20.0),
        title.to_string(),
        TextStyle::Label,
        Color::WHITE,
        Align::Leading,
    ));
    nodes.push(text(
        ("custom-body", body),
        Rect::new(x, r.y + 38.0, w, 20.0),
        body.to_string(),
        TextStyle::Body,
        Color::new(1.0, 1.0, 1.0, 0.75),
        Align::Leading,
    ));
    nodes
}

fn artwork(m: &MediaSnapshot, frame: Rect, corner: f32, vm: &ViewModel) -> Node {
    match &m.artwork {
        Some(a) => Node::new(
            Key::of(("art", a.id)),
            frame,
            Content::Artwork { id: a.id, corner },
        ),
        None => Node::new(
            Key::of("art-placeholder"),
            frame,
            Content::Glyph {
                glyph: Glyph::Music,
                color: vm.media_tint(),
                background: Some(Color::WHITE.with_alpha(0.14)),
            },
        ),
    }
}

fn bars(vm: &ViewModel, frame: Rect, active: bool) -> Node {
    Node::new(
        Key::of("bars"),
        frame,
        Content::Bars {
            tint: vm.media_tint(),
            active,
        },
    )
}

fn text(key: impl Hash, frame: Rect, text: String, style: TextStyle, color: Color, align: Align) -> Node {
    Node::new(
        Key::of(key),
        frame,
        Content::Text {
            text,
            style,
            color,
            align,
            marquee: false,
        },
    )
}

trait Marquee {
    fn marquee(self) -> Self;
}

impl Marquee for Node {
    fn marquee(mut self) -> Self {
        if let Content::Text { marquee, .. } = &mut self.content {
            *marquee = true;
        }
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::media::sample;
    use crate::{PlaybackStatus, ShapeTarget};

    fn vm(m: &MediaSnapshot) -> ViewModel<'_> {
        ViewModel {
            media: Some(m),
            now_unix: 1_000.0,
            scrub: None,
            stopwatch: None,
            timer: None,
            shelf: None,
            privacy: None,
            externals: &[],
            hotspot: None,
            send: None,
            alert: None,
            now: 0.0,
        }
    }

    fn all_presentations() -> Vec<Presentation> {
        use ActivityKind::*;
        vec![
            Presentation::Compact(Media),
            Presentation::Expanded(Media),
            Presentation::Compact(Stopwatch),
            Presentation::Expanded(Stopwatch),
            Presentation::Split {
                primary: Media,
                secondary: Stopwatch,
            },
            Presentation::Split {
                primary: Stopwatch,
                secondary: Media,
            },
        ]
    }

    #[test]
    fn nodes_stay_inside_their_shape() {
        let m = sample(PlaybackStatus::Playing);
        let mut model = vm(&m);
        model.stopwatch = Some(StopwatchView {
            elapsed: 3725.5,
            running: true,
        });
        for p in all_presentations() {
            let target = ShapeTarget::for_presentation(p);
            let area = target.bounds().inflate(0.5);
            for n in build(p, &target, &model) {
                let f = n.frame;
                assert!(
                    area.contains(f.x, f.y) && area.contains(f.right(), f.bottom()),
                    "{p:?}: node {:?} di luar bentuk {area:?}",
                    n.content
                );
            }
        }
    }

    #[test]
    fn artwork_and_bars_are_matched_between_compact_and_expanded() {
        let m = sample(PlaybackStatus::Playing);
        let model = vm(&m);
        let keys = |p| {
            build(p, &ShapeTarget::for_presentation(p), &model)
                .into_iter()
                .map(|n| n.key)
                .collect::<Vec<_>>()
        };
        let compact = keys(Presentation::Compact(ActivityKind::Media));
        let expanded = keys(Presentation::Expanded(ActivityKind::Media));
        for k in &compact {
            assert!(
                expanded.contains(k),
                "elemen compact harus ikut berpindah ke expanded"
            );
        }
    }

    #[test]
    fn play_pause_button_changes_key_with_state() {
        let playing = sample(PlaybackStatus::Playing);
        let paused = sample(PlaybackStatus::Paused);
        let p = Presentation::Expanded(ActivityKind::Media);
        let t = ShapeTarget::for_presentation(p);
        let toggle = |m: &MediaSnapshot| {
            build(p, &t, &vm(m))
                .into_iter()
                .find(|n| n.action == Some(Action::MediaToggle))
                .map(|n| n.key)
        };
        assert_ne!(toggle(&playing), toggle(&paused));
    }

    #[test]
    fn disabled_controls_have_no_action() {
        let mut m = sample(PlaybackStatus::Playing);
        m.can_next = false;
        m.can_seek = false;
        let p = Presentation::Expanded(ActivityKind::Media);
        let nodes = build(p, &ShapeTarget::for_presentation(p), &vm(&m));
        assert!(!nodes.iter().any(|n| n.action == Some(Action::MediaNext)));
        assert!(!nodes.iter().any(|n| n.action == Some(Action::MediaSeek)));
        assert!(nodes.iter().any(|n| n.action == Some(Action::MediaPrevious)));
    }
}

#[cfg(test)]
mod alert_tests {
    use super::*;
    use crate::{AlertSize, LockKey};

    fn all_alerts() -> Vec<AlertKind> {
        vec![
            AlertKind::Volume {
                level: 0.5,
                muted: false,
            },
            AlertKind::Volume {
                level: 0.5,
                muted: true,
            },
            AlertKind::Brightness { level: 0.8 },
            AlertKind::Seek {
                position: 4980.0,
                duration: 7200.0,
                forward: true,
            },
            AlertKind::Mic { muted: true },
            AlertKind::TuckHint,
            AlertKind::OutputDevice {
                name: "WH-1000XM4 dengan nama yang panjang sekali".into(),
                headphones: true,
            },
            AlertKind::Power {
                charging: true,
                percent: Some(76),
            },
            AlertKind::Power {
                charging: false,
                percent: None,
            },
            AlertKind::LowBattery { percent: 10 },
            AlertKind::EnergySaver { on: true },
            AlertKind::Network {
                connected: true,
                wifi: true,
                name: "Rumah".into(),
            },
            AlertKind::Network {
                connected: false,
                wifi: false,
                name: String::new(),
            },
            AlertKind::Unlocked,
            AlertKind::KeyLock {
                key: LockKey::Caps,
                on: true,
            },
            AlertKind::Airplane { on: true },
            AlertKind::Airplane { on: false },
            AlertKind::Radio {
                kind: RadioKind::Bluetooth,
                on: true,
            },
            AlertKind::Radio {
                kind: RadioKind::Wifi,
                on: false,
            },
            AlertKind::NightLight { on: true },
            AlertKind::PowerMode {
                mode: PowerMode::Performance,
            },
            AlertKind::PowerMode {
                mode: PowerMode::Efficiency,
            },
            AlertKind::BatteryFull,
            AlertKind::Update {
                version: "10.20.30-beta.4".into(),
                url: "https://github.com/febriosein/rust-island/releases/tag/v10.20.30-beta.4".into(),
            },
        ]
    }

    #[test]
    fn alert_nodes_fit_inside_pill() {
        for kind in all_alerts() {
            let alert = Alert::new(kind.clone(), 0.0);
            let p = Presentation::Alert(kind.size());
            let target = ShapeTarget::for_presentation(p);
            let vm = ViewModel {
                media: None,
                now_unix: 0.0,
                scrub: None,
                stopwatch: None,
                timer: None,
                shelf: None,
                privacy: None,
                externals: &[],
                hotspot: None,
                send: None,
                alert: Some(&alert),
                now: 1.0,
            };
            let nodes = build(p, &target, &vm);
            assert!(!nodes.is_empty(), "{kind:?}");
            let area = target.pill_rect().inflate(0.5);
            for n in nodes {
                let f = n.frame;
                assert!(
                    f.w > 0.0 && area.contains(f.x, f.y) && area.contains(f.right(), f.bottom()),
                    "{kind:?}: {f:?}"
                );
            }
        }
        assert_eq!(AlertKind::Unlocked.size(), AlertSize::Small);
    }

    #[test]
    fn unlock_opens_after_stage() {
        let alert = Alert::new(AlertKind::Unlocked, 10.0);
        let p = Presentation::Alert(AlertSize::Small);
        let t = ShapeTarget::for_presentation(p);
        let glyph_at = |now| {
            let vm = ViewModel {
                media: None,
                now_unix: 0.0,
                scrub: None,
                stopwatch: None,
                timer: None,
                shelf: None,
                privacy: None,
                externals: &[],
                hotspot: None,
                send: None,
                alert: Some(&alert),
                now,
            };
            build(p, &t, &vm).into_iter().find_map(|n| match n.content {
                Content::Glyph { glyph, .. } => Some(glyph),
                _ => None,
            })
        };
        assert_eq!(glyph_at(10.1), Some(Glyph::LockClosed));
        assert_eq!(glyph_at(10.5), Some(Glyph::LockOpen));
    }

    #[test]
    fn volume_updates_keep_keys_stable() {
        let p = Presentation::Alert(AlertSize::Large);
        let t = ShapeTarget::for_presentation(p);
        let keys = |level| {
            let alert = Alert::new(AlertKind::Volume { level, muted: false }, 0.0);
            let vm = ViewModel {
                media: None,
                now_unix: 0.0,
                scrub: None,
                stopwatch: None,
                timer: None,
                shelf: None,
                privacy: None,
                externals: &[],
                hotspot: None,
                send: None,
                alert: Some(&alert),
                now: 0.0,
            };
            build(p, &t, &vm).into_iter().map(|n| n.key).collect::<Vec<_>>()
        };
        // Level dalam rentang ikon yang sama → semua key sama (update di tempat).
        assert_eq!(keys(0.70), keys(0.72));
    }
}

#[cfg(test)]
mod timer_tests {
    use super::*;

    fn vm(t: TimerView) -> ViewModel<'static> {
        ViewModel {
            media: None,
            now_unix: 0.0,
            scrub: None,
            stopwatch: None,
            timer: Some(t),
            shelf: None,
            privacy: None,
            externals: &[],
            hotspot: None,
            send: None,
            alert: None,
            now: 0.0,
        }
    }

    #[test]
    fn timer_layouts_fit_and_switch_buttons_when_ringing() {
        let running = TimerView {
            remaining: 299.4,
            fraction: 0.99,
            running: true,
            ringing: false,
        };
        let ringing = TimerView {
            remaining: 0.0,
            fraction: 0.0,
            running: true,
            ringing: true,
        };
        for t in [running, ringing] {
            for p in [
                Presentation::Compact(ActivityKind::Timer),
                Presentation::Expanded(ActivityKind::Timer),
                Presentation::Split {
                    primary: ActivityKind::Timer,
                    secondary: ActivityKind::Timer,
                },
            ] {
                let target = ShapeTarget::for_presentation(p);
                let area = target.bounds().inflate(0.5);
                for n in build(p, &target, &vm(t)) {
                    let f = n.frame;
                    assert!(
                        area.contains(f.x, f.y) && area.contains(f.right(), f.bottom()),
                        "{p:?} {f:?}"
                    );
                }
            }
        }
        let p = Presentation::Expanded(ActivityKind::Timer);
        let t = ShapeTarget::for_presentation(p);
        let actions = |v| {
            build(p, &t, &vm(v))
                .into_iter()
                .filter_map(|n| n.action)
                .collect::<Vec<_>>()
        };
        assert_eq!(actions(running), vec![Action::TimerToggle, Action::TimerCancel]);
        assert_eq!(actions(ringing), vec![Action::TimerRepeat, Action::TimerCancel]);
    }

    #[test]
    fn remaining_time_rounds_up_like_a_real_timer() {
        let t = TimerView {
            remaining: 299.4,
            fraction: 0.99,
            running: true,
            ringing: false,
        };
        let p = Presentation::Compact(ActivityKind::Timer);
        let nodes = build(p, &ShapeTarget::for_presentation(p), &vm(t));
        let text = nodes.iter().find_map(|n| match &n.content {
            Content::Text { text, .. } => Some(text.clone()),
            _ => None,
        });
        assert_eq!(text.as_deref(), Some("5:00"));
    }
}

#[cfg(test)]
mod phase5_tests {
    use super::*;
    use crate::{AlertSize, PrivacyKind};

    pub(super) fn base() -> ViewModel<'static> {
        ViewModel {
            media: None,
            now_unix: 0.0,
            scrub: None,
            stopwatch: None,
            timer: None,
            shelf: None,
            privacy: None,
            externals: &[],
            hotspot: None,
            send: None,
            alert: None,
            now: 1.0,
        }
    }

    pub(super) fn fits(p: Presentation, vm: &ViewModel) {
        let target = ShapeTarget::for_presentation(p);
        let area = target.bounds().inflate(0.5);
        for n in build(p, &target, vm) {
            if n.key == Key::of("privacy-dot") {
                continue;
            }
            let f = n.frame;
            assert!(
                area.contains(f.x, f.y) && area.contains(f.right(), f.bottom()),
                "{p:?}: {:?} {f:?}",
                n.content
            );
        }
    }

    #[test]
    fn banners_and_privacy_alerts_fit() {
        for kind in [
            AlertKind::Notification {
                id: 7,
                app_id: "Chrome".into(),
                app: "WhatsApp".into(),
                title: "Budi".into(),
                body: "Sudah sampai? Pesan yang cukup panjang untuk dipotong".into(),
                icon: Some(1),
                call: false,
            },
            AlertKind::Notification {
                id: 8,
                app_id: "Teams".into(),
                app: "Teams".into(),
                title: "Rapat tim".into(),
                body: String::new(),
                icon: None,
                call: true,
            },
            AlertKind::Privacy {
                kind: PrivacyKind::Camera,
                app: "Zoom".into(),
            },
            AlertKind::Privacy {
                kind: PrivacyKind::Screen,
                app: "OBS".into(),
            },
            AlertKind::Focus { active: true },
        ] {
            let alert = Alert::new(kind.clone(), 0.0);
            let mut vm = base();
            vm.alert = Some(&alert);
            fits(Presentation::Alert(kind.size()), &vm);
        }
        assert_eq!(
            AlertKind::Notification {
                id: 1,
                app_id: String::new(),
                app: String::new(),
                title: String::new(),
                body: String::new(),
                icon: None,
                call: false
            }
            .size(),
            AlertSize::Banner
        );
    }

    #[test]
    fn shelf_views_fit_and_cap_tiles() {
        let files: Vec<ShelfFileView> = (0..8)
            .map(|i| ShelfFileView {
                id: i,
                name: format!("file-{i}.pdf"),
                has_icon: i % 2 == 0,
            })
            .collect();
        let mut vm = base();
        vm.shelf = Some(&files);
        for p in [
            Presentation::Compact(ActivityKind::Shelf),
            Presentation::Expanded(ActivityKind::Shelf),
        ] {
            fits(p, &vm);
        }
        let p = Presentation::Expanded(ActivityKind::Shelf);
        let nodes = build(p, &ShapeTarget::for_presentation(p), &vm);
        let tiles = nodes
            .iter()
            .filter(|n| matches!(n.action, Some(Action::ShelfFile(_))))
            .count();
        assert_eq!(tiles, SHELF_TILES);
        assert!(
            nodes
                .iter()
                .any(|n| matches!(&n.content, Content::Text { text, .. } if text == "+4 lagi"))
        );
    }

    fn overlaps(a: Rect, b: Rect) -> bool {
        a.x < b.right() - 0.5 && b.x < a.right() - 0.5 && a.y < b.bottom() - 0.5 && b.y < a.bottom() - 0.5
    }

    #[test]
    fn caller_initials_like_ios_contacts() {
        assert_eq!(initials("Andi"), Some("A".into()));
        assert_eq!(initials("andi nugroho"), Some("AN".into()));
        assert_eq!(initials("Budi Santoso Putra"), Some("BP".into()));
        assert_eq!(initials("+62 812-3456-789"), None);
        assert_eq!(initials(""), None);
    }

    #[test]
    fn hotspot_views_fit_and_open_settings() {
        let mut vm = base();
        vm.hotspot = Some(HotspotView { clients: 2 });
        for p in [
            Presentation::Compact(ActivityKind::Hotspot),
            Presentation::Expanded(ActivityKind::Hotspot),
            Presentation::Split {
                primary: ActivityKind::Media,
                secondary: ActivityKind::Hotspot,
            },
        ] {
            fits(p, &vm);
        }
        let p = Presentation::Expanded(ActivityKind::Hotspot);
        let nodes = build(p, &ShapeTarget::for_presentation(p), &vm);
        assert!(
            nodes
                .iter()
                .all(|n| n.action == Some(Action::OpenHotspotSettings))
        );
        assert!(
            nodes
                .iter()
                .any(|n| matches!(&n.content, Content::Text { text, .. } if text.contains('2')))
        );
        // Tanpa perangkat: compact hanya ikon, tanpa angka.
        vm.hotspot = Some(HotspotView { clients: 0 });
        let c = Presentation::Compact(ActivityKind::Hotspot);
        assert_eq!(build(c, &ShapeTarget::for_presentation(c), &vm).len(), 1);
    }

    #[test]
    fn shelf_names_do_not_overlap() {
        let files: Vec<ShelfFileView> = (0..5)
            .map(|i| ShelfFileView {
                id: i,
                name: format!("dokumen-panjang-{i}.pdf"),
                has_icon: true,
            })
            .collect();
        let mut vm = base();
        vm.shelf = Some(&files);
        let p = Presentation::Expanded(ActivityKind::Shelf);
        let names: Vec<Rect> = build(p, &ShapeTarget::for_presentation(p), &vm)
            .iter()
            .filter(|n| matches!(n.content, Content::Text { .. }) && n.frame.y > 40.0)
            .map(|n| n.frame)
            .collect();
        assert_eq!(names.len(), 5);
        for (i, a) in names.iter().enumerate() {
            for b in &names[i + 1..] {
                assert!(!overlaps(*a, *b), "label nama shelf bertumpuk: {a:?} {b:?}");
            }
        }
    }

    #[test]
    fn long_stopwatch_drops_label_instead_of_overlapping() {
        for elapsed in [1.93, 754.0, 3725.5, 45_296.78] {
            let mut vm = base();
            vm.stopwatch = Some(StopwatchView {
                elapsed,
                running: true,
            });
            let p = Presentation::Expanded(ActivityKind::Stopwatch);
            let nodes = build(p, &ShapeTarget::for_presentation(p), &vm);
            let texts: Vec<&Node> = nodes
                .iter()
                .filter(|n| matches!(n.content, Content::Text { .. }))
                .collect();
            for (i, a) in texts.iter().enumerate() {
                for b in &texts[i + 1..] {
                    assert!(
                        !overlaps(a.frame, b.frame),
                        "{elapsed}: teks bertumpuk {:?} {:?}",
                        a.frame,
                        b.frame
                    );
                }
                assert!(
                    a.frame.w >= CLOCK_LABEL_MIN_W.min(60.0),
                    "{elapsed}: teks terlalu sempit {:?}",
                    a.frame
                );
            }
        }
    }

    #[test]
    fn privacy_dot_sits_inside_pill() {
        let mut vm = base();
        vm.privacy = Some(PrivacyKind::Microphone);
        let media = crate::media::sample(crate::PlaybackStatus::Playing);
        vm.media = Some(&media);
        for p in [Presentation::Idle, Presentation::Compact(ActivityKind::Media)] {
            let plain = ShapeTarget::for_presentation(p);
            let target = plain.with_indicator(true);
            assert_eq!(target.w, plain.w + INDICATOR_W);
            let nodes = build(p, &target, &vm);
            let dot = nodes
                .iter()
                .find(|n| n.key == Key::of("privacy-dot"))
                .expect("ada titik");
            let pill = target.pill_rect();
            assert!(
                pill.contains(dot.frame.x, dot.frame.y)
                    && pill.contains(dot.frame.right(), dot.frame.bottom())
            );
            // Konten lain tidak menimpa titik.
            for n in nodes.iter().filter(|n| n.key != Key::of("privacy-dot")) {
                assert!(
                    n.frame.right() <= dot.frame.x + 0.5,
                    "{:?} menimpa titik",
                    n.content
                );
            }
        }
        // Expanded & alert tidak diperlebar.
        let e =
            ShapeTarget::for_presentation(Presentation::Expanded(ActivityKind::Media)).with_indicator(true);
        assert!(!e.indicator);
    }
}

#[cfg(test)]
mod phase7_tests {
    use super::*;

    fn ext(buttons: usize) -> ExternalView {
        let slot = |g: Glyph| SlotView {
            glyph: Some(g),
            ..Default::default()
        };
        ExternalView {
            handle: 3,
            tint: Color::GREEN,
            compact_leading: slot(Glyph::Tray),
            compact_trailing: SlotView {
                text: Some("100%".into()),
                ..Default::default()
            },
            minimal: SlotView {
                ring: Some(0.5),
                glyph: Some(Glyph::Tray),
                ..Default::default()
            },
            leading: slot(Glyph::Tray),
            trailing: SlotView {
                text: Some("62%".into()),
                ..Default::default()
            },
            title: "Judul yang cukup panjang untuk dipotong".into(),
            subtitle: "Subjudul".into(),
            bottom_text: "2 menit".into(),
            progress: Some(0.4),
            buttons: (0..buttons).map(|i| format!("Tombol {i}")).collect(),
        }
    }

    fn vm(externals: &[ExternalView]) -> ViewModel<'_> {
        ViewModel {
            media: None,
            now_unix: 0.0,
            scrub: None,
            stopwatch: None,
            timer: None,
            shelf: None,
            privacy: None,
            externals,
            hotspot: None,
            send: None,
            alert: None,
            now: 0.0,
        }
    }

    #[test]
    fn external_layouts_fit_and_expose_actions() {
        for buttons in [0, 3] {
            let list = [ext(buttons)];
            let vm = vm(&list);
            let kind = ActivityKind::External {
                handle: 3,
                buttons: buttons > 0,
            };
            for p in [Presentation::Compact(kind), Presentation::Expanded(kind)] {
                let target = ShapeTarget::for_presentation(p);
                let area = target.bounds().inflate(0.5);
                let nodes = build(p, &target, &vm);
                assert!(!nodes.is_empty());
                for n in &nodes {
                    let f = n.frame;
                    assert!(
                        area.contains(f.x, f.y) && area.contains(f.right(), f.bottom()),
                        "{p:?} {:?} {f:?}",
                        n.content
                    );
                }
                if let Presentation::Expanded(_) = p {
                    let pills = nodes
                        .iter()
                        .filter(|n| matches!(n.action, Some(Action::ExternalButton { .. })))
                        .count();
                    assert_eq!(pills, buttons);
                    assert!(nodes.iter().any(|n| n.action == Some(Action::ExternalOpen(3))));
                }
            }
        }
        // Split: aktivitas API di lingkaran → cincin + ikon di dalamnya.
        let list = [ext(0)];
        let vm = vm(&list);
        let p = Presentation::Split {
            primary: ActivityKind::Timer,
            secondary: ActivityKind::External {
                handle: 3,
                buttons: false,
            },
        };
        let nodes = build(p, &ShapeTarget::for_presentation(p), &vm);
        assert!(nodes.iter().any(|n| matches!(n.content, Content::Ring { .. })));
        // Handle tidak dikenal → kosong, tidak panic.
        let p = Presentation::Compact(ActivityKind::External {
            handle: 99,
            buttons: false,
        });
        assert!(build(p, &ShapeTarget::for_presentation(p), &vm).is_empty());
    }
}
