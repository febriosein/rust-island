//! Skenario `--demo`: media palsu + stopwatch untuk menguji semua transisi tanpa musik sungguhan.

use std::sync::Arc;

use island_core::{
    ActivityKind, AlertKind, Artwork, LockKey, MediaSnapshot, PlaybackStatus, PowerMode, RadioKind,
};
use island_providers::quick::QuickEvent;

use crate::app::App;
use crate::window::Button;
use island_providers::notifications::NotificationEvent;
use island_providers::privacy::PrivacyState;

#[derive(Clone, Copy, Debug)]
pub enum Step {
    Play(u32),
    Expand(ActivityKind),
    Collapse,
    StartStopwatch,
    StopStopwatch,
    Pause,
    Hud(Hud),
    // Fase 4: timer, antrean, swipe.
    Timer(f64),
    TimerCancel,
    SwipeDown,
    SwipeMove(f32),
    SwipeUp(f32),
    Unhide,
    // Fase 5: notifikasi, privasi, fokus, shelf.
    Notify(u32),
    Call(u32),
    Dismiss,
    Privacy { mic: bool, camera: bool },
    Focus(bool),
    DropHover(bool),
    DropFiles,
    ClearShelf,
    // Pengaturan cepat: hotspot seluler (jumlah perangkat).
    Hotspot(Option<u32>),
    Quit,
}

/// Alert HUD contoh (const-friendly; diubah menjadi `AlertKind` saat dijalankan).
#[derive(Clone, Copy, Debug)]
pub enum Hud {
    Volume(f32),
    Mute,
    Charging(u8),
    Network,
    Unlocked,
    Caps(bool),
    Mic(bool),
    Headphones,
    LowBattery(u8),
    Airplane(bool),
    Bluetooth(bool),
    NightLight(bool),
    PowerMode(PowerMode),
    BatteryFull,
    Update,
}

pub const SCRIPT: &[(f64, Step)] = &[
    (0.3, Step::Play(1)),
    (1.5, Step::Expand(ActivityKind::Media)),
    (3.0, Step::Play(2)),
    (4.2, Step::Collapse),
    (5.0, Step::StartStopwatch),
    (6.2, Step::Expand(ActivityKind::Stopwatch)),
    (7.6, Step::Collapse),
    (8.4, Step::StopStopwatch),
    (9.2, Step::Pause),
    (10.2, Step::Expand(ActivityKind::Media)),
    (10.35, Step::Collapse),
    // HUD sistem (Fase 3) di atas media yang di-pause.
    (11.6, Step::Hud(Hud::Volume(0.30))),
    (11.8, Step::Hud(Hud::Volume(0.36))),
    (12.0, Step::Hud(Hud::Volume(0.44))),
    (12.2, Step::Hud(Hud::Volume(0.52))),
    (12.9, Step::Hud(Hud::Mute)),
    (15.0, Step::Hud(Hud::Charging(76))),
    (18.0, Step::Hud(Hud::Network)),
    (21.0, Step::Hud(Hud::Unlocked)),
    (23.2, Step::Hud(Hud::Caps(true))),
    (26.0, Step::Hud(Hud::Mic(true))),
    (29.0, Step::Hud(Hud::Headphones)),
    (32.0, Step::Hud(Hud::LowBattery(10))),
    // Multi-aktivitas (Fase 4): media (jeda) + timer 6 dtk → split.
    (35.2, Step::Timer(6.0)),
    // Aktivitas ketiga → mengantre (split tetap media + timer).
    (36.4, Step::StartStopwatch),
    // Swipe pil utama (media) → disembunyikan; stopwatch naik dari antrean.
    (37.6, Step::SwipeDown),
    (37.68, Step::SwipeMove(18.0)),
    (37.76, Step::SwipeMove(42.0)),
    (37.84, Step::SwipeMove(68.0)),
    (37.92, Step::SwipeUp(68.0)),
    // Timer habis ±41,2 dtk → berdering (prioritas kritis, island terbuka sendiri).
    (44.2, Step::TimerCancel),
    (45.4, Step::Unhide),
    (46.8, Step::StopStopwatch),
    (
        47.0,
        Step::Privacy {
            mic: false,
            camera: false,
        },
    ),
    // Fase 5.
    (48.0, Step::Notify(1)),
    (49.0, Step::Notify(2)),
    (58.6, Step::Call(3)),
    (61.6, Step::Dismiss),
    (
        62.6,
        Step::Privacy {
            mic: true,
            camera: false,
        },
    ),
    (
        66.6,
        Step::Privacy {
            mic: true,
            camera: true,
        },
    ),
    (
        70.4,
        Step::Privacy {
            mic: false,
            camera: false,
        },
    ),
    (70.8, Step::Focus(false)),
    (71.0, Step::Focus(true)),
    (73.8, Step::Focus(false)),
    (76.6, Step::DropHover(true)),
    (78.0, Step::DropFiles),
    (81.6, Step::Expand(ActivityKind::Shelf)),
    (83.6, Step::Collapse),
    (84.6, Step::ClearShelf),
    // Pengaturan cepat & daya.
    (86.0, Step::Hud(Hud::Airplane(true))),
    (89.0, Step::Hud(Hud::Airplane(false))),
    (92.0, Step::Hud(Hud::Bluetooth(true))),
    (95.0, Step::Hud(Hud::NightLight(true))),
    (98.0, Step::Hud(Hud::PowerMode(PowerMode::Performance))),
    (101.0, Step::Hud(Hud::BatteryFull)),
    (104.0, Step::Hotspot(Some(0))),
    (106.0, Step::Hotspot(Some(1))),
    (108.0, Step::Hotspot(Some(2))),
    (109.5, Step::Expand(ActivityKind::Hotspot)),
    (112.0, Step::Collapse),
    (113.5, Step::Hotspot(None)),
    // Pemberitahuan versi baru (tanpa jaringan: contoh tetap).
    (115.5, Step::Hud(Hud::Update)),
    (122.5, Step::Quit),
];

