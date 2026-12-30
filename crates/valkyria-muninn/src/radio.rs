//! Station directory I/O and playback stay off the frame thread.
use valkyria_ui::{
    overlay_state::{OverlayMode, OverlayPage, OverlayRuntime},
    overlay_ui::radio::{Request, Station},
};
use std::{
    cell::RefCell,
    sync::mpsc::{self, Receiver, Sender},
    time::Duration,
};
enum Update {
    Countries(Vec<(String, String)>),
    List(u64, Vec<Station>, String),
    Status(String, String),
    Points(Vec<valkyria_ui::overlay_ui::radio::Point>),
}
struct Service {
    directory: Sender<(u64, Request)>,
    audio: Sender<Request>,
    events: Receiver<Update>,
    generation: u64,
}
thread_local! {static SERVICE:RefCell<Option<Service>>=const{RefCell::new(None)};}
fn directory(path: &str) -> Option<Vec<serde_json::Value>> {
    for host in ["de1", "at1", "nl1"] {
        let mut cmd = std::process::Command::new("curl.exe");
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            cmd.creation_flags(0x08000000);
        }
        let Ok(out) = cmd
            .args([
                "-q",
                "-fsS",
                "--max-time",
                "8",
                "--max-filesize",
                "2097152",
                "-A",
                "VALKYRIA/1.0",
                &format!("https://{host}.api.radio-browser.info/json/{path}"),
            ])
            .output()
        else {
            continue;
        };
        if out.status.success()
            && let Ok(data) = serde_json::from_slice(&out.stdout)
        {
            return Some(data);
        }
    }
    None
}
fn clean(v: &serde_json::Value, key: &str) -> String {
    v[key]
        .as_str()
        .unwrap_or("")
        .trim()
        .chars()
        .filter(|ch| !ch.is_control() && *ch != '§')
        .take(100)
        .collect()
}
fn station(v: &serde_json::Value) -> Option<Station> {
    let stream = v["url_resolved"].as_str()?.to_owned();
    let host = stream
        .strip_prefix("https://")?
        .split('/')
        .next()?
        .split(':')
        .next()?;
    if !host.contains('.')
        || !host
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-'))
        || host.ends_with(".local")
        || host.parse::<std::net::IpAddr>().is_ok()
        || stream.contains('@')
        || stream.contains('\\')
    {
        return None;
    }
    let name = clean(v, "name");
    let codec = clean(v, "codec");
    if name.is_empty() || !matches!(codec.as_str(), "MP3" | "AAC" | "AAC+") {
        return None;
    }
    let rate = v["bitrate"].as_u64().unwrap_or(0);
    let coord = v["geo_long"]
        .as_f64()
        .zip(v["geo_lat"].as_f64())
        .filter(|&(lon, lat)| lon.abs() <= 180. && lat.abs() <= 90. && (lon != 0. || lat != 0.))
        .map(|(lon, lat)| [lon as f32, lat as f32]);
    Some(Station {
        coord,
        name,
        country: clean(v, "country"),
        stream,
        detail: if rate > 0 {
            format!("{codec}  {rate} kbps")
        } else {
            codec
        },
    })
}
fn fetch(req: Request, id: u64) -> Update {
    let filter = match req {
        Request::Area(code) => {
            let rows=directory(&format!("stations/search?hidebroken=true&has_geo_info=true&countrycode={code}&order=clickcount&reverse=true&limit=1000")).unwrap_or_default();
            return Update::Points(mapped_rows(&rows));
        }
        Request::Countries => {
            let mut rows: Vec<_> = directory("countries?hidebroken=true")
                .unwrap_or_default()
                .iter()
                .filter_map(|v| {
                    let code = clean(v, "iso_3166_1");
                    let name = clean(v, "name");
                    (code.len() == 2
                        && code.bytes().all(|b| b.is_ascii_uppercase())
                        && !name.is_empty())
                    .then_some((name, code))
                })
                .collect();
            rows.sort();
            return Update::Countries(rows);
        }
        Request::List(code) if !code.is_empty() => format!("&countrycode={code}"),
        Request::Search(q) => format!(
            "&name={}",
            q.bytes().map(|b| format!("%{b:02X}")).collect::<String>()
        ),
        _ => String::new(),
    };
    let Some(rows) = directory(&format!(
        "stations/search?hidebroken=true&order=clickcount&reverse=true&limit=400{filter}"
    )) else {
        return Update::List(id, vec![], "Directory unavailable. Try again.".into());
    };
    let mut seen = std::collections::HashSet::new();
    let stations = rows
        .iter()
        .filter_map(station)
        .filter(|s| seen.insert(s.stream.clone()))
        .collect();
    Update::List(id, stations, "No compatible stations found".into())
}
// Nearby place names from Natural Earth (public domain).
fn mapped(offset: usize) -> Vec<valkyria_ui::overlay_ui::radio::Point> {
    let rows=directory(&format!("stations/search?hidebroken=true&has_geo_info=true&order=clickcount&reverse=true&limit=1000&offset={offset}")).unwrap_or_default();
    mapped_rows(&rows)
}

