//! In-client Radio and local system media. All platform calls, metadata work and image decoding
//! are confined to the worker. The render loop never waits for a media player.
use valkyria_ui::{
    details::Field as F,
    overlay_state::{ModId, OverlayRuntime},
    overlay_ui::media::{ART_KEY, Command, Track},
};
use std::{
    sync::{Arc, Mutex, mpsc},
    time::{Duration, Instant},
};

#[derive(Clone, Debug, Default)]
struct Snapshot {
    track: Option<Track>,
    sources: Vec<(String, String)>,
    art: Option<Arc<Vec<u8>>>,
    unavailable: bool,
    rate: f64,
    observed: Option<Instant>,
}
const RADIO_SESSION: u64 = u64::MAX;
const RADIO_ID: &str = "valkyria:radio";
fn client_session(id: &str) -> bool {
    let id = id.to_ascii_lowercase();
    id == RADIO_ID
        || id.contains("valkyria-muninn")
        || id.contains("valkyria_muninn")
        || id == "valkyria"
        || id.contains("valkyria.exe")
}

fn radio_track(rt: &OverlayRuntime, private: bool) -> Option<Track> {
    let station = rt.radio.playing.as_ref()?;
    let status = rt.radio.status.as_str();
    if !matches!(status, "Live" | "Paused" | "Connecting..." | "Buffering...") {
        return None;
    }
    Some(Track {
        title: if private {
            "Now Playing".into()
        } else {
            station.name.clone()
        },
        artist: if private {
            String::new()
        } else if station.country.is_empty() {
            format!("Radio · {status}")
        } else {
            format!("Radio · {} · {status}", station.country)
        },
        source: "Radio".into(),
        session: RADIO_SESSION,
        playing: status != "Paused",
        toggle: matches!(status, "Paused" | "Live"),
        ..Default::default()
    })
}

