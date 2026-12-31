//! Opt-in Tab presence. The game loop never waits for a network request.
//! Only the Mojang join request carries account credentials. Room messages
//! contain our own identity at verification, never other players' names.
use valkyria_auth::{
    AccountSession,
    live_oauth::{SystemHttpTransport, HttpRequest, HttpTransport, build_join_server_http_request},
    session::SessionJoinRequest,
};
use valkyria_ui::overlay_ui::wardrobe::{ITEMS, COLLECTION, Item, Outfit};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    collections::HashMap,
    sync::mpsc::{self, Receiver, Sender},
    time::{Duration, Instant},
};

const ENDPOINT: &str = "https://valk-tab-badges.compileddecompiled.workers.dev/v1";
const PULSE: Duration = Duration::from_secs(15);
const MAX_AGE: Duration = Duration::from_secs(42);
type Tags = HashMap<String, Outfit>;

// v3 retains original one-based catalog IDs. 193..256 are never transmitted:
// private uploads, local gear and future slots are outside the shared catalog.
fn wire_id(item:Item)->Option<u16>{
    if item.retired(){return None;}
    if let Some(i)=item.bundled_index(){return Some(257+i as u16);}
    let i=item as usize;
    (i<ITEMS.len() && (i<18 || item.cape().is_some())).then_some(i as u16+1)
}
pub(crate) fn encode(outfit:Outfit)->[u16;2] {
    [outfit[0],outfit[1]].map(|item|item.and_then(wire_id).unwrap_or(0))
}
fn decode(value:&Value)->Option<Outfit>{
    let ids:[u16;2]=serde_json::from_value(value.clone()).ok()?;
    let mut outfit=[None;3];
    for (slot,id) in ids.into_iter().enumerate(){
        if id==0{continue;}
        let item=if id>=257 { COLLECTION.get(usize::from(id-257))?.0 }
            else {*ITEMS.get(usize::from(id-1))?};
        if item.slot()!=slot{return None;}
        if id<=18 && item.retired(){continue;}
        if wire_id(item)!=Some(id){return None;}
        outfit[slot]=Some(item);
    }
    Some(outfit)
}

fn digest(s: &str) -> String {
    format!("{:x}", Sha256::digest(s.as_bytes()))
}
fn tag(room: &str, id: [u8; 16]) -> String {
    digest(&format!("{room}:{:032x}", u128::from_be_bytes(id)))
}
fn hex(s: &str, n: usize) -> bool {
    s.len() == n && s.bytes().all(|b| b.is_ascii_hexdigit())
}

#[derive(Default)]
pub(crate) struct Badges {
    pub revision: u64,
    room: String,
    active: Tags,
    last: Option<Instant>,
    worker: Option<Worker>,
    retry: Option<Instant>,
}
struct Worker {
    // Dropping the sender on disconnect, opt-out or Private mode wakes the worker.
    changes: Sender<Outfit>,
    sent: Outfit,
    updates: Receiver<(Instant, Tags)>,
}

impl Badges {
    pub fn contains(&self, id: [u8; 16]) -> bool {
        !self.active.is_empty() && self.active.contains_key(&tag(&self.room, id))
    }
    pub fn has_outfits(&self) -> bool {
        self.active.values().any(|outfit| *outfit != [None; 3])
    }
    pub fn outfit(&self, id: [u8; 16]) -> Option<Outfit> {
        if self.active.is_empty() {
            return None;
        }
        self.active
            .get(&tag(&self.room, id))
            .copied()
            .filter(|o| *o != [None; 3])
    }
    #[cfg(test)]
    pub(crate) fn set_test_outfits(&mut self, players: &[([u8; 16], Outfit)]) {
        self.set(
            players
                .iter()
                .map(|(id, items)| (tag(&self.room, *id), *items))
                .collect(),
        );
    }
    fn set(&mut self, tags: Tags) {
        if self.active != tags {
            self.active = tags;
            self.revision = self.revision.wrapping_add(1);
        }
    }
    pub fn update(
        &mut self,
        share: bool,
        uuid: &str,
        host: &str,
        port: u16,
        account: Option<&AccountSession>,
        outfit: Outfit,
    ) {
        // Keep local-only gear out of the badge worker, including its change queue.
        let outfit = outfit.map(|i| i.filter(|&v|wire_id(v).is_some()));
        let Some(account) = account.filter(|a| share && a.is_online && a.access_token.is_some())
        else {
            self.worker = None;
            self.retry = None;
            self.last = None;
            self.set(Tags::new());
            return;
        };
        let now = Instant::now();
        if self
            .last
            .is_some_and(|t| now.saturating_duration_since(t) > MAX_AGE)
        {
            self.last = None;
            self.set(Tags::new());
        }
        if let Some(worker) = &mut self.worker {
            if worker.sent != outfit {
                let _ = worker.changes.send(outfit);
                worker.sent = outfit;
            }
            match worker.updates.try_recv() {
                Ok((when, tags)) if now.saturating_duration_since(when) < MAX_AGE => {
                    self.last = Some(when);
                    self.set(tags);
                }
                Err(mpsc::TryRecvError::Disconnected) => {
                    self.worker = None;
                    self.retry = Some(now + Duration::from_secs(45));
                    self.set(Tags::new());
                }
                _ => {}
            }
            return;
        }
        if self.retry.is_some_and(|t| now < t) {
            return;
        }
        self.retry = Some(now + Duration::from_secs(60));
        let id = uuid.replace('-', "").to_ascii_lowercase();
        if !hex(&id, 32)
            || !account.uuid.replace('-', "").eq_ignore_ascii_case(&id)
            || host.is_empty()
        {
            return;
        }
        let room = digest(&format!(
            "v1:{}:{port}",
            host.trim().trim_end_matches('.').to_ascii_lowercase()
        ));
        self.room = room.clone();
        let account = account.clone();
        let (keep, stop) = mpsc::channel();
        let (send, updates) = mpsc::channel();
        if std::thread::Builder::new()
            .name("tab-presence".into())
            .spawn(move || {
                let http = SystemHttpTransport::new(8);
                run(&http, &room, &account, &stop, &send, outfit);
            })
            .is_ok()
        {
            self.worker = Some(Worker {
                changes: keep,
                sent: outfit,
                updates,
            });
        }
    }
}

