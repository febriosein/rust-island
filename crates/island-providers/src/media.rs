//! Provider "Now Playing" lewat GSMTC (Global System Media Transport Controls).
//!
//! - Event-driven: berlangganan event manager & tiap sesi; event yang datang beruntun
//!   digabung (30 ms) lalu snapshot dibangun ulang.
//! - Dedupe: GSMTC sering mengirim event ganda; snapshot hanya dikirim jika berubah.
//! - Pemilihan sesi: sesi yang paling baru mulai diputar menang; jika tidak ada yang diputar,
//!   pakai pilihan Windows, lalu yang terakhir aktif.

use std::collections::HashMap;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::time::{Duration, Instant};

use anyhow::{Context, Result};
use island_core::{Artwork, MediaSnapshot, PlaybackStatus};
use windows::Foundation::TypedEventHandler;
use windows::Media::Control::{
    GlobalSystemMediaTransportControlsSession as Session,
    GlobalSystemMediaTransportControlsSessionManager as Manager,
    GlobalSystemMediaTransportControlsSessionPlaybackStatus as GsmtcStatus,
};
use windows::Storage::Streams::DataReader;
use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx};
use windows::core::RuntimeType;

use crate::{apps, artwork, unix_now};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum MediaCommand {
    TogglePlayPause,
    Next,
    Previous,
    /// Lompat ke posisi (detik dari awal).
    Seek(f64),
}

enum Msg {
    Refresh,
    Resubscribe,
    Command(MediaCommand),
}

pub struct MediaProvider {
    tx: Sender<Msg>,
}

impl MediaProvider {
    /// Jalankan provider di thread sendiri. `notify` dipanggil dari thread provider setiap kali
    /// snapshot berubah (`None` = tidak ada media).
    pub fn spawn(notify: impl Fn(Option<MediaSnapshot>) + Send + 'static) -> Self {
        let (tx, rx) = channel();
        let tx_events = tx.clone();
        std::thread::Builder::new()
            .name("island-media".into())
            .spawn(move || {
                if let Err(e) = run(rx, tx_events, &notify) {
                    eprintln!("[media] provider berhenti: {e:#}");
                }
            })
            .expect("thread media");
        Self { tx }
    }

    pub fn send(&self, cmd: MediaCommand) {
        let _ = self.tx.send(Msg::Command(cmd));
    }
}

struct Sub {
    session: Session,
    app_id: String,
    tokens: [i64; 3],
}

#[derive(Default)]
struct State {
    subs: Vec<Sub>,
    status: HashMap<String, PlaybackStatus>,
    playing_since: HashMap<String, f64>,
    last_active: HashMap<String, f64>,
    current: Option<Session>,
    last: Option<MediaSnapshot>,
    artwork: Option<Artwork>,
}

fn run(rx: Receiver<Msg>, tx: Sender<Msg>, notify: &dyn Fn(Option<MediaSnapshot>)) -> Result<()> {
    unsafe { CoInitializeEx(None, COINIT_MULTITHREADED).ok()? };
    let manager = Manager::RequestAsync()?.join().context("GSMTC RequestAsync")?;
    {
        let t = tx.clone();
        manager.SessionsChanged(&TypedEventHandler::new(move |_, _| {
            let _ = t.send(Msg::Resubscribe);
            Ok(())
        }))?;
        let t = tx.clone();
        manager.CurrentSessionChanged(&TypedEventHandler::new(move |_, _| {
            let _ = t.send(Msg::Refresh);
            Ok(())
        }))?;
    }

    let mut st = State::default();
    st.resubscribe(&manager, &tx);
    st.refresh(&manager, notify);

    loop {
        let first = rx.recv()?;
        let (mut refresh, mut resub) = (false, false);
        let mut handle = |m: Msg, st: &mut State| match m {
            Msg::Refresh => refresh = true,
            Msg::Resubscribe => resub = true,
            Msg::Command(c) => st.execute(c),
        };
        handle(first, &mut st);
        // Gabungkan event yang datang beruntun.
        let deadline = Instant::now() + Duration::from_millis(30);
        loop {
            match rx.recv_timeout(deadline.saturating_duration_since(Instant::now())) {
                Ok(m) => handle(m, &mut st),
                Err(RecvTimeoutError::Timeout) => break,
                Err(RecvTimeoutError::Disconnected) => return Ok(()),
            }
        }
        if resub {
            st.resubscribe(&manager, &tx);
        }
        if refresh || resub {
            st.refresh(&manager, notify);
        }
    }
}