type Mail = Arc<Mutex<Option<Snapshot>>>;
type Request = (u64, Command);
#[derive(Default, Debug)]
pub(crate) struct Media {
    mailbox: Mail,
    tx: Option<mpsc::SyncSender<Request>>,
    choice: i16,
    pinned: String,
    private: bool,
    next: Option<Instant>,
    origin: Option<(Instant, f64, f64)>,
    last_art: Option<Arc<Vec<u8>>>,
    paused: Option<Instant>,
    system: Snapshot,
    radio_active: bool,
}
fn offer(mail: &Mail, s: Snapshot) {
    if let Ok(mut m) = mail.lock() {
        *m = Some(s)
    }
}
impl Media {
    pub fn invalidate_cover(&mut self) {
        self.last_art = None;
    }
    pub(crate) fn sync(
        &mut self,
        rt: &mut OverlayRuntime,
        enabled: bool,
        uploads: &mut Vec<(u64, u32, u32, Vec<u8>)>,
    ) {
        let active = enabled && rt.is_mod_active(ModId::NowPlaying, "");
        if !active {
            if self.tx.is_some()
                || rt.media.track.is_some()
                || rt.media.unavailable
                || rt.media.hidden
            {
                *self = Self::default();
                rt.media = Default::default();
                rt.invalidate();
            }
            rt.media.command = None;
            return;
        }
        let cfg = rt.store.profile().get(ModId::NowPlaying);
        let choice = cfg.val(F::MediaSource);
        let private = cfg.val(F::MediaPrivacy) != 0 || rt.media.hidden;
        let pinned = &cfg.media_pin;
        let radio_pin = client_session(pinned);
        let auto = pinned.is_empty();
        if self.tx.is_none()
            || self.choice != choice
            || self.pinned != *pinned
            || self.private != private
        {
            let (tx, rx) = mpsc::sync_channel(8);
            let mailbox = Mail::default();
            *self = Self {
                choice,
                pinned: pinned.clone(),
                private,
                tx: Some(tx),
                mailbox: mailbox.clone(),
                ..Self::default()
            };
            let pin = if radio_pin {
                String::new()
            } else {
                pinned.clone()
            };
            let hidden = rt.media.hidden;
            rt.media = Default::default();
            rt.media.hidden = hidden;
            rt.invalidate();
            if std::thread::Builder::new()
                .name("system-media".into())
                .spawn(move || {
                    if platform::watch(&mailbox, rx, choice, pin, private).is_err() {
                        offer(
                            &mailbox,
                            Snapshot {
                                unavailable: true,
                                ..Default::default()
                            },
                        )
                    }
                })
                .is_err()
            {
                rt.media.unavailable = true
            }
        }
        if let Some((id, cmd)) = rt.media.command.take() {
            if id == RADIO_SESSION {
                if cmd == Command::Toggle && rt.radio.playing.is_some() {
                    rt.radio
                        .queue
                        .push(valkyria_ui::overlay_ui::radio::Request::Toggle);
                }
            } else if let Some(tx) = &self.tx {
                let _ = tx.try_send((id, cmd));
            }
        }
        let now = Instant::now();
        let radio_present = rt.radio.playing.is_some()
            && matches!(
                rt.radio.status.as_str(),
                "Live" | "Paused" | "Connecting..." | "Buffering..."
            );
        let use_radio = radio_present && (auto || radio_pin);
        let changed = use_radio != self.radio_active;
        if !changed && self.next.is_some_and(|next| now < next) {
            return;
        }
        self.next = Some(now + Duration::from_millis(50));
        let msg = self
            .mailbox
            .try_lock()
            .ok()
            .and_then(|mut slot| slot.take());
        let refresh = msg.is_some()
            || changed
            || radio_present
            || rt.media.sources.iter().any(|(id, _)| id == RADIO_ID);
        if let Some(snapshot) = msg {
            self.system = snapshot;
        }
        self.radio_active = use_radio;
        if refresh {
            let mut updated = self.system.clone();
            if radio_present {
                updated.sources.insert(0, (RADIO_ID.into(), "Radio".into()));
            }
            if use_radio {
                updated.track = radio_track(rt, private);
                updated.unavailable = false;
                updated.art = None;
                updated.rate = 0.;
                updated.observed = None;
            }
            if updated.track.as_ref().is_some_and(|t| !t.playing) {
                if rt.media.track.as_ref().map(|t| t.session)
                    != updated.track.as_ref().map(|t| t.session)
                {
                    self.paused = None
                }
                self.paused.get_or_insert(now);
            } else {
                self.paused = None;
            }
            self.origin = updated
                .track
                .as_ref()
                .map(|t| (updated.observed.unwrap_or(now), t.position, updated.rate));
            if let Some(ref art) = updated.art
                && self
                    .last_art
                    .as_ref()
                    .is_none_or(|last| !Arc::ptr_eq(last, art))
            {
                uploads.push((ART_KEY, 128, 128, (**art).clone()));
            }
            self.last_art = updated.art.take();
            if updated.track != rt.media.track
                || updated.sources != rt.media.sources
                || updated.unavailable != rt.media.unavailable
            {
                rt.media.revision = rt.media.revision.wrapping_add(1);
                rt.media.track = updated.track;
                rt.media.sources = updated.sources;
                rt.media.unavailable = updated.unavailable;
                if rt.is_open() {
                    rt.invalidate();
                }
            }
        }
        let old = rt.media.paused_age;
        rt.media.paused_age = self.paused.map_or(0., |s| s.elapsed().as_secs_f64());
        if old < 5. && rt.media.paused_age >= 5. {
            rt.media.revision = rt.media.revision.wrapping_add(1)
        }
        if let (Some((origin, at, rate)), Some(track)) = (self.origin, rt.media.track.as_mut())
            && track.playing
            && track.duration > 0.
        {
            track.position = (at + origin.elapsed().as_secs_f64() * rate).clamp(0., track.duration);
        }
    }
}

