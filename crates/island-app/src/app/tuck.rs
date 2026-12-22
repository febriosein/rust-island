//! Sembunyi dan tampil: pil menjadi garis tipis di tepi atas layar, mengintip sebentar, lalu kembali.
//! Gerakannya berpasangan: ke atas = pergi, ke bawah = menetap lagi.

use island_config::HiddenAlerts;

use super::*;

/// Petunjuk cara memunculkan island lagi tampil pada beberapa kali pertama saja.
const HINTS: u32 = 3;
/// Jarak geser ke atas/bawah (DIP) yang berlaku. Pendek, karena pil hanya ±28 DIP dari tepi layar.
const TUCK_DRAG: f32 = 12.0;
/// Mengintip selagi mouse ditekan atau file diseret: periksa lagi setelah ini.
const PEEK_BUSY: f64 = 0.3;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum Tuck {
    /// Island tampil seperti biasa.
    #[default]
    Out,
    /// Tinggal garis tipis; yang penting (panggilan, alarm) tetap muncul sebentar.
    In,
    /// Tampil sementara: menjadi garis lagi setelah kursor pergi.
    Peek,
}

impl App {
    /// Disembunyikan pengguna (juga selagi mengintip).
    pub fn tucked(&self) -> bool {
        self.tuck != Tuck::Out
    }

    /// Tidak ada yang boleh menghalangi klik: hanya tepi atas layar yang diawasi.
    pub(super) fn click_through(&self) -> bool {
        self.tuck == Tuck::In
            && match self.presentation {
                Presentation::Tucked | Presentation::Hidden => true,
                Presentation::Alert(_) => self.hinting(),
                _ => false,
            }
    }

    fn hinting(&self) -> bool {
        self.alert.as_ref().is_some_and(|a| a.kind == AlertKind::TuckHint)
    }

    /// Area klik mencakup celah sampai tepi layar: kursor yang memunculkan island ada di sana.
    pub(super) fn reaches_edge(&self) -> bool {
        self.shape.notch() || self.tuck == Tuck::Peek
    }

    pub(super) fn visibility(&self) -> Visibility {
        if self.fullscreen {
            Visibility::Hidden
        } else if self.tuck == Tuck::In {
            Visibility::Tucked
        } else {
            Visibility::Shown
        }
    }

    /// Boleh muncul sekarang? Selalu, kecuali island sedang disembunyikan.
    pub(super) fn passes(&self, important: bool) -> bool {
        self.tuck != Tuck::In
            || match self.config.island.alerts_when_hidden {
                HiddenAlerts::All => true,
                HiddenAlerts::Important => important,
                HiddenAlerts::None => false,
            }
    }

    pub(super) fn important(kind: &AlertKind) -> bool {
        matches!(
            kind,
            AlertKind::LowBattery { .. } | AlertKind::Notification { call: true, .. }
        )
    }

    /// Sembunyikan island: apa pun yang sedang tampil ikut pergi, kecuali alarm yang berdering.
    pub fn tuck_in(&mut self, now: f64) {
        self.tuck = Tuck::In;
        self.peek_until = None;
        self.alert = None;
        if !(self.ringing_since.is_some() && self.passes(true)) {
            self.expanded = None;
        }
        self.press = None;
        self.scrub = None;
        self.collapse_at = None;
        self.hovering = false;
        self.hovered = None;
        self.shape.set_pressed(false, now, &self.motion);
        self.shape.set_hover(false, now, &self.motion);
        self.shape.release_drag(now, &self.motion);
        // QR yang belum dipakai tidak boleh dilayani tanpa terlihat.
        self.swipe_send(now);
        if self.tuck_hints < HINTS && self.expanded.is_none() && !self.fullscreen {
            self.tuck_hints += 1;
            self.state_changed = true;
            self.alert = Some(Alert::new(AlertKind::TuckHint, now));
        }
        self.recompute(now);
        self.dirty = true;
    }

    /// Tampilkan island seterusnya. `false` = memang tidak sedang disembunyikan.
    pub fn untuck(&mut self, now: f64) -> bool {
        if !self.tucked() {
            return false;
        }
        self.reveal(Tuck::Out, now);
        true
    }

    /// Kursor diam di tepi atas layar (atau jari menyentuhnya): tampil selama kursor ada di sana.
    pub fn peek(&mut self, now: f64) {
        if self.tuck == Tuck::In && !self.fullscreen {
            self.reveal(Tuck::Peek, now);
            // Bila kursornya tidak pernah sampai ke island.
            self.leave_peek(self.config.island.auto_collapse, now);
        }
    }

