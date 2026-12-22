//! Kirim file shelf ke HP: kartu QR yang tetap terbuka sampai selesai, dan pil kemajuannya.
//! Server-nya sendiri ada di `island_share`; di sini hanya keadaan yang tampil.

use island_core::{SendNetwork, SendProblem, SendStage, SendView};
use island_share::{Event, Link, Network, Problem, Status};

use super::*;

/// "Terkirim" / "Gagal" tetap tampil selama ini, lebih lama bila kursor ada di atasnya.
const SENT_FOR: f64 = 7.0;
const FAILED_FOR: f64 = 12.0;
/// Unduhan yang selesai lebih cepat dari ini tidak sempat menampilkan cincin kemajuan.
const RING_AFTER: f64 = 0.35;
/// Cincin mengejar kabar kemajuan (±10×/dtk) dengan laju ini per detik agar geraknya halus.
const RING_SPEED: f64 = 9.0;
/// Piksel per modul QR; diperkecil halus oleh renderer ke ukuran di layar.
const QR_SCALE: usize = 10;

pub(super) struct Send {
    id: u64,
    paths: Vec<PathBuf>,
    name: String,
    size: String,
    network: SendNetwork,
    status: Status,
    problem: Option<SendProblem>,
    since: f64,
    /// Unduhan yang sedang berjalan mulai pada waktu ini.
    busy_since: Option<f64>,
    /// Kemajuan yang tampil dan waktu terakhir dihitung.
    shown: (f32, f64),
    /// Selesai atau gagal: aktivitas hilang pada waktu ini.
    leave_at: Option<f64>,
}

impl Send {
    fn target(&self) -> f32 {
        match self.status.sending {
            Some((_, 0)) | None => 0.0,
            Some((sent, total)) => (sent as f64 / total as f64) as f32,
        }
    }

    fn stage(&self, has_code: bool, now: f64) -> SendStage {
        if let Some(p) = self.problem {
            return SendStage::Failed(p);
        }
        if self.busy_since.is_some_and(|t| now - t >= RING_AFTER) {
            return SendStage::Sending(self.shown.0);
        }
        if self.status.complete() {
            SendStage::Sent
        } else if self.status.opened {
            SendStage::Opened
        } else if self.status.blocked {
            SendStage::Blocked
        } else if has_code {
            SendStage::Waiting(self.network.clone())
        } else {
            SendStage::Preparing
        }
    }
}

fn problem(p: Problem) -> SendProblem {
    match p {
        Problem::NoNetwork => SendProblem::NoNetwork,
        Problem::Unreadable => SendProblem::Unreadable,
        Problem::TooBig => SendProblem::TooBig,
        Problem::Other => SendProblem::Other,
    }
}

impl App {
    /// Tombol bagikan di shelf: siapkan QR untuk semua filenya. Pengiriman sebelumnya diganti.
    pub(super) fn start_send(&mut self, now: f64, effects: &mut Vec<Effect>) {
        if self.shelf.is_empty() {
            return;
        }
        self.send_id += 1;
        self.send_stop = false;
        let paths: Vec<PathBuf> = self.shelf.iter().map(|f| f.path.clone()).collect();
        self.send = Some(Send {
            id: self.send_id,
            name: match self.shelf.as_slice() {
                [one] => one.name.clone(),
                many => i18n::files(many.len()),
            },
            paths: paths.clone(),
            size: String::new(),
            network: SendNetwork::Wifi(String::new()),
            status: Status::default(),
            problem: None,
            since: now,
            busy_since: None,
            shown: (0.0, now),
            leave_at: None,
        });
        self.send_code = None;
        self.hidden.retain(|(k, _)| *k != ActivityKind::Send);
        self.expanded = Some(ActivityKind::Send);
        self.collapse_at = None;
        self.recompute(now);
        self.dirty = true;
        effects.push(Effect::Send {
            id: self.send_id,
            paths,
            hotspot: self.hotspot.is_some_and(|(clients, _)| clients > 0),
        });
    }