fn browser(name: &str) -> bool {
    [
        "chrome", "firefox", "msedge", "brave", "opera", "vivaldi", "browser", "edge.exe",
    ]
    .iter()
    .any(|key| name.contains(key))
}
fn rank(
    app: &str,
    playing: bool,
    system: bool,
    prior: bool,
    choice: i16,
) -> (bool, bool, bool, bool) {
    let web = browser(&app.to_ascii_lowercase());
    if choice == 1 {
        (system, playing, prior, false)
    } else {
        (playing, if choice == 0 { !web } else { web }, prior, system)
    }
}
fn display_name(id: &str) -> String {
    let lower = id.to_ascii_lowercase();
    for (token, label) in [
        ("spotify", "Spotify"),
        ("chrome", "Chrome"),
        ("firefox", "Firefox"),
        ("msedge", "Edge"),
        ("applemusic", "Apple Music"),
        ("tidal", "TIDAL"),
        ("vlc", "VLC"),
        ("brave", "Brave"),
        ("musicbee", "MusicBee"),
    ] {
        if lower.contains(token) {
            return label.into();
        }
    }
    let name = id
        .split(['!', '_'])
        .next()
        .unwrap_or(id)
        .trim_end_matches(".exe");
    name.rsplit(['.', '\\', '/'])
        .next()
        .unwrap_or(name)
        .chars()
        .filter(|ch| !ch.is_control())
        .take(26)
        .collect()
}
fn decode_cover(bytes: &[u8]) -> Option<(Vec<u8>, [u8; 3])> {
    if bytes.len() > 4 * 1024 * 1024 {
        return None;
    }
    let mut reader = image::ImageReader::new(std::io::Cursor::new(bytes))
        .with_guessed_format()
        .ok()?;
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(4096);
    limits.max_image_height = Some(4096);
    limits.max_alloc = Some(64 * 1024 * 1024);
    reader.limits(limits);
    let mut rgba = reader
        .decode()
        .ok()?
        .resize_to_fill(128, 128, image::imageops::FilterType::Triangle)
        .into_rgba8();
    let mut color = [0u64; 3];
    let mut sum = 0;
    for (x, y, p) in rgba.enumerate_pixels_mut() {
        let dx = (x as f32 - 63.5).abs() - 43.5;
        let dy = (y as f32 - 63.5).abs() - 43.5;
        let coverage = (20.5 - dx.max(0.).hypot(dy.max(0.))).clamp(0., 1.);
        p[3] = (p[3] as f32 * coverage) as u8;
        let [r, g, b, a] = p.0;
        let w = (1 + (r.max(g).max(b) - r.min(g).min(b)) as u64).pow(2) * a as u64;
        sum += w;
        for i in 0..3 {
            color[i] += u64::from(p[i]) * w
        }
    }
    let rgb = color.map(|v| ((v / sum.max(1)) as f32 * 0.79 + 49.) as u8);
    Some((rgba.into_raw(), rgb))
}

#[cfg(not(windows))]
mod platform {
    use super::*;
    pub fn watch(
        _: &Mail,
        _: mpsc::Receiver<Request>,
        _: i16,
        _: String,
        _: bool,
    ) -> Result<(), ()> {
        Err(())
    }
}

#[cfg(windows)]
mod platform {
    use super::*;
    use windows::{
        Media::Control::{
            GlobalSystemMediaTransportControlsSession as Session,
            GlobalSystemMediaTransportControlsSessionManager as Manager,
            GlobalSystemMediaTransportControlsSessionMediaProperties as Metadata,
            GlobalSystemMediaTransportControlsSessionPlaybackStatus as Status,
        },
        Storage::Streams::DataReader,
        Win32::System::WinRT::{RO_INIT_MULTITHREADED, RoInitialize, RoUninitialize},
        core::Result,
    };