    fn reveal(&mut self, to: Tuck, now: f64) {
        self.tuck = to;
        self.peek_until = None;
        if self.hinting() {
            self.alert = None;
        }
        if self.ringing_since.is_some() {
            self.expanded = Some(ActivityKind::Timer);
        }
        self.recompute(now);
        self.dirty = true;
    }

    pub(super) fn toggle_tuck(&mut self, now: f64) {
        if !self.untuck(now) {
            self.tuck_in(now);
        }
    }

    /// Kursor atau jari meninggalkan island yang sedang mengintip.
    pub(super) fn leave_peek(&mut self, delay: f64, now: f64) {
        if self.tuck == Tuck::Peek {
            self.peek_until = Some(now + delay);
        }
    }

    pub(super) fn tick_tuck(&mut self, now: f64) {
        if self.peek_until.is_none_or(|t| now < t) {
            return;
        }
        if self.press.is_some() || self.drop_hover {
            self.peek_until = Some(now + PEEK_BUSY);
            return;
        }
        // Kartu yang memang tetap terbuka (QR, alarm) ditunggu sampai selesai: `present`
        // menampilkannya juga selagi tersembunyi.
        self.tuck = Tuck::In;
        self.peek_until = None;
        self.hovering = false;
        self.shape.set_hover(false, now, &self.motion);
        if self
            .alert
            .as_ref()
            .is_some_and(|a| !self.passes(Self::important(&a.kind)))
        {
            self.alert = None;
        }
        self.dirty = true;
    }

    /// Seretan vertikal dilepas: ke atas menutup kartu, alert, atau menyembunyikan pil; ke bawah
    /// membuat island yang mengintip menetap.
    pub(super) fn end_lift(&mut self, press: &Press, y: f32, now: f64) {
        let dy = y - press.start_y;
        let far = if press.touch || !self.is_pill() {
            TOUCH_CLOSE
        } else {
            TUCK_DRAG
        };
        if dy <= -far || self.hits_top(dy, y) {
            match self.presentation {
                Presentation::Expanded(_) if self.ringing_open() => {}
                Presentation::Expanded(_) => self.set_expanded(None, now),
                Presentation::Alert(_) => self.dismiss_alert(now),
                _ => self.tuck_in(now),
            }
        } else if dy >= far && self.tuck == Tuck::Peek {
            self.reveal(Tuck::Out, now);
        }
        self.shape.release_lift(now, &self.motion);
    }

    /// Seretan ini vertikal? Arahnya dikunci dari gerakan pertama yang jelas.
    pub(super) fn lifts(&self, p: &Press, dx: f32, y: f32) -> bool {
        let dy = y - p.start_y;
        // Klik yang sedikit goyang pada tombol kartu tetap klik.
        let start = if p.touch || !self.is_pill() {
            TOUCH_SLOP
        } else {
            DRAG_START
        };
        dy.abs() > dx.abs()
            && (dy < 0.0 || self.tuck == Tuck::Peek)
            && (dy.abs() > start || self.hits_top(dy, y))
    }

    fn is_pill(&self) -> bool {
        matches!(
            self.presentation,
            Presentation::Idle | Presentation::Compact(_) | Presentation::Split { .. }
        )
    }

    /// Digeser ke atas sampai mentok di tepi layar: di sana tidak ada ruang untuk jarak penuh.
    fn hits_top(&self, dy: f32, y: f32) -> bool {
        dy < -DRAG_START && y <= self.screen_top() + 1.0
    }