fn post(http: &impl HttpTransport, body: Value) -> Option<Value> {
    let request = HttpRequest::post_json(ENDPOINT, &body).ok()?;
    let response = http.execute(&request).ok()?;
    if response.status != 200 || response.body.len() > 80000 {
        return None;
    }
    response.json().ok()
}

fn run(
    http: &impl HttpTransport,
    room: &str,
    account: &AccountSession,
    stop: &Receiver<Outfit>,
    updates: &Sender<(Instant, Tags)>,
    mut outfit: Outfit,
) -> Option<()> {
    let drain = |current: &mut Outfit| loop {
        match stop.try_recv() {
            Ok(next) => *current = next,
            Err(mpsc::TryRecvError::Disconnected) => return true,
            Err(mpsc::TryRecvError::Empty) => return false,
        }
    };
    if drain(&mut outfit) {
        return None;
    }
    let start = post(
        http,
        json!({"op":"start","room":room,"name":account.username}),
    )?;
    let challenge = start["challenge"].as_str()?;
    if !hex(challenge, 40) || !challenge.starts_with('1') || drain(&mut outfit) {
        return None;
    }
    let proof = SessionJoinRequest::from_session(account, challenge).ok()?;
    let join = build_join_server_http_request(&proof).ok()?;
    if http.execute(&join).ok()?.status != 204 || drain(&mut outfit) {
        return None;
    }
    let verified = post(
        http,
        json!({"op":"verify","room":room,"challenge":challenge}),
    )?;
    let lease = verified["lease"].as_str()?;
    if !hex(lease, 48) {
        return None;
    }
    let expected = digest(&format!(
        "{room}:{}",
        proof.selected_profile.to_ascii_lowercase()
    ));
    if verified["tag"].as_str() == Some(expected.as_str()) {
        while !drain(&mut outfit) {
            let Some(response) = post(
                http,
                json!({"op":"pulse","catalog":3,"room":room,"token":lease,"outfit":encode(outfit)}),
            ) else {
                break;
            };
            let Some(items) = response["tags"].as_array().filter(|v| v.len() <= 1024) else {
                break;
            };
            // A v1 room may return badges only. Missing or invalid looks never
            // turn into asset requests and never revoke the verified badge.
            let looks = response["outfits"]
                .as_array()
                .filter(|v| v.len() == items.len());
            let tags: Tags = items
                .iter()
                .enumerate()
                .filter_map(|(i, id)| {
                    let id = id.as_str().filter(|s| hex(s, 64))?;
                    let equipped = looks.and_then(|all| decode(&all[i])).unwrap_or([None; 3]);
                    Some((id.to_owned(), equipped))
                })
                .collect();
            if !tags.contains_key(&expected) || updates.send((Instant::now(), tags)).is_err() {
                break;
            }
            match stop.recv_timeout(PULSE) {
                Ok(next) => {
                    outfit = next;
                    // Coalesce quick outfit changes without blocking the game.
                    std::thread::sleep(Duration::from_millis(750));
                }
                Err(mpsc::RecvTimeoutError::Disconnected) => break,
                Err(mpsc::RecvTimeoutError::Timeout) => {}
            }
        }
    }
    post(http, json!({"op":"leave","room":room,"token":lease})).map(|_| ())
}

#[cfg(test)]
mod tests {
    use super::*;
    use valkyria_auth::live_oauth::{HttpResponse, MockHttpTransport};