    pub fn watch(
        mail: &Mail,
        rx: mpsc::Receiver<Request>,
        choice: i16,
        pin: String,
        private: bool,
    ) -> Result<()> {
        unsafe { RoInitialize(RO_INIT_MULTITHREADED)? };
        let result = run(mail, rx, choice, &pin, private);
        unsafe { RoUninitialize() };
        result
    }
    fn artwork(meta: &Metadata) -> Option<(Vec<u8>, [u8; 3])> {
        let stream = meta.Thumbnail().ok()?.OpenReadAsync().ok()?.get().ok()?;
        let size = stream.Size().ok()?;
        if !(1..=4 * 1024 * 1024).contains(&size) {
            return None;
        }
        let reader = DataReader::CreateDataReader(&stream.GetInputStreamAt(0).ok()?).ok()?;
        if reader.LoadAsync(size as u32).ok()?.get().ok()? != size as u32 {
            return None;
        }
        let mut bytes = vec![0u8; size as usize];
        reader.ReadBytes(&mut bytes).ok()?;
        decode_cover(&bytes)
    }
    fn request(s: &Session, t: &Track, cmd: Command) -> Result<bool> {
        match cmd {
            Command::Toggle if t.toggle => {
                let p = s.GetPlaybackInfo()?;
                let c = p.Controls()?;
                if c.IsPlayPauseToggleEnabled()? {
                    s.TryTogglePlayPauseAsync()?.get()
                } else if p.PlaybackStatus()? == Status::Playing {
                    s.TryPauseAsync()?.get()
                } else {
                    s.TryPlayAsync()?.get()
                }
            }
            Command::Previous if t.previous => s.TrySkipPreviousAsync()?.get(),
            Command::Next if t.next => s.TrySkipNextAsync()?.get(),
            Command::Seek(v) if t.seek => {
                let tl = s.GetTimelineProperties()?;
                let start = tl.StartTime()?.Duration;
                let delta = tl.EndTime()?.Duration.saturating_sub(start);
                s.TryChangePlaybackPositionAsync(
                    start.saturating_add((delta as f64 * (v.min(1000) as f64 / 1000.)) as i64),
                )?
                .get()
            }
            _ => Ok(false),
        }
    }
    fn text(s: windows::core::HSTRING) -> String {
        s.to_string_lossy()
            .trim()
            .chars()
            .filter(|c| !c.is_control())
            .take(160)
            .collect()
    }
    fn read(s: &Session, app: &str, cache: &mut ArtCache, private: bool) -> Result<(Track, f64)> {
        let p = s.GetPlaybackInfo()?;
        let playing = p.PlaybackStatus()? == Status::Playing;
        let rate = p
            .PlaybackRate()
            .and_then(|x| x.Value())
            .unwrap_or(1.)
            .clamp(0., 8.);
        let controls = p.Controls()?;
        let source = display_name(app);
        let mut track = Track {
            source: source.clone(),
            playing,
            previous: controls.IsPreviousEnabled().unwrap_or(false),
            next: controls.IsNextEnabled().unwrap_or(false),
            toggle: controls.IsPlayPauseToggleEnabled().unwrap_or(false)
                || if playing {
                    controls.IsPauseEnabled().unwrap_or(false)
                } else {
                    controls.IsPlayEnabled().unwrap_or(false)
                },
            ..Default::default()
        };
        if let Ok(tl) = s.GetTimelineProperties() {
            let start = tl.StartTime()?.Duration;
            let duration = tl.EndTime()?.Duration.saturating_sub(start) as f64 / 1e7;
            if duration > 0. && duration < 86400. * 14. {
                let mut position = tl.Position()?.Duration.saturating_sub(start) as f64 / 1e7;
                if playing && let Ok(stamp) = tl.LastUpdatedTime() {
                    let now = std::time::SystemTime::now()
                        .duration_since(std::time::UNIX_EPOCH)
                        .unwrap_or_default()
                        .as_secs_f64();
                    let age = now - (stamp.UniversalTime as f64 / 1e7 - 11644473600.);
                    if (0. ..86400.).contains(&age) {
                        position += age * rate;
                    }
                }
                track.duration = duration;
                track.position = position.clamp(0., duration);
                track.seek = controls.IsPlaybackPositionEnabled().unwrap_or(false);
            }
        }
        let meta = if private {
            None
        } else {
            s.TryGetMediaPropertiesAsync().and_then(|op| op.get()).ok()
        };
        if let Some(m) = meta.as_ref() {
            track.title = m.Title().map(text).unwrap_or_default();
            track.artist = m.Artist().map(text).unwrap_or_default();
        }
        if track.title.is_empty() {
            track.title = if private {
                "Now Playing".into()
            } else {
                source
            };
        }
        let key = (
            app.to_owned(),
            track.title.clone(),
            track.artist.clone(),
            track.duration as u64,
        );
        if cache.key != key {
            cache.key = key;
            cache.id = cache.id.wrapping_add(1);
            cache.cover = None;
            cache.attempts = 0;
        }
        if cache.cover.is_none()
            && cache.attempts < 3
            && let Some(m) = meta.as_ref()
        {
            cache.attempts += 1;
            cache.cover = artwork(m).map(|(rgba, col)| (Arc::new(rgba), col));
        }
        if let Some((_, col)) = cache.cover.as_ref() {
            track.art = true;
            track.accent = *col
        }
        track.session = cache.id;
        Ok((track, rate))
    }
    #[derive(Default)]
    struct ArtCache {
        key: (String, String, String, u64),
        id: u64,
        attempts: u8,
        cover: Option<(Arc<Vec<u8>>, [u8; 3])>,
    }
    fn run(
        mail: &Mail,
        rx: mpsc::Receiver<Request>,
        choice: i16,
        pin: &str,
        private: bool,
    ) -> Result<()> {
        let manager = Manager::RequestAsync()?.get()?;
        let mut previous = String::new();
        let mut cache = ArtCache::default();
        loop {
            let current = manager.GetCurrentSession().ok();
            let mut answer = Snapshot::default();
            let mut selected = None;
            if let Ok(list) = manager.GetSessions() {
                for i in 0..list.Size().unwrap_or(0).min(64) {
                    let Ok(s) = list.GetAt(i) else { continue };
                    let Ok(app) = s.SourceAppUserModelId().map(text) else {
                        continue;
                    };
                    if app.is_empty() || client_session(&app) {
                        continue;
                    }
                    let Ok(status) = s.GetPlaybackInfo().and_then(|p| p.PlaybackStatus()) else {
                        continue;
                    };
                    if !answer.sources.iter().any(|(k, _)| k == &app) {
                        answer.sources.push((app.clone(), display_name(&app)))
                    }
                    if !pin.is_empty() && app != pin {
                        continue;
                    }
                    let score = rank(
                        &app,
                        status == Status::Playing,
                        current.as_ref() == Some(&s),
                        previous == app,
                        choice,
                    );
                    if selected.as_ref().is_none_or(|(best, _, _)| score > *best) {
                        selected = Some((score, app, s))
                    }
                }
            }
            let mut control = None;
            if let Some((_, app, s)) = selected
                && let Ok((t, rate)) = read(&s, &app, &mut cache, private)
            {
                previous = app;
                answer.art = cache.cover.as_ref().map(|a| a.0.clone());
                answer.track = Some(t.clone());
                answer.observed = Some(Instant::now());
                answer.rate = rate;
                control = Some((s, t));
            } else {
                cache.key = Default::default();
                cache.cover = None;
            }
            offer(mail, answer);
            match rx.recv_timeout(Duration::from_millis(650)) {
                Err(mpsc::RecvTimeoutError::Disconnected) => break,
                Ok((id, cmd)) => {
                    if let Some((s, t)) = control
                        && id == t.session
                    {
                        let _ = request(&s, &t, cmd);
                    }
                }
                _ => {}
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn radio_is_a_source_and_releases_the_system_player() {
        let mut rt = OverlayRuntime::default();
        rt.store.profile_mut().get_mut(ModId::NowPlaying).enabled = true;
        let (tx, rx) = mpsc::sync_channel(2);
        let mut backend = Media {
            tx: Some(tx),
            ..Default::default()
        };
        let mut uploads = Vec::new();
        let system = Track {
            title: "Other app".into(),
            session: 7,
            playing: true,
            ..Default::default()
        };
        offer(
            &backend.mailbox,
            Snapshot {
                track: Some(system.clone()),
                ..Default::default()
            },
        );
        rt.radio.playing = Some(valkyria_ui::overlay_ui::radio::Station {
            name: "Radio Frajer".into(),
            country: "Slovenia".into(),
            coord: None,
            stream: String::new(),
            detail: String::new(),
        });
        rt.radio.status = "Live".into();
        backend.sync(&mut rt, true, &mut uploads);
        let t = rt.media.track.as_ref().unwrap();
        assert_eq!((&*t.title, &*t.source), ("Radio Frajer", "Radio"));
        assert!(t.artist.contains("Slovenia") && t.artist.contains("Live") && !t.seek);
        assert_eq!(rt.media.sources[0].0, RADIO_ID);
        assert_eq!(radio_track(&rt, true).unwrap().title, "Now Playing");
        rt.media.queue(Command::Toggle);
        backend.sync(&mut rt, true, &mut uploads);
        assert!(rx.try_recv().is_err());
        assert!(matches!(
            rt.radio.queue.pop(),
            Some(valkyria_ui::overlay_ui::radio::Request::Toggle)
        ));
        rt.radio.playing = None;
        backend.sync(&mut rt, true, &mut uploads);
        assert_eq!(rt.media.track, Some(system));
        assert!(rt.media.sources.is_empty());
    }
    #[test]
    fn choose_playing_music_or_system_session() {
        assert!(rank("Spotify", true, false, false, 0) > rank("Chrome", true, true, true, 0));
        assert!(rank("Spotify", true, false, false, 1) < rank("Chrome", true, true, true, 1));
        assert!(rank("Chrome", true, false, false, 2) > rank("Spotify", true, true, true, 2));
        assert!(rank("Chrome", true, false, false, 0) > rank("Spotify", false, true, true, 0));
    }
    #[test]
    fn playback_delivery_reuses_cover_and_resets_on_disable() {
        let (tx, rx) = mpsc::sync_channel(2);
        let mut backend = Media {
            tx: Some(tx),
            ..Default::default()
        };
        let mut rt = OverlayRuntime::default();
        rt.store.profile_mut().get_mut(ModId::NowPlaying).enabled = true;
        let art = Arc::new(vec![128u8; 128 * 128 * 4]);
        let mut uploads = Vec::new();
        for _ in 0..2 {
            offer(
                &backend.mailbox,
                Snapshot {
                    track: Some(Track {
                        session: 11,
                        next: true,
                        playing: true,
                        duration: 50.,
                        position: 10.,
                        ..Default::default()
                    }),
                    art: Some(art.clone()),
                    ..Default::default()
                },
            );
            backend.next = None;
            backend.sync(&mut rt, true, &mut uploads);
            assert_eq!(uploads.len(), 1);
            assert_eq!(rt.media.track.as_ref().unwrap().session, 11);
        }
        rt.media.queue(Command::Next);
        backend.sync(&mut rt, true, &mut uploads);
        assert_eq!(rx.try_recv().unwrap(), (11, Command::Next));
        backend.sync(&mut rt, false, &mut uploads);
        assert!(rt.media.track.is_none() && backend.tx.is_none());
    }
}
