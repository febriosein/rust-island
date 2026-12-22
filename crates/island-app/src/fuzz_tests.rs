//! Fuzzing logika island: ribuan kejadian acak (musik, alert, mouse, sentuhan, menu, config, API)
//! dengan urutan dan jeda yang tidak mungkin ditulis satu per satu. Setiap langkah memeriksa hal yang
//! harus selalu benar; di akhir, island harus bisa diam lagi.
//!
//! Benihnya tetap, jadi kegagalan bisa diulang persis. Lebih lama atau benih lain:
//! `ISLAND_FUZZ_RUNS=2000 ISLAND_FUZZ_SEED=7 cargo test -p island-app --release fuzz_tests`

use island_config::{ClickAction, Config, HiddenAlerts, IslandStyle};
use island_core::shape::{CANVAS_H, CANVAS_W, EDGE_W, LINE_H, LINE_W};
use island_core::view::{ExternalView, SlotView};
use island_core::{ActivityKind, AlertKind, Color, Motion, Presentation, Rect};
use island_providers::notifications::NotificationEvent;
use island_providers::privacy::PrivacyState;
use island_providers::quick::QuickEvent;
use island_providers::system::SystemEvent;

use crate::app::{App, ShelfFile, test_link};
use crate::demo;
use crate::window::{Button, Hotkey, PowerStatus, TouchPhase};

struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }

    /// 0..n
    fn below(&mut self, n: u64) -> u64 {
        (self.next() >> 11) % n
    }

    fn unit(&mut self) -> f64 {
        self.below(1 << 30) as f64 / (1u64 << 30) as f64
    }

    fn chance(&mut self, p: f64) -> bool {
        self.unit() < p
    }

    fn pick<T: Copy>(&mut self, items: &[T]) -> T {
        items[self.below(items.len() as u64) as usize]
    }
}

fn point(r: &mut Rng) -> (f32, f32) {
    if r.chance(0.8) {
        // Di sekitar pil dan tombol-tombol kartu.
        (
            CANVAS_W / 2.0 + (r.unit() as f32 - 0.5) * 380.0,
            r.unit() as f32 * 220.0,
        )
    } else {
        ((r.unit() as f32 - 0.5) * 4000.0, (r.unit() as f32 - 0.5) * 4000.0)
    }
}

fn text(r: &mut Rng) -> String {
    r.pick(&[
        "",
        "a",
        "Judul biasa",
        "Judul yang sangat panjang sekali sampai pasti tidak muat di dalam island mana pun",
        "日本語のタイトル",
        "👩‍👩‍👧‍👦 🎵",
        "\u{202e}terbalik\n\tbaris",
    ])
    .to_string()
}

fn config(r: &mut Rng) -> Config {
    let mut c = Config::default();
    c.island.style = r.pick(&[IslandStyle::Pill, IslandStyle::Notch]);
    c.island.click = r.pick(&[ClickAction::Expand, ClickAction::OpenApp]);
    c.island.hide_in_fullscreen = r.chance(0.5);
    c.island.swipe_to_hide = r.chance(0.7);
    c.island.alerts_when_hidden = r.pick(&[HiddenAlerts::Important, HiddenAlerts::All, HiddenAlerts::None]);
    c.media.enabled = r.chance(0.9);
    c.media.visualizer = r.chance(0.5);
    c.media.absorb = r.chance(0.8);
    c.media.linger = r.unit() * 100.0;
    c.api.enabled = r.chance(0.9);
    c.shelf.enabled = r.chance(0.9);
    c.hud.hotspot = r.chance(0.8);
    c.privacy.indicator = r.chance(0.7);
    c.notifications.show_content = r.chance(0.7);
    c.sanitized()
}