    /// Hentikan pengiriman dan server-nya.
    pub(super) fn stop_send(&mut self, now: f64) {
        if self.send.take().is_some() {
            self.send_stop = true;
            self.recompute(now);
            self.dirty = true;
        }
    }

    /// `true` sekali setelah pengguna menghentikan pengiriman (main menutup server-nya).
    pub fn take_send_stop(&mut self) -> bool {
        std::mem::take(&mut self.send_stop)
    }

    /// Kabar dari server pengiriman `id`. `wifi`: nama Wi-Fi laptop, bila diketahui.
    pub fn on_send(&mut self, id: u64, event: Event, wifi: String, now: f64) {
        let Some(send) = self.send.as_mut().filter(|s| s.id == id) else {
            return; // pengiriman lama yang sudah ditutup
        };
        match event {
            Event::Ready(link) => self.send_ready(link, wifi),
            Event::Status(status) => {
                send.busy_since = match (send.busy_since, status.sending) {
                    (old, Some(_)) => old.or(Some(now)),
                    (_, None) => None,
                };
                if send.busy_since == Some(now) {
                    send.shown = (0.0, now);
                }
                send.status = status;
                send.leave_at = status.complete().then_some(now + SENT_FOR);
            }
            Event::Failed(p) => {
                send.problem = Some(problem(p));
                send.busy_since = None;
                send.leave_at = Some(now + FAILED_FOR);
            }
            Event::Ended => {
                self.send = None;
                self.recompute(now);
            }
        }
        self.dirty = true;
    }

    fn send_ready(&mut self, link: Link, wifi: String) {
        let Some(send) = &mut self.send else { return };
        let lang = match i18n::lang() {
            i18n::Lang::Id => island_share::Lang::Id,
            i18n::Lang::En => island_share::Lang::En,
        };
        send.size = island_share::format_size(link.size, lang);
        send.network = match link.network {
            Network::Wifi => SendNetwork::Wifi(wifi),
            Network::Ethernet | Network::Loopback => SendNetwork::Cable,
            Network::Hotspot => SendNetwork::Hotspot,
        };
        let (size, pixels) = link.qr.to_bgra(QR_SCALE);
        self.send_code = Some(Artwork {
            // Tidak mungkin sama dengan id gambar lain, yang berasal dari hash 64 bit… kecuali sial.
            id: 0x5152_434f_4445_0000 | send.id,
            size,
            pixels: std::sync::Arc::new(pixels),
            dominant: [255; 3],
        });
    }

    /// Kartu QR tidak menutup sendiri saat kursor pergi: pemiliknya sedang memegang HP.
    pub(super) fn send_pinned(&self) -> bool {
        self.presentation == Presentation::Expanded(ActivityKind::Send)
            && self.send.as_ref().is_some_and(|s| s.leave_at.is_none())
    }

    /// Digeser ke samping: pengiriman yang sedang berjalan hanya disembunyikan, QR yang belum dipakai
    /// dihentikan supaya tidak ada server yang jalan tanpa terlihat. `true` = sudah dihentikan.
    pub(super) fn swipe_send(&mut self, now: f64) -> bool {
        let idle = self.send.as_ref().is_some_and(|s| s.busy_since.is_none());
        if idle {
            self.stop_send(now);
        }
        idle
    }

    pub(super) fn send_activity(&self) -> Option<ActivityEntry> {
        self.send.as_ref().map(|s| ActivityEntry {
            kind: ActivityKind::Send,
            priority: Priority::Normal,
            since: s.since,
        })
    }

    pub(super) fn tick_send(&mut self, now: f64) {
        let hovering = self.hovering;
        let Some(s) = &mut self.send else { return };
        // Kursor di atasnya → tetap tampil.
        if let Some(t) = &mut s.leave_at {
            if hovering {
                *t = t.max(now + BANNER_HOLD);
            }
            if now >= *t {
                // Server berhenti sendiri setelah jeda; browser HP masih boleh meminta ulang.
                self.send = None;
                self.dirty = true;
                return;
            }
        }
        if s.busy_since.is_some_and(|t| now - t >= RING_AFTER) {
            let dt = (now - s.shown.1).clamp(0.0, 1.0);
            let target = s.target();
            let step = 1.0 - (-dt * RING_SPEED).exp() as f32;
            let next = s.shown.0 + (target - s.shown.0) * step;
            // Tiba bila bedanya tidak terlihat lagi, supaya island bisa diam.
            s.shown.0 = if (target - next).abs() < 0.002 {
                target
            } else {
                next
            };
        }
        s.shown.1 = now;
    }