fn convert(status: GsmtcStatus) -> PlaybackStatus {
    match status {
        GsmtcStatus::Playing => PlaybackStatus::Playing,
        GsmtcStatus::Paused => PlaybackStatus::Paused,
        GsmtcStatus::Stopped | GsmtcStatus::Closed => PlaybackStatus::Stopped,
        _ => PlaybackStatus::Other,
    }
}

fn secs(ticks_100ns: i64) -> f64 {
    ticks_100ns as f64 / 10_000_000.0
}

fn filetime_to_unix(ft: i64) -> f64 {
    const UNIX_TO_1601: i64 = 116_444_736_000_000_000;
    secs(ft - UNIX_TO_1601)
}

fn refresh_handler<S: RuntimeType + 'static, A: RuntimeType + 'static>(
    tx: &Sender<Msg>,
) -> TypedEventHandler<S, A> {
    let t = tx.clone();
    TypedEventHandler::new(move |_, _| {
        let _ = t.send(Msg::Refresh);
        Ok(())
    })
}

fn session_status(s: &Session) -> PlaybackStatus {
    s.GetPlaybackInfo()
        .and_then(|p| p.PlaybackStatus())
        .map_or(PlaybackStatus::Other, convert)
}

fn read_thumbnail(
    props: &windows::Media::Control::GlobalSystemMediaTransportControlsSessionMediaProperties,
) -> Result<Vec<u8>> {
    let stream = props.Thumbnail()?.OpenReadAsync()?.join()?;
    let size = stream.Size()? as u32;
    anyhow::ensure!(
        size > 0 && size < 16 * 1024 * 1024,
        "ukuran thumbnail tidak wajar: {size}"
    );
    let reader = DataReader::CreateDataReader(&stream)?;
    reader.LoadAsync(size)?.join()?;
    let mut bytes = vec![0u8; size as usize];
    reader.ReadBytes(&mut bytes)?;
    Ok(bytes)
}

impl State {
    fn resubscribe(&mut self, manager: &Manager, tx: &Sender<Msg>) {
        for s in self.subs.drain(..) {
            let _ = s.session.RemoveMediaPropertiesChanged(s.tokens[0]);
            let _ = s.session.RemovePlaybackInfoChanged(s.tokens[1]);
            let _ = s.session.RemoveTimelinePropertiesChanged(s.tokens[2]);
        }
        let Ok(sessions) = manager.GetSessions() else {
            return;
        };
        for session in sessions {
            let app_id = session
                .SourceAppUserModelId()
                .map(|h| h.to_string_lossy())
                .unwrap_or_default();
            let tokens = [
                session
                    .MediaPropertiesChanged(&refresh_handler(tx))
                    .unwrap_or_default(),
                session
                    .PlaybackInfoChanged(&refresh_handler(tx))
                    .unwrap_or_default(),
                session
                    .TimelinePropertiesChanged(&refresh_handler(tx))
                    .unwrap_or_default(),
            ];
            self.subs.push(Sub {
                session,
                app_id,
                tokens,
            });
        }
    }

    fn choose(&mut self, manager: &Manager) -> Option<(Session, String)> {
        let now = unix_now();
        for s in &self.subs {
            let status = session_status(&s.session);
            let prev = self.status.insert(s.app_id.clone(), status);
            if status == PlaybackStatus::Playing {
                if prev != Some(PlaybackStatus::Playing) {
                    self.playing_since.insert(s.app_id.clone(), now);
                }
                self.last_active.insert(s.app_id.clone(), now);
            }
        }
        let playing = self
            .subs
            .iter()
            .filter(|s| self.status.get(&s.app_id) == Some(&PlaybackStatus::Playing))
            .max_by(|a, b| {
                let ta = self.playing_since.get(&a.app_id).unwrap_or(&0.0);
                let tb = self.playing_since.get(&b.app_id).unwrap_or(&0.0);
                ta.total_cmp(tb)
            });
        if let Some(s) = playing {
            return Some((s.session.clone(), s.app_id.clone()));
        }
        if let Ok(current) = manager.GetCurrentSession() {
            let id = current
                .SourceAppUserModelId()
                .map(|h| h.to_string_lossy())
                .unwrap_or_default();
            return Some((current, id));
        }
        self.subs
            .iter()
            .max_by(|a, b| {
                let ta = self.last_active.get(&a.app_id).unwrap_or(&0.0);
                let tb = self.last_active.get(&b.app_id).unwrap_or(&0.0);
                ta.total_cmp(tb)
            })
            .map(|s| (s.session.clone(), s.app_id.clone()))
    }