    /// Tepi atas layar dalam DIP kanvas. Di mode notch kanvasnya sendiri digeser ke atas.
    pub(super) fn screen_top(&self) -> f32 {
        if self.shape.notch() {
            island_core::shape::TOP
        } else {
            0.0
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::media;
    use super::*;
    use crate::window::HitShape;

    const X: f32 = 240.0;

    /// Island yang sudah pernah menampilkan semua petunjuknya.
    fn app(style: IslandStyle) -> App {
        let mut app = App::new(Motion::default());
        let mut c = Config::default();
        c.island.style = style;
        app.apply_config(c, 0.0);
        app.tuck_hints = HINTS;
        app
    }

    fn settle(app: &mut App, from: f64, secs: f64) -> f64 {
        let mut now = from;
        while now < from + secs {
            now += 1.0 / 60.0;
            app.tick(now);
            app.update_scene(now, 0.0);
            app.after_frame(now);
        }
        now
    }

    /// Tekan di `from`, geser ke `to` dalam beberapa langkah, lepas.
    fn drag(app: &mut App, from: (f32, f32), to: (f32, f32), now: f64) {
        app.on_move(from.0, from.1, now);
        app.on_down(Button::Left, from.0, from.1, now);
        for i in 1..=4 {
            let k = i as f32 / 4.0;
            let (x, y) = (from.0 + (to.0 - from.0) * k, from.1 + (to.1 - from.1) * k);
            app.on_move(x, y, now + 0.02 * i as f64);
        }
        app.on_up(Button::Left, to.0, to.1, now + 0.1, 0.0);
    }

    fn call() -> NotificationEvent {
        note(true)
    }

    fn note(is_call: bool) -> NotificationEvent {
        NotificationEvent {
            id: 1,
            app_id: "App".into(),
            app_name: "App".into(),
            title: "Judul".into(),
            body: "Isi".into(),
            icon: None,
            is_call,
        }
    }

    #[test]
    fn flick_up_hides_everything_and_lets_clicks_through_at_once() {
        for style in [IslandStyle::Pill, IslandStyle::Notch] {
            let mut app = app(style);
            app.on_media(Some(media(PlaybackStatus::Playing)), 0.0);
            let now = settle(&mut app, 0.0, 3.0);
            drag(&mut app, (X, 30.0), (X + 4.0, 12.0), now);
            assert_eq!(app.presentation, Presentation::Tucked, "{style:?}");
            // Tanpa menunggu animasinya selesai.
            assert!(app.hit_shape(now + 0.1).sensor);
            assert!(app.tucked() && !app.audio_wanted());
            let now = settle(&mut app, now, 1.0);
            assert!(!app.is_animating(now) && !app.needs_frame(now));
            // Sensornya tepat di garis, bukan di atas layar.
            assert_eq!(app.hit_shape(now).pill.y, app.geometry(now).pill().y, "{style:?}");
        }
    }

    #[test]
    fn a_flick_too_fast_for_a_second_move_still_works() {
        let mut app = app(IslandStyle::Pill);
        app.on_move(X, 28.0, 0.0);
        app.on_down(Button::Left, X, 28.0, 0.0);
        app.on_move(X, 0.0, 0.01); // langsung mentok di tepi layar
        app.on_up(Button::Left, X, 0.0, 0.02, 0.0);
        assert_eq!(app.presentation, Presentation::Tucked);
    }

    #[test]
    fn small_or_sideways_drags_do_not_hide_it() {
        let mut app = app(IslandStyle::Pill);
        app.on_media(Some(media(PlaybackStatus::Playing)), 0.0);
        let now = settle(&mut app, 0.0, 3.0);
        drag(&mut app, (X, 35.0), (X, 27.0), now); // terlalu pendek
        assert_eq!(app.presentation, Presentation::Compact(ActivityKind::Media));
        drag(&mut app, (X, 20.0), (X, 40.0), now + 1.0); // ke bawah, masih di pil: klik biasa
        assert_eq!(app.presentation, Presentation::Expanded(ActivityKind::Media));
        app.set_expanded(None, now + 1.2);
        let now = settle(&mut app, now + 1.2, 2.0);
        drag(&mut app, (X, 40.0), (X + 60.0, 15.0), now + 2.0); // ke samping: aktivitasnya saja
        assert!(!app.tucked() && app.is_hidden(ActivityKind::Media));
    }

    #[test]
    fn shaky_clicks_are_still_clicks() {
        // Notch diklik dengan kursor yang terdorong sampai mentok di tepi layar.
        let mut app = app(IslandStyle::Notch);
        app.on_media(Some(media(PlaybackStatus::Playing)), 0.0);
        let now = settle(&mut app, 0.0, 3.0);
        drag(&mut app, (X, 15.0), (X, 10.0), now);
        assert_eq!(app.presentation, Presentation::Expanded(ActivityKind::Media));
        // Tombol di kartu, bergeser 8 DIP selagi ditekan.
        let now = settle(&mut app, now, 3.0);
        let play = app
            .placed(now)
            .iter()
            .find(|p| p.node.action == Some(Action::MediaToggle))
            .map(|p| p.node.frame)
            .expect("tombol putar");
        let (x, y) = (play.center_x(), play.center_y());
        app.on_move(x, y + 4.0, now);
        app.on_down(Button::Left, x, y + 4.0, now);
        app.on_move(x, y - 4.0, now + 0.05);
        let effects = app.on_up(Button::Left, x, y - 4.0, now + 0.1, 0.0);
        assert!(
            effects.iter().any(|e| matches!(e, Effect::Media(_))),
            "{effects:?}"
        );
    }

    #[test]
    fn swiping_up_a_card_closes_the_card_first() {
        let mut app = app(IslandStyle::Pill);
        app.on_media(Some(media(PlaybackStatus::Playing)), 0.0);
        app.set_expanded(Some(ActivityKind::Media), 0.0);
        let now = settle(&mut app, 0.0, 3.0);
        drag(&mut app, (X, 200.0), (X, 150.0), now);
        assert_eq!(app.presentation, Presentation::Compact(ActivityKind::Media));
        let now = settle(&mut app, now, 3.0);
        drag(&mut app, (X, 30.0), (X, 10.0), now);
        assert_eq!(app.presentation, Presentation::Tucked);
    }

    #[test]
    fn touch_flick_hides_and_touching_the_line_peeks() {
        let mut app = app(IslandStyle::Pill);
        app.on_touch(TouchPhase::Down, X, 30.0, 0.0, 0.0);
        app.on_touch(TouchPhase::Move, X, 15.0, 0.05, 0.0);
        app.on_touch(TouchPhase::Move, X, 5.0, 0.1, 0.0);
        app.on_touch(TouchPhase::Up, X, 5.0, 0.12, 0.0);
        assert_eq!(app.presentation, Presentation::Tucked);
        app.on_touch(TouchPhase::Down, X, 1.0, 2.0, 0.0);
        app.on_touch(TouchPhase::Up, X, 1.0, 2.1, 0.0);
        assert_eq!(app.presentation, Presentation::Idle);
        settle(&mut app, 2.1, TOUCH_COLLAPSE - 1.0);
        assert_eq!(
            app.presentation,
            Presentation::Idle,
            "jari sudah pergi: tunggu lebih lama"
        );
        settle(&mut app, 2.1, TOUCH_COLLAPSE + 1.0);
        assert_eq!(app.presentation, Presentation::Tucked);
    }

    #[test]
    fn a_finger_can_pull_the_island_out_and_pin_it() {
        for style in [IslandStyle::Pill, IslandStyle::Notch] {
            let mut app = app(style);
            app.on_media(Some(media(PlaybackStatus::Playing)), 0.0);
            app.tuck_in(1.0);
            let swipe = |app: &mut App, from: f32, dy: f32, now: f64| {
                app.on_touch(TouchPhase::Down, X, from, now, 0.0);
                for i in 1..=6 {
                    let t = now + 0.02 * i as f64;
                    app.on_touch(TouchPhase::Move, X, from + dy * i as f32 / 6.0, t, 0.0);
                }
                app.on_touch(TouchPhase::Up, X, from + dy, now + 0.13, 0.0);
            };
            let top = app.screen_top();
            swipe(&mut app, top + 1.0, 60.0, 3.0);
            let now = settle(&mut app, 3.2, 0.8);
            assert_eq!(app.presentation, Presentation::Compact(ActivityKind::Media));
            assert_eq!(app.tuck, Tuck::Peek, "{style:?}");
            swipe(&mut app, 26.0, 32.0, now);
            assert_eq!(app.tuck, Tuck::Out, "{style:?}");
            settle(&mut app, now + 0.2, 10.0);
            assert_eq!(app.presentation, Presentation::Compact(ActivityKind::Media));
        }
    }

    #[test]
    fn peeking_lasts_while_the_cursor_stays_and_can_be_pinned() {
        let mut app = app(IslandStyle::Pill);
        app.on_media(Some(media(PlaybackStatus::Playing)), 0.0);
        app.tuck_in(1.0);
        app.peek(5.0);
        assert_eq!(app.presentation, Presentation::Compact(ActivityKind::Media));
        // Kursor masih di tepi layar, di atas pil: area klik mencakupnya.
        let hit: HitShape = app.hit_shape(5.0);
        assert!(!hit.sensor && hit.to_edge);
        app.on_move(X, 0.0, 5.1);
        settle(&mut app, 5.1, 10.0);
        assert!(matches!(app.presentation, Presentation::Compact(_)));
        // Pergi: menjadi garis lagi.
        app.on_leave(16.0);
        settle(&mut app, 16.0, 1.0);
        assert!(matches!(app.presentation, Presentation::Compact(_)));
        settle(&mut app, 17.0, 1.0);
        assert_eq!(app.presentation, Presentation::Tucked);
        // Geser ke bawah: menetap.
        app.peek(20.0);
        drag(&mut app, (X, 20.0), (X, 40.0), 20.5);
        assert!(!app.tucked());
        app.on_leave(21.0);
        settle(&mut app, 21.0, 10.0);
        assert!(matches!(app.presentation, Presentation::Compact(_)));
    }

    #[test]
    fn a_peek_that_the_cursor_never_reaches_goes_away() {
        let mut app = app(IslandStyle::Pill);
        app.tuck_in(1.0);
        app.peek(2.0);
        settle(&mut app, 2.0, 2.0);
        assert_eq!(app.presentation, Presentation::Tucked);
        assert_eq!(app.peek_until, None);
    }

    #[test]
    fn clicking_while_peeking_opens_the_card_and_both_leave_together() {
        let mut app = app(IslandStyle::Pill);
        app.on_media(Some(media(PlaybackStatus::Playing)), 0.0);
        app.tuck_in(1.0);
        app.peek(2.0);
        settle(&mut app, 2.0, 1.0);
        app.on_move(X, 0.0, 3.0);
        app.on_down(Button::Left, X, 0.0, 3.0); // klik di tepi layar, di atas pil
        app.on_up(Button::Left, X, 0.0, 3.05, 0.0);
        assert_eq!(app.presentation, Presentation::Expanded(ActivityKind::Media));
        app.on_leave(6.0);
        settle(&mut app, 6.0, 1.8);
        assert_eq!(app.presentation, Presentation::Tucked);
    }

    #[test]
    fn only_important_alerts_come_through() {
        let volume = AlertKind::Volume {
            level: 0.5,
            muted: false,
        };
        let battery = AlertKind::LowBattery { percent: 10 };
        for (setting, shows) in [
            (HiddenAlerts::Important, [false, true, false, true]),
            (HiddenAlerts::All, [true; 4]),
            (HiddenAlerts::None, [false; 4]),
        ] {
            let mut app = app(IslandStyle::Pill);
            app.config.island.alerts_when_hidden = setting;
            app.tuck_in(0.0);
            let mut now = 0.0;
            for (i, expected) in shows.into_iter().enumerate() {
                now += 60.0;
                match i {
                    0 => app.show_alert(volume.clone(), now),
                    1 => app.show_alert(battery.clone(), now),
                    2 => app.on_notification(note(false), now),
                    _ => app.on_notification(call(), now),
                }
                let shown = matches!(app.presentation, Presentation::Alert(_));
                assert_eq!(shown, expected, "{setting:?} alert ke-{i}");
                assert_eq!(app.hit_shape(now + 5.0).sensor, !expected);
                now = settle(&mut app, now, 20.0);
                assert_eq!(app.presentation, Presentation::Tucked, "tersembunyi lagi sendiri");
            }
        }
    }

    #[test]
    fn the_alarm_rings_visibly_and_then_hides_again() {
        let mut app = app(IslandStyle::Pill);
        app.start_timer(2.0, 0.0);
        app.tuck_in(0.5);
        assert_eq!(app.presentation, Presentation::Tucked);
        let now = settle(&mut app, 0.5, 2.0);
        assert_eq!(app.presentation, Presentation::Expanded(ActivityKind::Timer));
        // Alarm tidak bisa disembunyikan, hanya dihentikan.
        app.on_hotkey(Hotkey::Hide, now);
        app.on_hotkey(Hotkey::Hide, now);
        assert_eq!(app.presentation, Presentation::Expanded(ActivityKind::Timer));
        app.cancel_timer(now);
        assert_eq!(app.presentation, Presentation::Tucked);
    }

    #[test]
    fn hotkey_menu_and_tray_agree() {
        let mut app = app(IslandStyle::Pill);
        let label = |app: &App| {
            let find = |items: Vec<MenuItem>| items.into_iter().find(|i| i.id == MENU_TUCK).unwrap().text;
            let (a, b) = (find(app.menu_items()), find(app.tray_menu_items()));
            assert_eq!(a, b);
            a
        };
        assert_eq!(app.menu_items()[0].id, MENU_TUCK, "baris pertama");
        assert_eq!(label(&app), "Sembunyikan island\tCtrl+Alt+H");
        app.on_hotkey(Hotkey::Hide, 1.0);
        assert_eq!(app.presentation, Presentation::Tucked);
        assert_eq!(label(&app), "Tampilkan island\tCtrl+Alt+H");
        app.on_hotkey(Hotkey::Hide, 2.0);
        assert_eq!(app.presentation, Presentation::Idle);
        app.on_menu(MENU_TUCK, 3.0, 0.0);
        app.peek(4.0);
        assert_eq!(label(&app), "Tampilkan island\tCtrl+Alt+H");
        app.on_menu(MENU_TUCK, 5.0, 0.0);
        assert!(!app.tucked());
        assert!(
            !app.untuck(6.0),
            "klik tray membuka Pengaturan bila island tampil"
        );
    }

    #[test]
    fn open_hotkey_shows_the_card_without_unhiding() {
        let mut app = app(IslandStyle::Pill);
        app.on_media(Some(media(PlaybackStatus::Playing)), 0.0);
        app.tuck_in(1.0);
        app.on_hotkey(Hotkey::Expand, 2.0);
        assert_eq!(app.presentation, Presentation::Expanded(ActivityKind::Media));
        app.on_hotkey(Hotkey::Expand, 4.0);
        assert_eq!(app.presentation, Presentation::Tucked);
    }

    #[test]
    fn dropping_files_on_the_line_opens_the_shelf() {
        let mut app = app(IslandStyle::Pill);
        app.tuck_in(0.0);
        app.set_drop_hover(true, 1.0);
        assert_eq!(app.presentation, Presentation::Expanded(ActivityKind::Shelf));
        app.set_drop_hover(false, 2.0);
        assert_eq!(app.presentation, Presentation::Tucked);
    }

    #[test]
    fn the_hint_shows_three_times_and_never_blocks_clicks() {
        let mut app = App::new(Motion::default());
        let mut now = 0.0;
        for i in 1..=5 {
            app.tuck_in(now);
            let hint = matches!(app.presentation, Presentation::Alert(_));
            assert_eq!(hint, i <= 3, "kali ke-{i}");
            assert!(app.hit_shape(now + 0.01).sensor);
            now = settle(&mut app, now, 5.0);
            assert_eq!(app.presentation, Presentation::Tucked);
            app.untuck(now);
        }
        let mut next = App::new(Motion::default());
        next.restore(app.saved_state(now), 0.0, 0.0);
        next.tuck_in(1.0);
        assert_eq!(
            next.presentation,
            Presentation::Tucked,
            "diingat setelah island ditutup"
        );
        assert!(!App::new(Motion::default()).tucked(), "mulai lagi selalu tampil");
    }

    #[test]
    fn fullscreen_hides_even_the_line_without_flashing_the_pill() {
        let mut app = app(IslandStyle::Pill);
        app.tuck_in(0.0);
        let now = settle(&mut app, 0.0, 2.0);
        app.set_fullscreen(true, now);
        for i in 0..60 {
            let g = app.geometry(now + i as f64 * 0.01);
            assert!(g.hh * 2.0 < 4.0, "pil sempat terlihat: {g:?}");
        }
        app.peek(now + 0.5);
        assert_eq!(app.presentation, Presentation::Hidden);
        app.set_fullscreen(false, now + 1.0);
        assert_eq!(app.presentation, Presentation::Tucked);
    }

    #[test]
    fn hiding_stops_an_unused_qr() {
        let mut app = app(IslandStyle::Pill);
        app.add_files(
            vec![ShelfFile {
                path: "C:/a".into(),
                name: "a".into(),
                id: 1,
                icon: None,
            }],
            0.0,
        );
        app.share_shelf(1.0);
        assert!(!app.take_send_stop());
        app.tuck_in(2.0);
        assert!(app.take_send_stop());
        assert_eq!(app.presentation, Presentation::Tucked);
    }

    #[test]
    fn releasing_outside_the_pill_is_not_a_click() {
        let mut app = app(IslandStyle::Pill);
        app.on_media(Some(media(PlaybackStatus::Playing)), 0.0);
        let now = settle(&mut app, 0.0, 3.0);
        app.on_move(X, 40.0, now);
        app.on_down(Button::Left, X, 40.0, now);
        app.on_move(X, 120.0, now + 0.1);
        app.tick(now + 2.0); // tahan lama di luar pil: bukan "tahan"
        app.on_up(Button::Left, X, 120.0, now + 2.0, 0.0);
        assert_eq!(app.presentation, Presentation::Compact(ActivityKind::Media));
    }
}