    pub(super) fn send_deadline(&self, now: f64) -> Option<f64> {
        let s = self.send.as_ref()?;
        let ring = s.busy_since.map(|t| t + RING_AFTER).filter(|t| *t > now);
        match (s.leave_at, ring) {
            (Some(a), Some(b)) => Some(a.min(b)),
            (a, b) => a.or(b),
        }
    }

    /// Cincin masih bergerak menuju kabar kemajuan terakhir.
    pub(super) fn send_live(&self) -> bool {
        self.send
            .as_ref()
            .is_some_and(|s| s.busy_since.is_some() && s.shown.0 != s.target())
    }

    pub(super) fn send_view(&self, now: f64) -> Option<SendView> {
        let s = self.send.as_ref()?;
        Some(SendView {
            name: s.name.clone(),
            size: s.size.clone(),
            qr: self.send_code.as_ref().map(|c| c.id),
            stage: s.stage(self.send_code.is_some(), now),
            delivered: (s.status.delivered, s.status.items),
        })
    }

    /// File yang sedang dibagikan, untuk panel Bagikan Windows.
    pub(super) fn send_paths(&self) -> Vec<PathBuf> {
        self.send.as_ref().map_or_else(Vec::new, |s| s.paths.clone())
    }
}

#[cfg(test)]
impl App {
    pub fn share_shelf(&mut self, now: f64) {
        self.start_send(now, &mut Vec::new());
    }

    pub fn last_send(&self) -> u64 {
        self.send_id
    }
}

#[cfg(test)]
pub fn test_link(url: &str) -> Link {
    Link {
        url: url.into(),
        qr: island_share::Qr::new(url).unwrap(),
        network: Network::Wifi,
        size: 2_400_000,
    }
}

#[cfg(test)]
mod tests {
    use super::super::{MENU_PAUSE, MENU_SEND_STOP, MENU_SHELF_CLEAR};
    use super::*;

    const URL: &str = "http://192.168.1.7:50123/AbCdEfGhIjKlMnOp";

    fn file(name: &str) -> ShelfFile {
        ShelfFile {
            path: format!("C:/{name}").into(),
            name: name.into(),
            id: name.len() as u64,
            icon: None,
        }
    }