    fn refresh(&mut self, manager: &Manager, notify: &dyn Fn(Option<MediaSnapshot>)) {
        let chosen = self.choose(manager);
        let snapshot = chosen
            .as_ref()
            .and_then(|(session, app_id)| match self.snapshot(session, app_id) {
                Ok(s) => Some(s),
                Err(e) => {
                    eprintln!("[media] gagal membaca sesi {app_id}: {e:#}");
                    None
                }
            });
        self.current = chosen.map(|(s, _)| s);

        let changed = match (&self.last, &snapshot) {
            (None, None) => false,
            (Some(a), Some(b)) => !a.same_as(b),
            _ => true,
        };
        if changed {
            notify(snapshot.clone());
        }
        self.last = snapshot;
    }

    fn snapshot(&mut self, session: &Session, app_id: &str) -> Result<MediaSnapshot> {
        let props = session.TryGetMediaPropertiesAsync()?.join()?;
        let info = session.GetPlaybackInfo()?;
        let controls = info.Controls()?;
        let timeline = session.GetTimelineProperties()?;

        let title = props.Title()?.to_string_lossy();
        let artist = props.Artist()?.to_string_lossy();
        let album = props.AlbumTitle()?.to_string_lossy();

        let start = secs(timeline.StartTime()?.duration);
        let end = secs(timeline.EndTime()?.duration);
        let position = (secs(timeline.Position()?.duration) - start).max(0.0);
        let now = unix_now();
        let mut position_unix = filetime_to_unix(timeline.LastUpdatedTime()?.universal_time);
        if !(position_unix > 0.0 && position_unix <= now + 5.0) {
            position_unix = now;
        }

        // Album art: cache per lagu; dicoba lagi selama belum berhasil.
        let mut h = DefaultHasher::new();
        (app_id, &title, &artist, &album).hash(&mut h);
        let art_id = h.finish();
        if self.artwork.as_ref().map(|a| a.id) != Some(art_id) {
            self.artwork = read_thumbnail(&props)
                .and_then(|b| artwork::decode(&b, art_id))
                .ok();
        }

        Ok(MediaSnapshot {
            app_id: app_id.to_string(),
            app_name: apps::display_name(app_id),
            title,
            artist,
            album,
            status: convert(info.PlaybackStatus()?),
            can_toggle: controls.IsPlayPauseToggleEnabled()?,
            can_next: controls.IsNextEnabled()?,
            can_previous: controls.IsPreviousEnabled()?,
            can_seek: controls.IsPlaybackPositionEnabled()?,
            position,
            duration: (end - start).max(0.0),
            position_unix,
            rate: info.PlaybackRate().and_then(|r| r.Value()).unwrap_or(1.0),
            artwork: self.artwork.clone().filter(|a| a.id == art_id),
        })
    }

    fn execute(&self, cmd: MediaCommand) {
        let Some(s) = &self.current else { return };
        let result = match cmd {
            MediaCommand::TogglePlayPause => s.TryTogglePlayPauseAsync().map(drop),
            MediaCommand::Next => s.TrySkipNextAsync().map(drop),
            MediaCommand::Previous => s.TrySkipPreviousAsync().map(drop),
            MediaCommand::Seek(target) => s.GetTimelineProperties().and_then(|t| {
                let start = t.StartTime()?.duration;
                s.TryChangePlaybackPositionAsync(start + (target.max(0.0) * 10_000_000.0) as i64)
                    .map(drop)
            }),
        };
        if let Err(e) = result {
            eprintln!("[media] perintah {cmd:?} gagal: {e}");
        }
    }
}
