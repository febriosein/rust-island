//! Dynamic Island untuk Windows — main loop: jendela, provider, efek, dan render.

// Rilis: tanpa jendela konsol (dijalankan dari tray/autostart). Output diarahkan ke konsol
// induk bila ada, selain itu ke file log (lihat `system::setup_output`).
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod args;
mod config_watch;
mod crash;
mod demo;
mod dragdrop;
mod edge;
#[cfg(test)]
mod fuzz_tests;
mod ipc_server;
mod render;
#[cfg(test)]
mod render_tests;
mod state;
mod system;
mod timing;
mod tray;
mod update;
mod window;

use std::sync::{OnceLock, mpsc};
use std::time::Instant;

use anyhow::{Context, Result};
use island_config::{Config, IslandStyle, TEXT_SCALE_RANGE};
use island_core::{AlertKind, Artwork, MediaSnapshot, Motion, Presentation, ShapeTarget, i18n};
use island_display::Choice;
use island_providers::audio::AudioLevels;
use island_providers::focus::FocusProvider;
use island_providers::media::MediaProvider;
use island_providers::notifications::{NotificationEvent, NotificationProvider};
use island_providers::privacy::{PrivacyProvider, PrivacyState};
use island_providers::quick::{QuickEvent, QuickProvider};
use island_providers::system::{SystemCommand, SystemEvent, SystemProvider};
use island_providers::{apps, files, unix_now};
use windows::Win32::Foundation::{
    ERROR_ALREADY_EXISTS, GetLastError, HWND, LPARAM, WAIT_OBJECT_0, WAIT_TIMEOUT, WPARAM,
};
use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx};
use windows::Win32::System::Threading::{CreateMutexW, INFINITE};
use windows::Win32::UI::WindowsAndMessaging::{
    DispatchMessageW, MSG, MWMO_INPUTAVAILABLE, MsgWaitForMultipleObjectsEx, PM_REMOVE, PeekMessageW,
    PostMessageW, QS_ALLINPUT, TranslateMessage, WM_QUIT,
};
use windows::core::{PCWSTR, w};

use app::{App, Effect, ShelfFile, Sound};
use args::Args;
use render::{FrameInput, Renderer, is_device_lost};
use timing::{Clock, FpsMeter, FrameStats};
use window::{Button, Hotkey, IslandWindows, UiEvent};

/// Jarak antar-frame untuk konten hidup (visualizer, marquee, stopwatch expanded).
const LIVE_INTERVAL: f64 = 1.0 / 60.0;

/// Suara alarm timer (asinkron; tidak menahan UI thread).
fn play(sound: Sound) {
    use windows::Win32::Media::Audio::{PlaySoundW, SND_ALIAS, SND_ASYNC, SND_FILENAME, SND_NODEFAULT};
    match sound {
        Sound::TimerDone => unsafe {
            if !PlaySoundW(
                w!("C:\\Windows\\Media\\Alarm01.wav"),
                None,
                SND_FILENAME | SND_ASYNC | SND_NODEFAULT,
            )
            .as_bool()
            {
                let _ = PlaySoundW(w!("SystemExclamation"), None, SND_ALIAS | SND_ASYNC);
            }
        },
    }
}

/// Hentikan suara alarm yang sedang diputar; tanpa ini sisa berkasnya (hampir 3 dtk) tetap
/// terdengar. Di thread sendiri: Windows menahan pemanggilnya 0,1–0,5 dtk, tepat saat island menutup.
fn stop_sound() {
    use windows::Win32::Media::Audio::{PlaySoundW, SND_FLAGS};
    std::thread::spawn(|| unsafe {
        let _ = PlaySoundW(PCWSTR::null(), None, SND_FLAGS(0));
    });
}

/// Bangunkan UI thread dari thread provider.
fn wake_ui(hwnd: usize) {
    unsafe {
        let _ = PostMessageW(
            Some(HWND(hwnd as *mut _)),
            window::WM_APP_WAKE,
            WPARAM(0),
            LPARAM(0),
        );
    }
}

/// Mulai melayani `paths` untuk diunduh HP. Selain di island yang sungguhan server hanya menerima
/// koneksi dari PC ini, dan alamatnya dicetak untuk diuji.
fn share_to_phone(
    id: u64,
    paths: Vec<std::path::PathBuf>,
    hotspot_first: bool,
    real: bool,
    tx: mpsc::Sender<(u64, island_share::Event, String)>,
    wake: usize,
) -> island_share::Session {
    use island_share::{Event, Lang, Network, Options, Session};
    let options = Options {
        loopback: !real,
        hotspot_first,
        lang: match i18n::lang() {
            i18n::Lang::Id => Lang::Id,
            i18n::Lang::En => Lang::En,
        },
        ..Default::default()
    };
    Session::start(paths, options, move |event| {
        let wifi = match &event {
            Event::Ready(link) if link.network == Network::Wifi => island_providers::system::wifi_name(),
            Event::Ready(link) if link.network == Network::Loopback => {
                println!("[bagikan] {}", link.url);
                String::new()
            }
            _ => String::new(),
        };
        let _ = tx.send((id, event, wifi));
        wake_ui(wake);
    })
}