fn artwork(track: u32) -> Artwork {
    const S: u32 = 192;
    let (a, b) = if track % 2 == 1 {
        ([255.0, 70.0, 120.0], [60.0, 40.0, 220.0])
    } else {
        ([30.0, 200.0, 160.0], [250.0, 210.0, 60.0])
    };
    let mut px = Vec::with_capacity((S * S * 4) as usize);
    for y in 0..S {
        for x in 0..S {
            let t = (x + y) as f32 / (2 * S) as f32;
            let c = |i: usize| (a[i] * (1.0 - t) + b[i] * t) as u8;
            px.extend([c(2), c(1), c(0), 255]);
        }
    }
    let dominant = [a[0] as u8, a[1] as u8, a[2] as u8];
    Artwork {
        id: 0xD3E0 + track as u64,
        size: S,
        pixels: Arc::new(px),
        dominant,
    }
}

pub fn media(track: u32, playing: bool, unix_now: f64) -> MediaSnapshot {
    MediaSnapshot {
        app_id: "Demo".into(),
        app_name: "Demo".into(),
        title: if track == 1 {
            "Judul Lagu Demo yang Cukup Panjang untuk Menguji Marquee".into()
        } else {
            "Lagu Kedua".into()
        },
        artist: format!("Artis Demo {track}"),
        album: String::new(),
        status: if playing {
            PlaybackStatus::Playing
        } else {
            PlaybackStatus::Paused
        },
        can_toggle: true,
        can_next: true,
        can_previous: track > 1,
        can_seek: true,
        position: 42.0,
        duration: 214.0,
        position_unix: unix_now,
        rate: 1.0,
        artwork: Some(artwork(track)),
    }
}