fn mapped_rows(rows:&[serde_json::Value])->Vec<valkyria_ui::overlay_ui::radio::Point>{
    use valkyria_ui::overlay_ui::radio::{Point,Radio};
    let mut seen = std::collections::HashSet::new();
    rows.iter()
        .filter_map(|v| {
            let st = station(v)?;
            let lon = v["geo_long"].as_f64()? as f32;
            let lat = v["geo_lat"].as_f64()? as f32;
            if lon.abs() > 180.
                || lat.abs() > 89.
                || (lon == 0. && lat == 0.)
                || !seen.insert(st.stream.clone())
            {
                return None;
            }
            let city = Radio::city_for_station([lon,lat],v["countrycode"].as_str().unwrap_or(""))
                .unwrap_or(&st.country);
            Some(Point {
                coord: [lon, lat],
                city: city.into(),
                station: st,
            })
        })
        .collect()
}
impl Service {
    fn new() -> Self {
        let (tx, events) = mpsc::channel();
        let (directory, requests) = mpsc::channel::<(u64, Request)>();
        let (audio, controls) = mpsc::channel();
        let status = tx.clone();
        let geo = tx.clone();
        std::thread::spawn(move || {
            for offset in [0, 1000, 2000, 3000] {
                let points = mapped(offset);
                if geo.send(Update::Points(points)).is_err() {
                    break;
                }
            }
        });
        std::thread::spawn(move || {
            while let Ok((mut id, mut req)) = requests.recv() {
                if !matches!(req, Request::Countries) {
                    while let Ok((n, next)) = requests.try_recv() {
                        if matches!(next, Request::Countries) {
                            let _ = tx.send(fetch(next, n));
                        } else {
                            id = n;
                            req = next;
                        }
                    }
                }
                if tx.send(fetch(req, id)).is_err() {
                    break;
                }
            }
        });
        std::thread::spawn(move || playback(controls, status));
        Self {
            directory,
            audio,
            events,
            generation: 0,
        }
    }
}
pub fn tick(rt: &mut OverlayRuntime) {
    SERVICE.with(|slot| {
        let mut slot = slot.borrow_mut();
        let visible = rt.mode == OverlayMode::Menu && rt.page == OverlayPage::Radio;
        if slot.is_none() && !visible {
            return;
        }
        let r = &mut rt.radio;
        if slot.is_none() {
            r.queue.push(Request::Countries);
            r.load(Request::List(String::new()));
        }
        let svc = slot.get_or_insert_with(Service::new);
        for req in r.queue.drain(..) {
            match req {
                Request::Countries | Request::List(_) | Request::Search(_) | Request::Area(_) => {
                    svc.generation += 1;
                    let _ = svc.directory.send((svc.generation, req));
                }
                _ => {
                    if svc.audio.send(req).is_err() {
                        r.status = "Audio unavailable".into();
                    }
                }
            }
        }
        let mut changed = false;
        for update in svc.events.try_iter() {
            match update {
                Update::Points(points) => r.add_points(points),
                Update::Countries(c) => {
                    let selected = r.countries.get(r.selected).map(|p| p.1.clone());
                    r.countries.truncate(1);
                    r.countries.extend(c);
                    r.selected=r.countries.iter().position(|p|Some(&p.1)==selected.as_ref()).unwrap_or(0);
                }
                Update::List(n, stations, message) if n == svc.generation && r.local.is_none() => {
                    r.stations = stations;
                    r.message = message;
                    r.offset[1] = 0;
                }
                Update::Status(url, s) => {
                    if r.playing.as_ref().is_some_and(|st| st.stream == url) {
                        r.status = s;
                    }
                }
                _ => continue,
            }
            changed = true;
        }
        if visible && changed {
            rt.invalidate();
        }
    })
}
#[cfg(windows)]
fn playback(rx: Receiver<Request>, tx: Sender<Update>) {
    use windows::{
        Foundation::Uri,
        Media::{
            Core::MediaSource,
            Playback::{MediaPlaybackState, MediaPlayer},
        },
        Win32::System::WinRT::{RO_INIT_MULTITHREADED, RoInitialize, RoUninitialize},
        core::HSTRING,
    };
    if unsafe { RoInitialize(RO_INIT_MULTITHREADED) }.is_err() {
        while let Ok(req) = rx.recv() {
            if let Request::Play(url) = req {
                let _ = tx.send(Update::Status(url, "Windows audio unavailable".into()));
            }
        }
        return;
    }
    let mut current = String::new();
    let mut volume = 0.35;
    let mut player: Option<MediaPlayer> = None;
    let mut started = std::time::Instant::now();
    let mut last = "";
    loop {
        match rx.recv_timeout(Duration::from_millis(300)) {
            Ok(Request::Play(url)) => {
                current = url.clone();
                if let Some(old) = player.take() {
                    let _ = old.Close();
                }
                let open = || -> windows::core::Result<MediaPlayer> {
                    let uri = Uri::CreateUri(&HSTRING::from(url))?;
                    let src = MediaSource::CreateFromUri(&uri)?;
                    let p = MediaPlayer::new()?;
                    p.SetVolume(volume)?;
                    p.SetSource(&src)?;
                    p.Play()?;
                    Ok(p)
                };
                player = open().ok();
                started = std::time::Instant::now();
                last = "";
                if player.is_none() {
                    let _ = tx.send(Update::Status(
                        current.clone(),
                        "Could not open this station".into(),
                    ));
                }
            }
            Ok(Request::Toggle) => {
                if let Some(p) = player.as_ref() {
                    match p.PlaybackSession().and_then(|s| s.PlaybackState()) {
                        Ok(MediaPlaybackState::Playing) => {
                            let _ = p.Pause();
                        }
                        Ok(MediaPlaybackState::Paused) => {
                            started = std::time::Instant::now();
                            let _ = p.Play();
                        }
                        _ => {}
                    }
                }
            }
            Ok(Request::Stop) => {
                if let Some(p) = player.take() {
                    let _ = p.Close();
                }
            }
            Ok(Request::Volume(v)) => {
                volume = v as f64 / 100.;
                if let Some(p) = player.as_ref() {
                    let _ = p.SetVolume(volume);
                }
            }
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
            _ => {}
        }
        if let Some(p) = player.as_ref() {
            let state = p.PlaybackSession().and_then(|s| s.PlaybackState());
            let msg = match state {
                Ok(MediaPlaybackState::Playing) => {
                    started = std::time::Instant::now();
                    "Live"
                }
                Ok(MediaPlaybackState::Paused) if last == "Live" || last == "Paused" => {
                    started = std::time::Instant::now();
                    "Paused"
                }
                _ if started.elapsed() > Duration::from_secs(16) => {
                    "Station unavailable. Try another."
                }
                Ok(MediaPlaybackState::Buffering) => "Buffering...",
                _ => "Connecting...",
            };
            if msg != last {
                last = msg;
                let _ = tx.send(Update::Status(current.clone(), msg.into()));
            }
            if started.elapsed() > Duration::from_secs(16) {
                let _ = p.Close();
                player = None;
            }
        }
    }
    if let Some(p) = player {
        let _ = p.Close();
    }
    unsafe { RoUninitialize() };
}
#[cfg(not(windows))]
fn playback(rx: Receiver<Request>, tx: Sender<Update>) {
    while let Ok(req) = rx.recv() {
        if let Request::Play(url) = req {
            let _ = tx.send(Update::Status(url, "Radio requires Windows".into()));
        }
    }
}