fn event(app: &mut App, r: &mut Rng, now: f64) {
    let kinds = [
        ActivityKind::Media,
        ActivityKind::Stopwatch,
        ActivityKind::Timer,
        ActivityKind::Shelf,
        ActivityKind::Hotspot,
    ];
    let (x, y) = point(r);
    let button = r.pick(&[Button::Left, Button::Left, Button::Left, Button::Middle]);
    match r.below(40) {
        0..=2 => {
            let song = r.chance(0.85).then(|| {
                let mut m = demo::media(r.below(3) as u32, r.chance(0.7), now);
                m.title = text(r);
                m.position = r.unit() * 300.0;
                m.duration = r.pick(&[0.0, 0.5, 214.0, 86_400.0]);
                if r.chance(0.3) {
                    m.artwork = None;
                }
                m
            });
            if app.absorb_source(song.as_ref(), now).is_some() && r.chance(0.8) {
                app.begin_absorb(now + 0.45);
            }
            app.on_media(song, now);
        }
        3 => app.set_expanded(r.chance(0.7).then(|| r.pick(&kinds)), now),
        4 => app.start_stopwatch(now),
        5 => app.stop_stopwatch(now),
        6 => app.start_timer(r.pick(&[0.0, 0.2, 5.0, 86_400.0]), now),
        7 => app.cancel_timer(now),
        8 => app.show_alert(
            AlertKind::Seek {
                position: r.unit() * 200.0,
                duration: r.pick(&[0.0, 200.0]),
                forward: r.chance(0.5),
            },
            now,
        ),
        9 => app.on_system(
            r.pick(
                &[
                    SystemEvent::Volume {
                        level: 0.4,
                        muted: false,
                    },
                    SystemEvent::Volume {
                        level: 1.0,
                        muted: true,
                    },
                    SystemEvent::Mic { muted: true },
                ]
                .each_ref(),
            )
            .clone(),
            now,
        ),
        10 => app.on_system(
            SystemEvent::Network {
                connected: r.chance(0.5),
                wifi: r.chance(0.5),
                name: text(r),
            },
            now,
        ),
        11 => app.on_notification(
            NotificationEvent {
                id: r.below(50) as u32,
                app_id: "App".into(),
                app_name: text(r),
                title: text(r),
                body: text(r),
                icon: None,
                is_call: r.chance(0.3),
            },
            now,
        ),
        12 => app.dismiss_alert(now),
        13 => {
            let apps = |on: bool| if on { vec!["Zoom".to_string()] } else { Vec::new() };
            let state = PrivacyState {
                camera: apps(r.chance(0.3)),
                microphone: apps(r.chance(0.3)),
                screen: apps(r.chance(0.3)),
            };
            app.on_privacy(state, now);
        }
        14 => app.on_focus(r.chance(0.5), now),
        15 => app.on_quick(
            r.pick(&[
                QuickEvent::Airplane(true),
                QuickEvent::NightLight(false),
                QuickEvent::Hotspot { on: true, clients: 3 },
                QuickEvent::Hotspot {
                    on: false,
                    clients: 0,
                },
            ]),
            now,
        ),
        16 => app.on_power(
            PowerStatus {
                battery: true,
                ac: r.chance(0.5),
                percent: Some(r.below(101) as u8),
                saver: r.chance(0.3),
            },
            now,
        ),
        17 => app.on_brightness(r.below(101) as u32, now),
        18 => app.set_fullscreen(r.chance(0.4), now),
        19 => app.set_drop_hover(r.chance(0.5), now),
        20 => {
            let files = (0..r.below(12))
                .map(|i| ShelfFile {
                    path: format!("C:/{i}").into(),
                    name: text(r),
                    id: 100 + i,
                    icon: None,
                })
                .collect();
            app.add_files(files, now);
        }
        21 => app.apply_config(config(r), now),
        22 => {
            let slot = |r: &mut Rng| SlotView {
                text: r.chance(0.5).then(|| text(r)),
                ring: r.chance(0.3).then(|| r.unit() as f32),
                ..Default::default()
            };
            let view = ExternalView {
                handle: 0,
                tint: Color::WHITE,
                compact_leading: slot(r),
                compact_trailing: slot(r),
                minimal: slot(r),
                leading: slot(r),
                trailing: slot(r),
                title: text(r),
                subtitle: text(r),
                bottom_text: text(r),
                progress: r.chance(0.5).then(|| r.unit() as f32),
                buttons: (0..r.below(4)).map(|_| text(r)).collect(),
            };
            let buttons = (0..view.buttons.len()).map(|i| format!("b{i}")).collect();
            let priority = r.pick(&[island_ipc::Priority::Low, island_ipc::Priority::High]);
            let id = format!("a{}", r.below(12));
            let _ = app.ipc_upsert(id, view, buttons, priority, r.unit() * 60.0, Vec::new(), now);
        }
        23 => {
            let id = format!("a{}", r.below(12));
            let _ = app.ipc_end(&id, r.pick(&[0.0, 1.0]), now);
        }
        24 => drop(app.on_wheel(r.pick(&[-1200, -120, 30, 120]), now)),
        25 => drop(app.on_shift_wheel(r.pick(&[-120, 120, 1200]), now, now)),
        26 => drop(app.on_move(x, y, now)),
        27 => app.on_leave(now),
        28 => drop(app.on_down(button, x, y, now)),
        29 => drop(app.on_up(button, x, y, now, now)),
        30 | 31 => {
            let phase = r.pick(&[
                TouchPhase::Down,
                TouchPhase::Down,
                TouchPhase::Move,
                TouchPhase::Up,
                TouchPhase::Cancel,
            ]);
            drop(app.on_touch(phase, x, y, now, now));
        }
        // Kirim ke HP: kabar server datang kapan saja, juga dari pengiriman yang sudah ditutup.
        33 => {
            app.set_expanded(Some(ActivityKind::Shelf), now);
            app.share_shelf(now);
        }
        34 | 35 => {
            let items = r.below(4) as usize;
            let total = r.pick(&[0, 1, 5_000_000_000]);
            let event = match r.below(5) {
                0 => island_share::Event::Ready(test_link("http://10.0.0.2:5000/AAAAAAAAAAAAAAAA")),
                1 => island_share::Event::Failed(
                    r.pick(&[island_share::Problem::NoNetwork, island_share::Problem::TooBig]),
                ),
                2 if r.chance(0.3) => island_share::Event::Ended,
                _ => island_share::Event::Status(island_share::Status {
                    opened: r.chance(0.6),
                    blocked: r.chance(0.2),
                    sending: r.chance(0.5).then(|| (r.below(total + 1), total)),
                    delivered: r.below(items as u64 + 1) as usize,
                    items,
                }),
            };
            app.on_send(app.last_send().saturating_sub(r.below(2)), event, text(r), now);
        }
        32 => {
            let id = r.below(112) as u32;
            drop((app.menu_items(), app.tray_menu_items()));
            drop(app.on_menu(id, now, now));
        }
        36 => app.tuck_in(now),
        37 | 38 => app.peek(now),
        _ => {
            let key = r.pick(&[
                Hotkey::Hide,
                Hotkey::Stopwatch,
                Hotkey::Expand,
                Hotkey::Timer,
                Hotkey::Debug,
            ]);
            drop(app.on_hotkey(key, now));
        }
    }
}