/// Thumbnail shelf yang selesai dibaca di thread latar: (id file, gambar).
static THUMBNAILS: OnceLock<(mpsc::Sender<(u64, Artwork)>, usize)> = OnceLock::new();

/// File yang dilepas di island → item shelf. Thumbnail dibaca di thread latar (bisa puluhan
/// ms per file) agar animasi island terbuka tetap mulus; ikonnya menyusul.
fn shelf_files(paths: Vec<std::path::PathBuf>) -> Vec<ShelfFile> {
    if let Some((tx, wake)) = THUMBNAILS.get().cloned() {
        let paths = paths.clone();
        std::thread::spawn(move || {
            unsafe {
                let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
            }
            for path in paths {
                if let Some(art) = files::thumbnail(&path) {
                    let _ = tx.send((art.id, art));
                    wake_ui(wake);
                }
            }
        });
    }
    paths
        .into_iter()
        .map(|path| ShelfFile {
            id: files::file_id(&path),
            name: files::display_name(&path),
            icon: None,
            path,
        })
        .collect()
}

/// Pindahkan island ke monitor/skala yang berlaku sekarang; renderer dibuat ulang bila ukurannya berubah.
fn relayout(windows: &mut IslandWindows, renderer: &mut Renderer, app: &mut App) -> Result<()> {
    if windows.reposition()? {
        *renderer = Renderer::new(windows.visual, windows.size(), windows.scale(), true)
            .context("membuat ulang renderer setelah perubahan layar")?;
        apply_accessibility(app, renderer);
    }
    app.invalidate();
    Ok(())
}

/// Lama sampul lagu terbang ke island (detik), dan ukurannya saat berangkat dan tiba (DIP).
const FLIGHT: f64 = 0.45;
const FLIGHT_SIZE: (f32, f32) = (96.0, 26.0);
/// Lagu yang sudah diputar sebelum island berjalan tidak diterbangkan.
const FLIGHT_QUIET: f64 = 3.0;

/// Musik mulai saat island diam: terbangkan sampulnya dari jendela app (`source`) ke island.
/// Mengembalikan penerbangan dan kapan jendelanya boleh ditutup; `None` = transisi biasa.
fn start_absorb(
    snapshot: Option<&MediaSnapshot>,
    source: impl FnOnce(&str) -> Option<(i32, i32, i32, i32)>,
    windows: &IslandWindows,
    renderer: &mut Renderer,
    app: &mut App,
    clock: &Clock,
) -> Option<(render::Flight, f64)> {
    let now = clock.now();
    let (media, art) = app.absorb_source(snapshot, now)?;
    let (l, t, r, b) = source(&media.app_id)?;
    let from = ((l + r) as f32 / 2.0, (t + b) as f32 / 2.0);
    let (ml, mt, mr, mb) = windows.monitor_bounds();
    let inside = (ml as f32..mr as f32).contains(&from.0) && (mt as f32..mb as f32).contains(&from.1);
    if !inside {
        return None; // app di monitor lain
    }
    let pill = ShapeTarget::for_presentation(Presentation::Idle).pill_rect();
    let path = render::FlightPath {
        from,
        to: windows.canvas_to_screen(pill.center_x(), pill.center_y()),
        size: FLIGHT_SIZE.0 * windows.scale(),
        end_size: FLIGHT_SIZE.1 * windows.scale(),
        seconds: clock.to_real_ms(FLIGHT) as f64 / 1000.0,
    };
    match renderer.fly(art, path, windows.visual) {
        Ok(flight) => {
            let arrival = now + FLIGHT;
            app.begin_absorb(arrival);
            Some((flight, arrival + 0.1))
        }
        Err(e) => {
            eprintln!("[render] animasi sampul gagal: {e:#}");
            None
        }
    }
}

/// `first`: config pertama saat mulai (hotkey selalu didaftarkan). `real`: bukan mode dev.
#[derive(Clone, Copy)]
struct ApplyMode {
    first: bool,
    real: bool,
}