#[cfg(test)]
pub(crate) fn sample(rt: &mut OverlayRuntime) {
    rt.page = OverlayPage::Radio;
    if let Some(path)=std::env::var_os("VALK_RADIO_FIXTURE"){
        let rows: Vec<serde_json::Value>=serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap();
        let points=mapped_rows(&rows);
        rt.radio.stations=points.iter().map(|pt|pt.station.clone()).collect();
        rt.radio.add_points(points);
        return;
    }
    if std::env::var_os("VALK_RADIO_DIRECTORY_TEST").is_none() {
        return;
    }
    if let Update::Countries(rows) = fetch(Request::Countries, 0) {
        rt.radio.countries.extend(rows);
    }
    if let Update::List(_, rows, msg) = fetch(Request::List(String::new()), 1) {
        rt.radio.stations = rows;
        rt.radio.message = msg;
    }
    rt.radio.add_points(mapped(0));
    assert!(rt.radio.points.len() > 50);
    assert!(rt.radio.countries.len() > 100 && rt.radio.stations.len() > 10);
}
#[test]
#[ignore]
fn radio_directory() {
    let mut rt = OverlayRuntime::default();
    sample(&mut rt);
    println!(
        "{} countries / {} worldwide",
        rt.radio.countries.len() - 1,
        rt.radio.stations.len()
    );
    let Update::Points(local)=fetch(Request::Area("HU"),2) else {panic!()};
    assert!(local.iter().any(|pt|pt.city=="Budapest"));
    for req in [Request::List("HU".into()), Request::Search("BBC".into())] {
        let Update::List(_, stations, _) = fetch(req, 1) else {
            panic!()
        };
        assert!(!stations.is_empty());
    }
}
#[cfg(windows)]
#[test]
#[ignore]
fn radio_silent_playback() {
    let (tx, rx) = mpsc::channel();
    let (out, events) = mpsc::channel();
    let handle = std::thread::spawn(move || playback(rx, out));
    tx.send(Request::Volume(0)).unwrap();
    tx.send(Request::Play(std::env::var("VALK_SILENCE").unwrap()))
        .unwrap();
    let mut ok = false;
    for _ in 0..5 {
        if let Ok(Update::Status(_, s)) = events.recv_timeout(Duration::from_secs(2)) {
            println!("{s}");
            if s == "Live" {
                ok = true;
                break;
            }
        }
    }
    for expected in ["Paused", "Live"] {
        tx.send(Request::Toggle).unwrap();
        let mut matched = false;
        for _ in 0..5 {
            if let Ok(Update::Status(_, status)) = events.recv_timeout(Duration::from_millis(650)) {
                println!("{status}");
                if status == expected {
                    matched = true;
                    break;
                }
            }
        }
        assert!(matched, "Did not enter {expected}");
    }
    tx.send(Request::Stop).ok();
    drop(tx);
    handle.join().unwrap();
    assert!(ok);
}
