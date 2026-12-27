//! GlobalShortcuts portal. Run registration and polling on a dedicated thread.
//! The caller supplies a dedicated connection, a fresh focus snapshot on every
//! poll and must stop recording on Cancel, poll error or session teardown.
#[cfg(feature = "gui")]
use std::{
    collections::HashMap,
    sync::mpsc::{self, Receiver},
    thread,
    time::{Duration, Instant},
};
#[cfg(feature = "gui")]
use zbus::{
    blocking::{Connection, MessageIterator, Proxy},
    zvariant::{OwnedObjectPath, OwnedValue, Value},
    Message,
};
#[cfg(feature = "gui")]
const NAME: &str = "org.freedesktop.portal.Desktop";
#[cfg(feature = "gui")]
const BASE: &str = "/org/freedesktop/portal/desktop";
#[cfg(feature = "gui")]
const API: &str = "org.freedesktop.portal.GlobalShortcuts";
#[cfg(feature = "gui")]
type Options = HashMap<String, OwnedValue>;
#[cfg(feature = "gui")]
type Result<T> = std::result::Result<T, &'static str>;
#[derive(Default, Clone, Copy)]
pub struct Access {
    pub consent: bool,
    pub voice: bool,
    pub hotkeys: bool,
    pub locked: bool,
    pub private: bool,
    pub field: Option<(u64, u64)>,
}
impl Access {
    fn enabled(self) -> bool {
        self.consent && self.voice && self.hotkeys
    }
    pub fn permitted(self) -> bool {
        self.enabled() && !self.locked && !self.private && self.field.is_some()
    }
}
#[derive(Debug, PartialEq, Eq)]
pub enum Action {
    Start(u64, u64),
    Stop,
    Cancel,
}
#[derive(Default)]
pub struct Gate {
    active: Option<(u64, u64)>,
    last: Option<u64>,
    toggle: bool,
    pressed: bool,
}
impl Gate {
    pub fn check(&mut self, a: Access) -> Option<Action> {
        if !a.permitted() || self.active.is_some() && self.active != a.field {
            self.pressed = false;
            return self.active.take().map(|_| Action::Cancel);
        }
        None
    }
    pub fn event(&mut self, a: Access, id: &str, down: bool, t: u64) -> Option<Action> {
        if let Some(cancel) = self.check(a) {
            return Some(cancel);
        }
        if !a.permitted()
            || !matches!(id, "hold" | "toggle")
            || self.last.is_some_and(|prev| prev > t || prev == t && down)
        {
            return None;
        }
        self.last = Some(t);
        if id == "toggle" {
            if !down {
                self.pressed = false;
                return None;
            }
            if self.pressed {
                return None;
            }
            self.pressed = true;
        }
        if self.active.is_some() {
            if self.toggle != (id == "toggle") || self.toggle != down {
                return None;
            }
            self.active = None;
            return Some(Action::Stop);
        }
        if !down {
            return None;
        }
        let (field, generation) = a.field?;
        self.active = a.field;
        self.toggle = id == "toggle";
        Some(Action::Start(field, generation))
    }
}
#[cfg(feature = "gui")]
mod portal {
    use super::*;
    fn owner(c: &Connection) -> Result<String> {
        Proxy::new(
            c,
            "org.freedesktop.DBus",
            "/org/freedesktop/DBus",
            "org.freedesktop.DBus",
        )
        .map_err(|_| "bus unavailable")?
        .call("GetNameOwner", &(NAME,))
        .map_err(|_| "portal unavailable")
    }
    fn matches_signal(m: &Message, owner: &str, path: &str, interface: &str, member: &str) -> bool {
        let h = m.header();
        h.sender().is_some_and(|s| s.as_str() == owner)
            && h.path().is_some_and(|p| p.as_str() == path)
            && h.interface().is_some_and(|i| i.as_str() == interface)
            && h.member().is_some_and(|n| n.as_str() == member)
    }
    pub struct Portal {
        bus: Connection,
        owner: String,
        session: String,
        rx: Receiver<(Instant, Message)>,
        gate: Gate,
        field: Option<(u64, u64)>,
        since: Instant,
        closed: bool,
    }
    impl Portal {
        pub fn register(bus: Connection, a: Access) -> Result<Self> {
            if !a.permitted() {
                return Err("explicit permission required");
            }
            let name = owner(&bus)?;
            let sender = bus
                .unique_name()
                .ok_or("missing unique sender")?
                .as_str()
                .trim_start_matches(':')
                .replace('.', "_");
            let session = format!("{BASE}/session/{sender}/voice");
            let signals = MessageIterator::for_match_rule(
                format!("type='signal',sender='{name}'").as_str(),
                &bus,
                Some(32),
            )
            .map_err(|_| "cannot subscribe")?;
            let (tx, rx) = mpsc::sync_channel(32);
            thread::Builder::new()
                .name("gauss-shortcuts".into())
                .spawn(move || {
                    for m in signals {
                        let Ok(m) = m else { break };
                        if tx.try_send((Instant::now(), m)).is_err() {
                            break;
                        }
                    }
                })
                .map_err(|_| "cannot receive")?;
            let mut p = Self {
                bus,
                owner: name,
                session,
                rx,
                gate: Gate::default(),
                field: a.field,
                since: Instant::now(),
                closed: false,
            };
            let proxy = Proxy::new(&p.bus, p.owner.as_str(), BASE, API)
                .map_err(|_| "portal unavailable")?;
            let opts = HashMap::from([
                ("handle_token", Value::from("create")),
                ("session_handle_token", Value::from("voice")),
            ]);
            let req: OwnedObjectPath = proxy
                .call("CreateSession", &(opts,))
                .map_err(|_| "create failed")?;
            let mut response = p.response(req, &sender, "create")?;
            let path =
                String::try_from(response.remove("session_handle").ok_or("missing session")?)
                    .map_err(|_| "invalid session")?;
            if path != p.session {
                return Err("wrong session");
            }
            let keys = [("hold", "Hold to dictate"), ("toggle", "Toggle dictation")]
                .map(|(key, description)| {
                    (
                        key,
                        HashMap::from([("description", Value::from(description))]),
                    )
                })
                .to_vec();
            let req = proxy
                .call(
                    "BindShortcuts",
                    &(
                        OwnedObjectPath::try_from(path).map_err(|_| "invalid path")?,
                        keys,
                        "",
                        HashMap::from([("handle_token", Value::from("bind"))]),
                    ),
                )
                .map_err(|_| "bind failed")?;
            let mut response = p.response(req, &sender, "bind")?;
            let list = Vec::<(String, Options)>::try_from(
                response.remove("shortcuts").ok_or("no bindings")?,
            )
            .map_err(|_| "invalid bindings")?;
            if !["hold", "toggle"]
                .iter()
                .all(|key| list.iter().any(|(id, _)| id == key))
            {
                return Err("missing bindings");
            }
            drop(proxy);
            p.since = Instant::now();
            Ok(p)
        }
        fn response(&self, path: OwnedObjectPath, sender: &str, token: &str) -> Result<Options> {
            if path.as_str() != format!("{BASE}/request/{sender}/{token}") {
                return Err("wrong request");
            }
            let limit = Instant::now() + Duration::from_secs(60);
            loop {
                let (_, m) = self
                    .rx
                    .recv_timeout(limit.saturating_duration_since(Instant::now()))
                    .map_err(|_| "request expired")?;
                if matches_signal(
                    &m,
                    &self.owner,
                    path.as_str(),
                    "org.freedesktop.portal.Request",
                    "Response",
                ) {
                    let (code, results): (u32, Options) =
                        m.body().deserialize().map_err(|_| "bad response")?;
                    if code != 0 {
                        return Err("not authorized");
                    }
                    return Ok(results);
                }
            }
        }
        pub fn poll(&mut self, a: Access) -> Result<Option<Action>> {
            if self.closed {
                return Err("session closed");
            }
            if !a.enabled() || owner(&self.bus).as_deref() != Ok(self.owner.as_str()) {
                self.close();
                return Ok(Some(Action::Cancel));
            }
            let next = a.field.filter(|_| a.permitted());
            if self.field != next {
                self.field = next;
                self.since = Instant::now();
            }
            if let Some(cancel) = self.gate.check(a) {
                return Ok(Some(cancel));
            }
            loop {
                let (at, m) = match self.rx.try_recv() {
                    Ok(v) => v,
                    Err(mpsc::TryRecvError::Empty) => return Ok(None),
                    Err(_) => {
                        self.close();
                        return Ok(Some(Action::Cancel));
                    }
                };
                if matches_signal(
                    &m,
                    &self.owner,
                    &self.session,
                    "org.freedesktop.portal.Session",
                    "Closed",
                ) {
                    self.close();
                    return Ok(Some(Action::Cancel));
                }
                let down = matches_signal(&m, &self.owner, BASE, API, "Activated");
                if !down && !matches_signal(&m, &self.owner, BASE, API, "Deactivated") {
                    continue;
                }
                let (session, key, t, _): (OwnedObjectPath, String, u64, Options) =
                    m.body().deserialize().map_err(|_| "invalid event")?;
                if session.as_str() != self.session || at < self.since {
                    continue;
                }
                if at.elapsed() > Duration::from_secs(2) {
                    self.gate = Gate::default();
                    return Ok(Some(Action::Cancel));
                }
                return Ok(self.gate.event(a, &key, down, t));
            }
        }
        pub fn close(&mut self) {
            if self.closed {
                return;
            }
            self.closed = true;
            if let Ok(session) = Proxy::new(
                &self.bus,
                self.owner.as_str(),
                self.session.as_str(),
                "org.freedesktop.portal.Session",
            ) {
                let _ = session.call_noreply("Close", &());
            }
            let _ = self.bus.clone().close();
        }
    }
    impl Drop for Portal {
        fn drop(&mut self) {
            self.close()
        }
    }
}
#[cfg(feature = "gui")]
pub use portal::Portal;