fn sane(r: Rect) -> bool {
    [r.x, r.y, r.w, r.h].iter().all(|v| v.is_finite()) && r.w >= 0.0 && r.h >= 0.0
}

/// Hal yang harus benar kapan pun.
fn check(app: &mut App, now: f64, place: &str) {
    app.update_scene(now, now);
    let g = app.geometry(now);
    assert!(
        sane(g.pill()) && g.hw > 0.0 && g.hh > 0.0,
        "{place}: bentuk {g:?}"
    );
    assert!(
        (0.0..=1.0).contains(&g.opacity) && g.radius.is_finite(),
        "{place}: {g:?}"
    );
    // Pantulan boleh lewat sedikit, tetapi bentuk tidak boleh terpotong tepi kanvas.
    let b = g.bounds();
    assert!(
        b.x >= 0.0 && b.right() <= CANVAS_W && b.y >= -1e-3 && b.bottom() <= CANVAS_H,
        "{place}: keluar kanvas {b:?}"
    );
    let hit = app.hit_shape(now);
    assert!(
        sane(hit.pill) && hit.pill.w >= 1.0 && hit.bubble.is_none_or(sane),
        "{place}: area klik {hit:?}"
    );
    // Tersembunyi: klik tidak pernah terhalang oleh lebih dari sensornya, sejak saat itu juga.
    let tucked = app.presentation() == Presentation::Tucked;
    assert!(
        !tucked || app.tucked() && hit.sensor,
        "{place}: menghalangi klik {hit:?}"
    );
    assert!(
        !hit.sensor || hit.pill.w <= EDGE_W && hit.pill.h <= LINE_H && hit.bubble.is_none(),
        "{place}: sensor terlalu besar {hit:?}"
    );
    assert!(
        !hit.sensor || app.tucked(),
        "{place}: island tampil tetapi tidak bisa diklik"
    );
    let placed = app.placed(now);
    assert!(placed.len() < 400, "{place}: {} node menumpuk", placed.len());
    for p in &placed {
        assert!(
            sane(p.frame) && (0.0..=1.0).contains(&p.presence),
            "{place}: {:?}",
            p.node
        );
    }
    // Yang dimatikan di Pengaturan tidak pernah tampil, apa pun urutan kejadiannya.
    let shown = |k: ActivityKind| match app.presentation() {
        Presentation::Compact(a) | Presentation::Expanded(a) => a == k,
        Presentation::Split { primary, secondary } => primary == k || secondary == k,
        _ => false,
    };
    let c = &app.config;
    assert!(
        (c.media.enabled || !shown(ActivityKind::Media))
            && (c.shelf.enabled || !shown(ActivityKind::Shelf) && !shown(ActivityKind::Send))
            && (c.hud.hotspot || !shown(ActivityKind::Hotspot)),
        "{place}: {:?} padahal dimatikan",
        app.presentation()
    );
    assert!(
        app.next_deadline(now).is_none_or(f64::is_finite),
        "{place}: jadwal"
    );
    app.after_frame(now);
}