/// Jalankan langkah skenario. `false` = keluar.
pub fn apply(
    step: Step,
    app: &mut App,
    now: f64,
    unix_now: f64,
    track: &mut u32,
    swipe_from: &mut f32,
) -> bool {
    match step {
        Step::Play(t) => {
            *track = t;
            app.on_media(Some(media(t, true, unix_now)), now);
        }
        Step::Expand(kind) => app.set_expanded(Some(kind), now),
        Step::Collapse => app.set_expanded(None, now),
        Step::StartStopwatch => app.start_stopwatch(now),
        Step::StopStopwatch => app.stop_stopwatch(now),
        Step::Pause => app.on_media(Some(media(*track, false, unix_now)), now),
        Step::Hud(h) => {
            let kind = match h {
                Hud::Volume(level) => AlertKind::Volume { level, muted: false },
                Hud::Mute => AlertKind::Volume {
                    level: 0.52,
                    muted: true,
                },
                Hud::Charging(p) => AlertKind::Power {
                    charging: true,
                    percent: Some(p),
                },
                Hud::Network => AlertKind::Network {
                    connected: true,
                    wifi: true,
                    name: "Rumah".into(),
                },
                Hud::Unlocked => AlertKind::Unlocked,
                Hud::Caps(on) => AlertKind::KeyLock {
                    key: LockKey::Caps,
                    on,
                },
                Hud::Mic(muted) => AlertKind::Mic { muted },
                Hud::Headphones => AlertKind::OutputDevice {
                    name: "WH-1000XM4".into(),
                    headphones: true,
                },
                Hud::LowBattery(p) => AlertKind::LowBattery { percent: p },
                Hud::Airplane(on) => AlertKind::Airplane { on },
                Hud::Bluetooth(on) => AlertKind::Radio {
                    kind: RadioKind::Bluetooth,
                    on,
                },
                Hud::NightLight(on) => AlertKind::NightLight { on },
                Hud::PowerMode(mode) => AlertKind::PowerMode { mode },
                Hud::BatteryFull => AlertKind::BatteryFull,
                Hud::Update => AlertKind::Update {
                    version: "1.0.0".into(),
                    url: island_core::update::release_page("v1.0.0"),
                },
            };
            app.show_alert(kind, now);
        }
        Step::Timer(secs) => app.start_timer(secs, now),
        Step::TimerCancel => app.cancel_timer(now),
        Step::SwipeDown => {
            let (x, y) = app.pill_center();
            app.on_down(Button::Left, x, y, now);
            *swipe_from = x;
        }
        Step::SwipeMove(dx) => {
            let (_, y) = app.pill_center();
            app.on_move(*swipe_from + dx, y, now);
        }
        Step::SwipeUp(dx) => {
            let (_, y) = app.pill_center();
            app.on_up(Button::Left, *swipe_from + dx, y, now, unix_now);
        }
        Step::Unhide => app.unhide_all(now),
        Step::Notify(id) | Step::Call(id) => {
            let call = matches!(step, Step::Call(_));
            let (title, body) = match id {
                1 => ("Budi", "Sudah sampai? Aku tunggu di depan stasiun ya"),
                2 => ("Grup Keluarga", "Ibu: Jangan lupa makan malam jam 7"),
                _ => ("Andi", "Panggilan suara masuk"),
            };
            let mut icon = artwork(id + 10);
            icon.id = 0xB0B0 + id as u64;
            app.on_notification(
                NotificationEvent {
                    id,
                    app_id: "Demo".into(),
                    app_name: if call { "WhatsApp".into() } else { "Pesan".into() },
                    title: title.into(),
                    body: body.into(),
                    icon: Some(icon),
                    is_call: call,
                },
                now,
            );
        }
        Step::Dismiss => app.dismiss_alert(now),
        Step::Privacy { mic, camera } => {
            let mut s = PrivacyState::default();
            if mic {
                s.microphone.push("Zoom".into());
            }
            if camera {
                s.camera.push("Zoom".into());
            }
            app.on_privacy(s, now);
        }
        Step::Focus(on) => app.on_focus(on, now),
        Step::DropHover(on) => app.set_drop_hover(on, now),
        Step::DropFiles => {
            let root = std::env::current_dir().unwrap_or_default();
            let paths = ["PLAN.md", "README.md", "Cargo.toml", "docs"]
                .iter()
                .map(|n| root.join(n))
                .collect();
            app.add_files(crate::shelf_files(paths), now);
        }
        Step::ClearShelf => app.clear_shelf(now),
        Step::Hotspot(clients) => app.on_quick(
            QuickEvent::Hotspot {
                on: clients.is_some(),
                clients: clients.unwrap_or(0),
            },
            now,
        ),
        Step::Quit => return false,
    }
    true
}