/// Terapkan config: bahasa, perilaku app, hotkey, aksesibilitas, autostart, shelf, tray.
/// Mengembalikan masalah yang perlu dilaporkan (hotkey tidak valid / bentrok).
fn apply_config(
    config: Config,
    mode: ApplyMode,
    app: &mut App,
    windows: &IslandWindows,
    renderer: &mut Renderer,
    tray: Option<&mut tray::Tray>,
    now: f64,
) -> Vec<String> {
    let ApplyMode { first, real } = mode;
    i18n::set_lang(system::resolve_language(config.general.language));
    let hotkeys_changed = first || config.hotkeys != app.config.hotkeys;
    app.apply_config(config, now);
    // Hotkey hanya didaftarkan ulang (dan masalahnya dilaporkan) bila berubah.
    let mut problems = Vec::new();
    if hotkeys_changed {
        let (hotkeys, invalid) = app.hotkeys();
        problems = invalid;
        problems.extend(
            windows
                .set_hotkeys(&hotkeys)
                .iter()
                .map(|h| i18n::hotkey_taken(h)),
        );
    }
    apply_accessibility(app, renderer);
    dragdrop::set_enabled(app.config.shelf.enabled);
    API_ENABLED.store(app.config.api.enabled, std::sync::atomic::Ordering::Relaxed);
    // Config sendiri (DYNAMIC_ISLAND_CONFIG): entri autostart milik island utama tidak disentuh.
    // Island yang dimulai Windows toh selalu memakai config biasa.
    if real
        && island_config::custom_path().is_none()
        && let Ok(exe) = std::env::current_exe()
    {
        let autostart = app.config.general.autostart;
        // MSIX: StartupTask resmi; entri Run versi portable (bila ada) dihapus agar tidak dobel.
        let packaged = system::package_family().is_some();
        if packaged {
            system::sync_startup_task(autostart);
        }
        if let Err(e) =
            system::sync_autostart(system::RUN_KEY, system::RUN_VALUE, autostart && !packaged, &exe)
        {
            eprintln!("[autostart] gagal: {e}");
        }
    }
    if let Some(t) = tray {
        refresh_tray(t, app);
    }
    for p in &problems {
        eprintln!("[hotkey] {p}");
    }
    problems
}

/// Gerak dikurangi, kontras tinggi, dan ukuran teks (config + pengaturan Windows).
fn apply_accessibility(app: &mut App, renderer: &mut Renderer) {
    let a = app.config.accessibility.clone();
    app.motion.reduced = a.reduce_motion.resolve(window::reduced_motion());
    let contrast = a.high_contrast.resolve(window::high_contrast());
    let system_scale = if a.follow_text_size {
        system::text_scale_factor() as f32
    } else {
        1.0
    };
    let scale = (system_scale * a.text_scale).clamp(TEXT_SCALE_RANGE.0, TEXT_SCALE_RANGE.1);
    if let Err(e) = renderer.set_accessibility(scale, contrast, i18n::lang() == i18n::Lang::En) {
        eprintln!("[render] aksesibilitas gagal: {e:#}");
    }
    app.invalidate();
}

const TRAY_TIP: &str = "Island untuk Windows";

fn refresh_tray(tray: &mut tray::Tray, app: &App) {
    let hidden = app.tucked();
    tray.refresh(if hidden { i18n::s().tray_hidden } else { TRAY_TIP }, hidden);
}

/// Status `api.enabled` terakhir (dibaca server setiap putaran).
static API_ENABLED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(true);

/// Jalankan perintah API di UI thread dan jawab thread koneksi.
fn handle_ipc(cmd: ipc_server::UiCommand, app: &mut App, now: f64) {
    use ipc_server::UiCommand;
    match cmd {
        UiCommand::Upsert {
            id,
            view,
            buttons,
            priority,
            ttl,
            images,
            reply,
        } => {
            let _ = reply.send(app.ipc_upsert(id, *view, buttons, priority, ttl, images, now));
        }
        UiCommand::End {
            id,
            dismiss_after,
            reply,
        } => {
            let _ = reply.send(app.ipc_end(&id, dismiss_after, now));
        }
        UiCommand::Alert {
            kind,
            duration,
            images,
            reply,
        } => {
            let _ = reply.send(app.ipc_alert(kind, duration, images, now));
        }
    }
}