/// Hentikan semua kejadian, lalu tunggu: island harus kembali diam, tepat di ukurannya.
fn comes_to_rest(app: &mut App, hidden: bool, style: IslandStyle, mut now: f64, place: &str) {
    drop(app.on_up(Button::Left, 0.0, 0.0, now, now));
    drop(app.on_touch(TouchPhase::Cancel, 0.0, 0.0, now, now));
    app.on_leave(now);
    app.set_drop_hover(false, now);
    app.set_fullscreen(false, now);
    let mut config = Config::default();
    config.island.style = style;
    app.apply_config(config, now);
    if hidden {
        app.tuck_in(now);
        app.peek(now + 0.1); // dan kembali menjadi garis sendiri
    } else {
        app.untuck(now);
    }
    app.set_expanded(None, now);
    app.cancel_timer(now);
    app.stop_stopwatch(now);
    // Lebih lama dari semua alert, antrean notifikasi, dan masa tunggu musik.
    for _ in 0..1200 {
        now += 0.25;
        app.on_media(None, now);
        drop(app.tick(now));
        app.update_scene(now, now);
        app.after_frame(now);
    }
    assert!(!app.is_animating(now), "{place}: tidak pernah diam");
    let (g, hit) = (app.geometry(now), app.hit_shape(now));
    assert_eq!(
        (app.tucked(), hit.sensor),
        (hidden, hidden),
        "{place}: {:?}",
        app.presentation()
    );
    let mut t = hit.pill;
    if hidden {
        (t.w, t.h) = (LINE_W, LINE_H);
        assert!(
            (g.pill().y - t.y).abs() < 0.01,
            "{place}: garis tidak di tepi {g:?}"
        );
    }
    assert!(
        (g.hw * 2.0 - t.w).abs() < 0.1 && (g.hh * 2.0 - t.h).abs() < 0.1,
        "{place}: berhenti di {g:?}, seharusnya {t:?}"
    );
}

fn env(name: &str, default: u64) -> u64 {
    std::env::var(name)
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(default)
}

#[test]
fn random_events_never_break_the_island() {
    let seed = env("ISLAND_FUZZ_SEED", 1);
    for run in 0..env("ISLAND_FUZZ_RUNS", 40) {
        let mut r = Rng((seed << 32 | (run + 1)).wrapping_mul(0x9E37_79B9_7F4A_7C15));
        let mut app = App::new(Motion {
            reduced: r.chance(0.15),
        });
        let mut now = 0.0;
        for step in 0..250 {
            let place = format!("benih {seed}, putaran {run}, langkah {step}");
            event(&mut app, &mut r, now);
            check(&mut app, now, &place);
            now += match r.below(20) {
                0..=3 => 0.0, // beberapa kejadian di frame yang sama
                4..=15 => r.unit() * 0.2,
                16..=18 => r.unit() * 3.0,
                _ => r.unit() * 200.0, // PC tidur atau island lama tidak dipakai
            };
            drop(app.tick(now));
            check(&mut app, now, &place);
        }
        let style = r.pick(&[IslandStyle::Pill, IslandStyle::Notch]);
        let place = format!("benih {seed}, putaran {run}");
        comes_to_rest(&mut app, r.chance(0.5), style, now, &place);
    }
}