    /// Klik titik tengah node dengan aksi `action`.
    fn click(app: &mut App, action: Action, now: f64) -> Vec<Effect> {
        app.update_scene(now, 0.0);
        let frame = app
            .placed(now)
            .iter()
            .find(|p| p.node.action == Some(action))
            .unwrap_or_else(|| panic!("{action:?} tidak tampil"))
            .frame;
        let (x, y) = (frame.center_x(), frame.center_y());
        app.on_move(x, y, now);
        app.on_down(Button::Left, x, y, now);
        app.on_up(Button::Left, x, y, now + 0.05, 0.0)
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

    /// Shelf berisi `names`, tombol bagikan diklik, kursor sudah pergi, QR siap.
    fn sharing(names: &[&str]) -> (App, f64) {
        let mut app = App::new(Motion::default());
        app.add_files(names.iter().map(|n| file(n)).collect(), 0.0);
        let now = settle(&mut app, 0.0, 1.0);
        let effects = click(&mut app, Action::ShelfShare, now);
        let paths: Vec<PathBuf> = names.iter().map(|n| format!("C:/{n}").into()).collect();
        assert!(
            effects.contains(&Effect::Send {
                id: 1,
                paths,
                hotspot: false
            }),
            "{effects:?}"
        );
        app.on_leave(now + 0.1);
        app.on_send(1, Event::Ready(test_link(URL)), "Rumah".into(), now + 0.1);
        let now = settle(&mut app, now + 0.1, 1.0);
        (app, now)
    }

    fn stage(app: &App, now: f64) -> Option<SendStage> {
        app.send_view(now).map(|v| v.stage)
    }

    fn status(app: &mut App, now: f64, sending: Option<(u64, u64)>, delivered: usize, items: usize) {
        let status = Status {
            opened: true,
            blocked: false,
            sending,
            delivered,
            items,
        };
        app.on_send(1, Event::Status(status), String::new(), now);
    }

    #[test]
    fn share_button_shows_a_code_that_stays_until_the_phone_is_done() {
        let (mut app, now) = sharing(&["laporan.pdf"]);
        assert_eq!(
            stage(&app, now),
            Some(SendStage::Waiting(SendNetwork::Wifi("Rumah".into())))
        );
        // Kursor sudah pergi; kartu tetap terbuka selama menunggu HP.
        let now = settle(&mut app, now, 60.0);
        assert_eq!(app.presentation(), Presentation::Expanded(ActivityKind::Send));

        status(&mut app, now, Some((0, 1000)), 0, 1);
        assert_eq!(stage(&app, now), Some(SendStage::Opened), "belum perlu cincin");
        let now = settle(&mut app, now, 0.5);
        status(&mut app, now, Some((500, 1000)), 0, 1);
        let now = settle(&mut app, now, 2.0);
        assert_eq!(stage(&app, now), Some(SendStage::Sending(0.5)));
        assert!(!app.live_frames(), "kemajuan berhenti → tidak menggambar terus");

        status(&mut app, now, None, 1, 1);
        assert_eq!(stage(&app, now), Some(SendStage::Sent));
        let now = settle(&mut app, now, SENT_FOR + 2.0);
        assert_eq!(app.presentation(), Presentation::Compact(ActivityKind::Shelf));
        assert!(!app.take_send_stop(), "server berhenti sendiri setelah jedanya");
        assert!(app.images().is_empty(), "gambar QR dibuang");
        assert!(stage(&app, now).is_none());
    }

    #[test]
    fn progress_moves_smoothly_between_reports() {
        let (mut app, now) = sharing(&["film.mp4"]);
        status(&mut app, now, Some((0, 100)), 0, 1);
        let mut now = settle(&mut app, now, 0.5);
        status(&mut app, now, Some((60, 100)), 0, 1);
        let mut last = 0.0;
        for _ in 0..90 {
            now = settle(&mut app, now, 0.001);
            let Some(SendStage::Sending(v)) = stage(&app, now) else {
                panic!("tidak mengirim")
            };
            assert!(v >= last && v - last < 0.1 && v <= 0.6, "{last} → {v}");
            last = v;
        }
        assert_eq!(last, 0.6);
    }

    #[test]
    fn closing_stops_the_server_and_old_news_is_ignored() {
        let (mut app, now) = sharing(&["a.txt", "b.txt"]);
        assert_eq!(app.send_view(now).unwrap().name, "2 file");
        click(&mut app, Action::SendClose, now);
        assert!(app.take_send_stop() && !app.take_send_stop());
        app.on_leave(now + 0.1);
        status(&mut app, now + 0.2, Some((1, 2)), 0, 2);
        let now = settle(&mut app, now + 0.2, 1.0);
        assert_eq!(app.presentation(), Presentation::Compact(ActivityKind::Shelf));

        // Dibagikan lagi: pengiriman baru dengan nomor baru.
        app.set_expanded(Some(ActivityKind::Shelf), now);
        let now = settle(&mut app, now, 1.0);
        let effects = click(&mut app, Action::ShelfShare, now);
        assert!(matches!(effects.as_slice(), [Effect::Send { id: 2, .. }]));
        app.on_send(1, Event::Failed(Problem::Other), String::new(), now);
        assert_eq!(stage(&app, now), Some(SendStage::Preparing));
    }

    #[test]
    fn a_click_on_the_card_shrinks_it_without_stopping() {
        let (mut app, now) = sharing(&["a.txt"]);
        app.set_expanded(None, now);
        let now = settle(&mut app, now, 1.0);
        // Shelf dan pengirimannya adalah hal yang sama: cukup satu pil.
        assert_eq!(app.presentation(), Presentation::Compact(ActivityKind::Send));
        assert!(!app.take_send_stop());
        // File lain diseret lewat di atasnya lalu batal: kembali ke QR, bukan ke shelf.
        app.set_drop_hover(true, now);
        assert_eq!(app.presentation(), Presentation::Expanded(ActivityKind::Shelf));
        app.set_drop_hover(false, now + 1.0);
        assert_eq!(app.presentation(), Presentation::Expanded(ActivityKind::Send));
        // File baru dilepas: shelf tampil sebentar, QR yang lama tetap jalan.
        app.add_files(vec![file("baru.txt")], now + 2.0);
        assert_eq!(app.presentation(), Presentation::Expanded(ActivityKind::Shelf));
        settle(&mut app, now + 2.0, SHELF_PEEK + 1.0);
        assert_eq!(app.presentation(), Presentation::Compact(ActivityKind::Send));
        assert!(!app.take_send_stop());
    }

    #[test]
    fn nothing_keeps_serving_out_of_sight() {
        let off: [fn(&mut App, f64); 4] = [
            |app, now| drop(app.on_menu(MENU_SHELF_CLEAR, now, 0.0)),
            |app, now| drop(app.on_menu(MENU_PAUSE, now, 0.0)),
            |app, now| drop(app.on_menu(MENU_SEND_STOP, now, 0.0)),
            |app, now| {
                let mut c = Config::default();
                c.shelf.enabled = false;
                app.apply_config(c, now);
            },
        ];
        for (i, stop) in off.into_iter().enumerate() {
            let (mut app, now) = sharing(&["a.txt"]);
            stop(&mut app, now);
            assert!(app.take_send_stop(), "cara {i}");
            assert!(stage(&app, now).is_none(), "cara {i}");
        }
        // Geser untuk menyembunyikan: QR berhenti, unduhan yang berjalan dibiarkan selesai.
        let (mut app, now) = sharing(&["a.txt"]);
        app.set_expanded(None, now);
        app.hide_primary(now);
        assert!(app.take_send_stop());
        let (mut app, now) = sharing(&["a.txt"]);
        status(&mut app, now, Some((1, 9)), 0, 1);
        app.set_expanded(None, now);
        app.hide_primary(now);
        assert!(!app.take_send_stop());
        assert_ne!(app.presentation(), Presentation::Compact(ActivityKind::Send));
    }

    #[test]
    fn other_ways_open_the_windows_share_panel() {
        let (mut app, now) = sharing(&["a.txt"]);
        let effects = click(&mut app, Action::SendOther, now);
        assert_eq!(effects, [Effect::Share(vec!["C:/a.txt".into()])]);
        assert!(app.take_send_stop());
    }

    #[test]
    fn firewall_and_failures_are_explained() {
        let (mut app, now) = sharing(&["a.txt"]);
        let mut s = Status {
            blocked: true,
            items: 1,
            ..Default::default()
        };
        app.on_send(1, Event::Status(s), String::new(), now);
        assert_eq!(stage(&app, now), Some(SendStage::Blocked));
        let now = settle(&mut app, now, 1.0);
        let effects = click(&mut app, Action::SendFirewall, now);
        assert!(matches!(effects.as_slice(), [Effect::OpenUri(u)] if u.starts_with("windowsdefender:")));
        s.blocked = false;
        app.on_send(1, Event::Status(s), String::new(), now + 2.0);
        assert!(matches!(stage(&app, now + 2.0), Some(SendStage::Waiting(_))));

        app.on_leave(now + 2.0);
        app.on_send(1, Event::Failed(Problem::NoNetwork), String::new(), now + 3.0);
        assert_eq!(
            stage(&app, now + 3.0),
            Some(SendStage::Failed(SendProblem::NoNetwork))
        );
        settle(&mut app, now + 3.0, FAILED_FOR + 0.2);
        assert_eq!(app.presentation(), Presentation::Compact(ActivityKind::Shelf));
    }
}