/// Pompa semua pesan Win32. `false` jika ada WM_QUIT.
fn pump_messages() -> bool {
    let mut msg = MSG::default();
    unsafe {
        while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
            if msg.message == WM_QUIT {
                return false;
            }
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
    true
}

fn main() -> Result<()> {
    system::setup_output();
    crash::install();
    let args = Args::parse()?;

    if let Some(pid) = args.restart_from {
        system::wait_for_exit(pid);
    }
    // Satu instance saja; menjalankan island lagi membuka Settings milik yang sudah berjalan. Mode
    // dev (demo, media palsu) boleh berdampingan, jadi tidak ikut memegang pengunci ini.
    let real = !args.demo && !args.fake_media;
    let _instance = if real {
        let mutex = unsafe { CreateMutexW(None, true, w!("Local\\DynamicIsland.dynamicrust")) }?;
        if unsafe { GetLastError() } == ERROR_ALREADY_EXISTS {
            if window::signal_running_instance() {
                println!("Island sudah berjalan — membuka Settings.");
            } else {
                println!("Island sudah berjalan.");
            }
            return Ok(());
        }
        Some(mutex)
    } else {
        None
    };

    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
    }
    window::init_dpi_awareness();

    let clock = Clock::new(args.slowmo);
    let profile = args.stats && std::env::var_os("ISLAND_PROFILE_STARTUP").is_some();
    let stage = |name: &str| {
        if profile {
            println!("[startup] {name}: {:.0} ms", system::ms_since_process_start());
        }
    };
    stage("main");
    // Config dibaca sebelum jendela dibuat agar island langsung muncul di monitor pilihan. Mode demo
    // selalu memakai default dan tidak menyentuh file.
    let config_path = (!args.demo).then(island_config::default_path).flatten();
    let mut startup_problems = Vec::new();
    let config = match &config_path {
        Some(path) => {
            let loaded = island_config::load_or_create(path);
            if let Some(e) = loaded.error {
                eprintln!("[config] {}: {e}", path.display());
                startup_problems.push(i18n::s().config_error.to_string());
            }
            loaded.config
        }
        None => {
            let mut config = Config::default();
            if args.notch {
                config.island.style = IslandStyle::Notch;
            }
            config
        }
    };
    let mut windows = IslandWindows::create(
        Choice::parse(&config.island.monitor),
        config.island.style == IslandStyle::Notch,
    )?;
    stage("jendela");
    let mut renderer = Renderer::new(windows.visual, windows.size(), windows.scale(), true)?;
    stage("renderer");
    let mut app = App::new(Motion {
        reduced: window::reduced_motion(),
    });
    app.debug = args.debug;
    app.log_changes = args.demo || args.stats;

    // API eksternal (named pipe). Mode demo tidak membuka pipe.
    let wake_handle = windows.visual.0 as usize;
    let (ipc, ipc_rx) = if args.demo {
        (None, None)
    } else {
        match ipc_server::IpcServer::start(move || wake_ui(wake_handle)) {
            Ok((server, rx)) => {
                println!("API: {}", server.name);
                (Some(server), Some(rx))
            }
            Err(e) => {
                eprintln!("[api] tidak tersedia: {e:#}");
                (None, None)
            }
        }
    };
    let mut tray = if args.demo {
        None
    } else {
        tray::Tray::add(windows.visual, TRAY_TIP)
            .map_err(|e| eprintln!("[tray] gagal: {e:#}"))
            .ok()
    };
    println!(
        "Island berjalan (adapter {}, skala {:.2}). Klik kanan pil untuk menu, Ctrl+Alt+Q untuk keluar.",
        renderer.adapter,
        windows.scale()
    );

    // Provider media → antrean + bangunkan UI thread.
    let (media_tx, media_rx) = mpsc::channel::<Option<MediaSnapshot>>();
    let wake = windows.visual.0 as usize;
    let media = real.then(|| {
        MediaProvider::spawn(move |snapshot| {
            let _ = media_tx.send(snapshot);
            unsafe {
                let _ = PostMessageW(
                    Some(HWND(wake as *mut _)),
                    window::WM_APP_WAKE,
                    WPARAM(0),
                    LPARAM(0),
                );
            }
        })
    });
    stage("config+tray+api");
    let audio = AudioLevels::spawn();

    // Fase 5: notifikasi, indikator privasi, Focus.
    let problems = apply_config(
        config,
        ApplyMode { first: true, real },
        &mut app,
        &windows,
        &mut renderer,
        tray.as_mut(),
        clock.now(),
    );
    // Crash sebelumnya → beri tahu sekali (log + minidump di %LOCALAPPDATA%\DynamicIsland\crashes).
    if real && let Some(log) = crash::take_unseen() {
        eprintln!("[crash] island sempat berhenti tak terduga: {}", log.display());
        startup_problems.push(i18n::s().crashed.to_string());
    }
    if let Some(kind) = &args.crash_test {
        crash::test(kind);
    }
    // Mode dev (fake-media) sering berjalan berdampingan dengan island asli: hotkey bentrok
    // hanya dicatat, tidak ditampilkan.
    if real {
        startup_problems.extend(problems);
    }
    let (config_tx, config_rx) = mpsc::channel::<Result<Config, String>>();
    if let Some(path) = config_path.clone() {
        let applied = island_config::read_bytes(&path).unwrap_or_default();
        config_watch::spawn(path, applied, move |c| {
            let _ = config_tx.send(c);
            wake_ui(wake);
        });
    }
    let (notif_tx, notif_rx) = mpsc::channel::<NotificationEvent>();
    let _notifications = (!args.demo && !args.no_notifications).then(|| {
        NotificationProvider::spawn(move |event| {
            let _ = notif_tx.send(event);
            wake_ui(wake);
        })
    });
    let (privacy_tx, privacy_rx) = mpsc::channel::<PrivacyState>();
    let _privacy = (!args.demo).then(|| {
        PrivacyProvider::spawn(move |s| {
            let _ = privacy_tx.send(s);
            wake_ui(wake);
        })
    });
    let (focus_tx, focus_rx) = mpsc::channel::<bool>();
    let _focus = (!args.demo).then(|| {
        FocusProvider::spawn(move |on| {
            let _ = focus_tx.send(on);
            wake_ui(wake);
        })
    });
    let (quick_tx, quick_rx) = mpsc::channel::<QuickEvent>();
    let _quick = (!args.demo).then(|| {
        QuickProvider::spawn(move |e| {
            let _ = quick_tx.send(e);
            wake_ui(wake);
        })
    });
    // Pengecekan versi baru (sekali sehari, hanya pemberitahuan). Tidak di mode demo / dev.
    // Versi Microsoft Store (MSIX terpasang) diperbarui oleh Store sendiri; kebijakan Store juga
    // melarang mengarahkan pengguna memperbarui di luar Store, jadi cek ini tidak berjalan di sana.
    let packaged = system::package_family().is_some();
    let (update_tx, update_rx) = mpsc::channel::<update::Release>();
    let updates = real.then(|| {
        update::UpdateChecker::spawn(app.config.general.check_updates && !packaged, move |release| {
            let _ = update_tx.send(release);
            wake_ui(wake);
        })
    });
    // Kirim ke HP lewat QR: server-nya hidup selama `sharing` ada.
    let (send_tx, send_rx) = mpsc::channel::<(u64, island_share::Event, String)>();
    let mut sharing: Option<island_share::Session> = None;
    let (thumb_tx, thumb_rx) = mpsc::channel::<(u64, Artwork)>();
    let _ = THUMBNAILS.set((thumb_tx, wake));
    stage("provider");
    let mut shelf = match dragdrop::Shelf::register(windows.hit_hwnd()) {
        Ok(s) => Some(s),
        Err(e) => {
            eprintln!("[shelf] drag-and-drop tidak tersedia: {e:#}");
            None
        }
    };
    // Timer & stopwatch yang berjalan sebelum island ditutup.
    if real && let Some((saved, ago)) = state::load(unix_now()) {
        app.restore(saved, ago, clock.now());
    }

    // Provider HUD sistem (volume, mic, perangkat audio, jaringan, brightness).
    let (system_tx, system_rx) = mpsc::channel::<SystemEvent>();
    let system = (!args.demo).then(|| {
        SystemProvider::spawn(move |event| {
            let _ = system_tx.send(event);
            unsafe {
                let _ = PostMessageW(
                    Some(HWND(wake as *mut _)),
                    window::WM_APP_WAKE,
                    WPARAM(0),
                    LPARAM(0),
                );
            }
        })
    });

    let mut stats = FrameStats::new();
    let mut fps = FpsMeter::new();
    let mut last_frame_real = f64::NEG_INFINITY;
    let mut next_bars = f64::NEG_INFINITY;
    let exit_at = args.exit_after.map(|s| clock.real_now() + s);
    let demo_start = clock.now();
    let mut demo_step = 0usize;
    let mut demo_track = 1u32;
    let mut demo_swipe = 0.0f32;
    let mut first_frame = true;
    app.set_fullscreen(windows.fullscreen_app_active(), clock.now());
    // Acuan status daya (tanpa alert saat startup).
    app.on_power(window::power_status(), clock.now());
    if args.fake_media {
        app.on_media(Some(demo::media(1, true, unix_now())), clock.now());
    }

    // Sampul lagu yang sedang terbang ke island, dan kapan jendelanya ditutup.
    let mut flight: Option<(render::Flight, f64)> = None;

    let mut ringing = false;
    // Alasan berhenti dicatat di log: island yang "hilang" tanpa baris ini berarti crash atau dihentikan.
    let reason = 'main: loop {
        if !pump_messages() {
            break "jendela ditutup";
        }
        let now = clock.now();
        let unix = unix_now();

        // 1. Input & event sistem.
        let mut effects = Vec::new();
        for event in window::take_events() {
            match event {
                UiEvent::Down(b, x, y) => {
                    let (cx, cy) = windows.to_canvas(x, y);
                    effects.extend(app.on_down(b, cx, cy, now));
                }
                UiEvent::Up(b, x, y) => {
                    let (cx, cy) = windows.to_canvas(x, y);
                    effects.extend(app.on_up(b, cx, cy, now, unix));
                }
                UiEvent::Move(..) if windows.edge_move(clock.real_now()) => {}
                UiEvent::Move(x, y) => {
                    let (cx, cy) = windows.to_canvas(x, y);
                    effects.extend(app.on_move(cx, cy, now));
                }
                UiEvent::Leave => app.on_leave(now),
                UiEvent::Touch(phase, x, y) => {
                    let (cx, cy) = windows.screen_to_canvas(x, y);
                    effects.extend(app.on_touch(phase, cx, cy, now, unix));
                }
                UiEvent::Hotkey(Hotkey::Quit) => break 'main "hotkey",
                UiEvent::Hotkey(key) => effects.extend(app.on_hotkey(key, now)),
                UiEvent::Foreground => {
                    windows.foreground_changed();
                    if windows.active_monitor_changed() {
                        relayout(&mut windows, &mut renderer, &mut app)?;
                    }
                    windows.raise();
                    app.set_fullscreen(windows.fullscreen_app_active(), now);
                }
                UiEvent::DisplayChanged => {
                    relayout(&mut windows, &mut renderer, &mut app)?;
                    app.set_fullscreen(windows.fullscreen_app_active(), now);
                }
                UiEvent::SettingsChanged => {
                    apply_accessibility(&mut app, &mut renderer);
                    if let Some(t) = &mut tray {
                        refresh_tray(t, &app);
                    }
                }
                UiEvent::Tray(Button::Left) => {
                    if !app.untuck(now) {
                        effects.push(Effect::OpenSettings);
                    }
                }
                UiEvent::OpenSettings => {
                    app.untuck(now);
                    effects.push(Effect::OpenSettings);
                }
                UiEvent::Tray(_) => {
                    if let Some(id) = windows.popup_menu(&app.tray_menu_items(), false) {
                        effects.extend(app.on_menu(id, now, unix));
                    }
                }
                UiEvent::TaskbarCreated => {
                    if let Some(t) = &mut tray {
                        t.readd();
                    }
                }
                UiEvent::Wake => {}
                UiEvent::Wheel { delta, shift: false } => effects.extend(app.on_wheel(delta, now)),
                UiEvent::Wheel { delta, shift: true } => {
                    effects.extend(app.on_shift_wheel(delta, now, unix));
                }
                UiEvent::Power => app.on_power(window::power_status(), now),
                UiEvent::Brightness(level) => app.on_brightness(level, now),
                UiEvent::Unlocked => app.show_alert(AlertKind::Unlocked, now),
                UiEvent::KeyLock(key, on) => app.show_alert(AlertKind::KeyLock { key, on }, now),
                UiEvent::DropHover(on) => app.set_drop_hover(on, now),
                UiEvent::DropFiles(paths) => app.add_files(shelf_files(paths), now),
            }
        }
        while let Ok(snapshot) = media_rx.try_recv() {
            if clock.real_now() > FLIGHT_QUIET {
                let started = start_absorb(
                    snapshot.as_ref(),
                    apps::window_rect,
                    &windows,
                    &mut renderer,
                    &mut app,
                    &clock,
                );
                flight = started.or(flight);
            }
            app.on_media(snapshot, now);
        }
        if flight.as_ref().is_some_and(|(_, until)| now >= *until) {
            flight = None;
        }
        while let Ok(event) = system_rx.try_recv() {
            app.on_system(event, now);
        }
        while let Ok(event) = notif_rx.try_recv() {
            app.on_notification(event, now);
        }
        while let Ok(s) = privacy_rx.try_recv() {
            app.on_privacy(s, now);
        }
        while let Ok(on) = focus_rx.try_recv() {
            app.on_focus(on, now);
        }
        while let Ok(event) = quick_rx.try_recv() {
            app.on_quick(event, now);
        }
        while let Ok((id, art)) = thumb_rx.try_recv() {
            app.set_shelf_icon(id, art);
        }
        while let Ok((id, event, wifi)) = send_rx.try_recv() {
            app.on_send(id, event, wifi, now);
        }
        while let Ok(release) = update_rx.try_recv() {
            app.on_update(release.version, release.url, now);
        }
        if let Some(rx) = &ipc_rx {
            while let Ok(cmd) = rx.try_recv() {
                handle_ipc(cmd, &mut app, now);
            }
        }
        while let Ok(result) = config_rx.try_recv() {
            match result {
                Ok(config) => {
                    let problems = apply_config(
                        config,
                        ApplyMode { first: false, real },
                        &mut app,
                        &windows,
                        &mut renderer,
                        tray.as_mut(),
                        now,
                    );
                    let island = &app.config.island;
                    if windows.set_layout(Choice::parse(&island.monitor), island.style == IslandStyle::Notch)
                    {
                        relayout(&mut windows, &mut renderer, &mut app)?;
                        app.set_fullscreen(windows.fullscreen_app_active(), now);
                    }
                    if let Some(u) = &updates {
                        u.set_enabled(app.config.general.check_updates && !packaged);
                    }
                    if let Some(p) = problems.first() {
                        app.show_alert(
                            AlertKind::Notice {
                                text: p.clone(),
                                warning: true,
                            },
                            now,
                        );
                    }
                }
                Err(e) => {
                    eprintln!("[config] tidak valid: {e}");
                    let text = i18n::s().config_error.to_string();
                    app.show_alert(AlertKind::Notice { text, warning: true }, now);
                }
            }
        }
        if let Some(p) = startup_problems.pop() {
            app.show_alert(
                AlertKind::Notice {
                    text: p,
                    warning: true,
                },
                now,
            );
            startup_problems.clear();
        }

        // 2. Skenario demo.
        if args.demo {
            while let Some(&(at, step)) = demo::SCRIPT.get(demo_step) {
                if now - demo_start < at {
                    break;
                }
                demo_step += 1;
                if let demo::Step::Play(track) = step {
                    // Seolah-olah app musiknya memenuhi monitor: sampul berangkat dari tengah layar.
                    let started = start_absorb(
                        Some(&demo::media(track, true, unix)),
                        |_| Some(windows.monitor_bounds()),
                        &windows,
                        &mut renderer,
                        &mut app,
                        &clock,
                    );
                    flight = started.or(flight);
                }
                if !demo::apply(step, &mut app, now, unix, &mut demo_track, &mut demo_swipe) {
                    break 'main "demo selesai";
                }
            }
        }
        if exit_at.is_some_and(|t| clock.real_now() >= t) {
            break "--exit-after";
        }

        if windows.poll_edge(clock.real_now()) {
            app.peek(now);
        }

        // 3. Timer, lalu efek ke dunia luar.
        effects.extend(app.tick(now));
        while let Some(effect) = effects.pop() {
            match effect {
                Effect::Media(cmd) => {
                    if let Some(m) = &media {
                        m.send(cmd);
                    }
                }
                Effect::Volume(delta) => {
                    if let Some(s) = &system {
                        s.send(SystemCommand::VolumeStep(delta));
                    }
                }
                Effect::OpenSource(app_id) => apps::activate(&app_id),
                Effect::OpenFile(path) => files::open(&path),
                Effect::OpenUri(uri) => island_providers::apps::open_uri(uri),
                Effect::OpenUrl(url) => island_providers::apps::open_uri(&url),
                Effect::DragOut(paths) => {
                    if let Some(s) = &shelf
                        && let Err(e) = s.drag_out(&paths)
                    {
                        eprintln!("[shelf] drag keluar gagal: {e:#}");
                    }
                    app.on_leave(clock.now());
                }
                Effect::Share(paths) => {
                    if let Some(s) = &mut shelf {
                        windows.prepare_share();
                        if let Err(e) = s.share(&paths) {
                            eprintln!("[shelf] bagikan gagal: {e:#}");
                            windows.give_back_focus();
                        }
                    }
                }
                Effect::Send { id, paths, hotspot } => {
                    drop(sharing.take());
                    sharing = Some(share_to_phone(id, paths, hotspot, real, send_tx.clone(), wake));
                }
                Effect::ContextMenu { touch } => {
                    if let Some(id) = windows.popup_menu(&app.menu_items(), touch) {
                        effects.extend(app.on_menu(id, clock.now(), unix_now()));
                    }
                }
                Effect::Sound(sound) => {
                    if !args.demo {
                        play(sound);
                    }
                }
                Effect::OpenSettings => system::open_settings(config_path.as_deref()),
                Effect::OpenConfig => {
                    if let Some(p) = &config_path {
                        system::open_in_editor(p);
                    }
                }
                Effect::SaveConfig(config) => {
                    if let Some(p) = &config_path
                        && let Err(e) = island_config::save(p, &config)
                    {
                        eprintln!("[config] gagal menyimpan: {e}");
                    }
                }
                Effect::Restart => match system::spawn_replacement() {
                    Ok(()) => break 'main "mulai ulang dari menu",
                    Err(e) => eprintln!("[restart] gagal: {e}"),
                },
                Effect::Quit => break 'main "menu",
            }
        }
        if app.take_send_stop() {
            drop(sharing.take());
        }
        if let Some(t) = tray.as_mut().filter(|t| t.dim != app.tucked()) {
            refresh_tray(t, &app);
        }
        let events = app.take_ipc_events();
        if let Some(server) = &ipc {
            server.set_enabled(API_ENABLED.load(std::sync::atomic::Ordering::Relaxed));
            for event in &events {
                if let island_ipc::Event::Ended { id, .. } = event {
                    server.forget(id);
                }
                server.broadcast(event);
            }
        }
        // Deringan berakhir (dihentikan, diulang, kedaluwarsa) → suaranya ikut berhenti.
        if std::mem::replace(&mut ringing, app.timer_ringing()) && !ringing {
            stop_sound();
        }
        if app.take_state_changed() && real {
            state::save(&app.saved_state(clock.now()), unix_now());
        }
        audio.set_enabled(app.audio_wanted() && !args.demo && !args.fake_media);

        // 4. Gambar jika perlu: animasi, perubahan, atau konten hidup (≈60 fps).
        let real = clock.real_now();
        // Konten hidup (visualizer, marquee) ±60 fps: bangun sedikit sebelum jadwal, lalu
        // waitable swapchain menyelaraskan frame ke vblank berikutnya.
        let next_live = last_frame_real + LIVE_INTERVAL - 0.004;
        // Tanpa lapisan bar DComp (fallback), bar butuh frame penuh seperti konten hidup lain.
        let live = app.live_frames() || (app.bars_live() && !renderer.has_bar_layer());
        let continuous_due = live && real >= next_live;

        // Bar visualizer: keyframe ke DWM ±20×/dtk, tanpa Present.
        let bars_live = app.bars_live() && renderer.has_bar_layer();
        if bars_live && real >= next_bars {
            let levels = (audio.is_live() && !args.demo && !args.fake_media).then(|| audio.levels());
            if let Err(e) = renderer.animate_bars(levels, now) {
                eprintln!("[render] animasi bar gagal: {e:#}");
            }
            next_bars = real + render::BAR_INTERVAL;
        }
        if app.needs_frame(now) || continuous_due {
            if let Some(handle) = renderer.waitable() {
                let r = unsafe {
                    MsgWaitForMultipleObjectsEx(Some(&[handle]), 100, QS_ALLINPUT, MWMO_INPUTAVAILABLE)
                };
                if r != WAIT_OBJECT_0 && r != WAIT_TIMEOUT {
                    continue; // ada pesan; proses dulu
                }
            }
            let frame_real = clock.real_now();
            let cpu = Instant::now();
            let vblank = clock.next_vblank();
            let t = vblank.map_or_else(|| clock.now(), |(v, _)| v);

            app.update_scene(t, unix_now());
            let hit = app.hit_shape(t);
            windows.set_hit_shape(hit, frame_real);
            let images = app.images();
            for art in &images {
                renderer.ensure_image(art)?;
            }
            renderer.retain_images(&images.iter().map(|a| a.id).collect::<Vec<_>>());

            let overlay = app.debug.then(|| fps.text.clone());
            let placed = app.placed(t);
            let input = FrameInput {
                shape: app.geometry(t),
                line: app.line_color(),
                nodes: &placed,
                levels: (audio.is_live() && !args.demo && !args.fake_media).then(|| audio.levels()),
                now: t,
                hovered: app.hovered(),
                pressed: app.pressed_key(),
                scrubbing: app.scrubbing(),
                transitioning: app.is_animating(t),
                blur: app.motion.blur(),
                overlay: overlay.as_deref(),
            };
            let result = renderer.render(&input);
            drop(placed);
            if let Err(e) = result {
                if is_device_lost(&e) {
                    eprintln!("[render] GPU hilang, membuat ulang renderer");
                    renderer = Renderer::new(windows.visual, windows.size(), windows.scale(), true)?;
                    app.invalidate();
                    continue;
                }
                return Err(e);
            }
            if first_frame {
                windows.set_visible(true);
                first_frame = false;
                if args.stats || args.demo {
                    println!(
                        "[startup] frame pertama {:.0} ms sejak proses dibuat",
                        system::ms_since_process_start()
                    );
                }
            }
            windows.set_visible(!app.fully_hidden(t));

            let cpu_ms = cpu.elapsed().as_secs_f64() * 1000.0;
            let animating = app.is_animating(t);
            stats.record(frame_real, vblank.map(|(_, p)| p), cpu_ms, animating);
            fps.frame(frame_real, cpu_ms);
            app.after_frame(t);
            last_frame_real = frame_real;
            if app.debug {
                app.invalidate();
            }
        } else {
            // Diam: tidur total sampai ada pesan, timer, atau frame hidup berikutnya.
            let mut timeout = INFINITE;
            if let Some(d) = app.next_deadline(now) {
                timeout = timeout.min(clock.to_real_ms(d - now));
            }
            if let Some(t) = windows.edge_deadline() {
                timeout = timeout.min(((t - clock.real_now()).max(0.0) * 1000.0).ceil() as u32);
            }
            if live {
                let wait = (next_live - real).max(0.0);
                timeout = timeout.min((wait * 1000.0).ceil() as u32);
            }
            if bars_live {
                let wait = (next_bars - real).max(0.0);
                timeout = timeout.min((wait * 1000.0).ceil() as u32);
            }
            if args.demo
                && let Some(&(at, _)) = demo::SCRIPT.get(demo_step)
            {
                timeout = timeout.min(clock.to_real_ms(demo_start + at - now));
            }
            if let Some(t) = exit_at {
                timeout = timeout.min(((t - real).max(0.0) * 1000.0).ceil() as u32);
            }
            unsafe {
                MsgWaitForMultipleObjectsEx(None, timeout, QS_ALLINPUT, MWMO_INPUTAVAILABLE);
            }
        }
    };
    println!("[keluar] {reason} (unix {:.0})", unix_now());

    if real {
        state::save(&app.saved_state(clock.now()), unix_now());
    }
    if args.demo || args.stats {
        stats.summary();
    }
    Ok(())
}