    #[test]
    fn tab_badges_bind_uuid_to_room_and_keep_access_tokens_out_of_relay() {
        let room = digest("v1:test.invalid:25565");
        let account = AccountSession::online("Nova", &"ab".repeat(16), "mock-credential").unwrap();
        let http = MockHttpTransport::new();
        let own = tag(&room, [0xab; 16]);
        let other = tag(&room, [8; 16]);
        http.push_json_response(200, &json!({"challenge":"1".repeat(40)}));
        http.push_response(HttpResponse::empty(204));
        http.push_json_response(200, &json!({"lease":"b".repeat(48),"tag":own}));
        http.push_json_response(200, &json!({"tags":[own,other],"outfits":[[0,0],[8,5]]}));
        http.push_json_response(200, &json!({}));
        let (keep, stop) = mpsc::channel();
        let (send, recv) = mpsc::channel();
        std::thread::scope(|s| {
            let handler = &http;
            let name = &room;
            let user = &account;
            let t = s.spawn(move || run(handler, name, user, &stop, &send, [None; 3]));
            let (when, tags) = recv.recv_timeout(Duration::from_secs(2)).unwrap();
            drop(keep);
            t.join().unwrap().unwrap();
            let mut badges = Badges {
                room: room.clone(),
                last: Some(when),
                ..Default::default()
            };
            badges.set(tags);
            assert!(badges.contains([8; 16]) && badges.contains([0xab; 16]));
            assert!(!badges.contains([1; 16]));
            assert_ne!(tag("another-room", [8; 16]), other);
            assert_eq!(
                badges.outfit([8; 16]),
                Some([Some(ITEMS[7]), Some(ITEMS[4]), None])
            );
            badges.update(false, "", "", 0, None, [None; 3]);
            assert_eq!(badges.outfit([8; 16]), None);
            assert!(!badges.contains([8; 16]));
            assert_eq!(badges.revision, 2);
        });
        let requests = http.recorded_requests();
        assert_eq!(requests.len(), 5);
        for (i, r) in requests.iter().enumerate() {
            let body = std::str::from_utf8(r.body.as_ref().unwrap()).unwrap();
            assert_eq!(body.contains("mock-credential"), i == 1);
            if i == 1 {
                assert_eq!(
                    r.url,
                    "https://sessionserver.mojang.com/session/minecraft/join"
                );
            } else {
                assert_eq!(r.url, ENDPOINT);
                assert!(!body.contains("test.invalid"));
            }
        }
    }

    #[test]
    fn wardrobe_every_combination_round_trips() {
        for local in valkyria_ui::overlay_ui::wardrobe::LOCAL_CAPES.into_iter().chain(valkyria_ui::overlay_ui::wardrobe::GEAR) {
            assert_eq!(encode([Some(ITEMS[0]), Some(local), None]), [1, 0]);
            assert!(decode(&json!([1, local as usize + 1])).is_none());
        }
        for a in 0..=18 {
            for b in 0..=18 {
                let valid = matches!(a,0..=3|7..=9) && matches!(b,0|4..=6|10..=18);
                let outfit = decode(&json!([a, b]));
                assert_eq!(outfit.is_some(), valid);
                if let Some(items) = outfit {
                    assert_eq!(encode(items), [a, if matches!(b,6|15|18) { 0 } else { b }]);
                }
            }
        }
        assert_eq!(encode([None, Some(ITEMS[17]), None]), [0, 0]);
        assert!(decode(&json!([128, 44])).is_none());
        assert_eq!(encode([Some(ITEMS[18]), Some(ITEMS[30]), Some(ITEMS[42])]),[0,31]);
        assert_eq!(encode([Some(ITEMS[0]), Some(ITEMS[30]), Some(ITEMS[42])]),[1,31]);
        assert!(decode(&json!([19,31])).is_none());
        for item in ITEMS.into_iter().chain(valkyria_ui::overlay_ui::wardrobe::bundled())
            .filter(|item|item.cape().is_some() && !item.retired()){
            let outfit=[Some(ITEMS[0]),Some(item),None];
            assert_eq!(decode(&json!(encode(outfit))),Some(outfit));
        }
        for id in [193,232,256,363,65535] {assert!(decode(&json!([0,id])).is_none());}
    }
    #[test]
    fn tab_badges_reject_invalid_challenges_before_session_join() {
        let http = MockHttpTransport::new();
        let account = AccountSession::online("Nova", &"ab".repeat(16), "mock-credential").unwrap();
        http.push_json_response(200, &json!({"challenge":"invalid"}));
        let (_keep, stop) = mpsc::channel();
        let (send, _rx) = mpsc::channel();
        assert!(run(&http, "room", &account, &stop, &send, [None; 3]).is_none());
        assert_eq!(http.recorded_requests().len(), 1);
    }
}
