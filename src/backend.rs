//! Wayland input-method-v1 and v2. No keyboard grabs, global key injection or focus changes.
use std::{io::ErrorKind, time::Instant};
use wayland_client::{
    backend::WaylandError, protocol::wl_registry, Connection, Dispatch, EventQueue, QueueHandle,
};
use wayland_protocols::wp::input_method::zv1::client::{
    zwp_input_method_context_v1::{self as ctx, ZwpInputMethodContextV1 as Context},
    zwp_input_method_v1::{self as ime, ZwpInputMethodV1 as Method},
};

mod v2;
use unicode_segmentation::UnicodeSegmentation;
#[derive(PartialEq, Clone)]
enum Endpoint {
    V1(Context),
    V2(wayland_protocols_misc::zwp_input_method_v2::client::zwp_input_method_v2::ZwpInputMethodV2),
}
impl Endpoint {
    fn commit_string(&self, serial: u32, text: String) {
        match self {
            Self::V1(ctx) => ctx.commit_string(serial, text),
            Self::V2(ctx) => {
                ctx.commit_string(text);
                ctx.commit(serial);
            }
        }
    }
}
struct Focus<T> {
    current: Option<T>,
    serial: u32,
    generation: u64,
    sensitive: bool,
    terminal: bool,
    multiline: bool,
    next_len: u32,
    before_cursor: Option<String>,
}
impl<T> Default for Focus<T> {
    fn default() -> Self {
        Self {
            current: None,
            serial: 0,
            generation: 0,
            sensitive: true,
            terminal: false,
            multiline: false,
            next_len: 0,
            before_cursor: None,
        }
    }
}
impl<T: PartialEq> Focus<T> {
    fn activate(&mut self, id: T) {
        self.current = Some(id);
        self.terminal = false;
        self.multiline = false;
        self.serial = 0;
        self.sensitive = true;
        self.before_cursor = None;
        self.next_len = 0;
        self.generation = self.generation.wrapping_add(1);
    }
    fn deactivate(&mut self, id: T) {
        if self.current.as_ref() == Some(&id) {
            self.current = None;
            self.sensitive = true;
            self.before_cursor = None;
            self.next_len = 0;
            self.generation = self.generation.wrapping_add(1);
        }
    }
    fn reset(&mut self, id: T) {
        if self.current.as_ref() == Some(&id) {
            self.before_cursor = None;
            self.next_len = 0;
            self.generation = self.generation.wrapping_add(1);
        }
    }
    fn serial(&mut self, id: T, serial: u32) {
        if self.current.as_ref() == Some(&id) {
            self.serial = serial;
        }
    }
    fn content(&mut self, id: T, hint: u32, purpose: u32) {
        if self.current.as_ref() == Some(&id) {
            // text-input-v1: exclude hidden/sensitive hints, password (8), and unknown values.
            const PUBLIC_HINTS: u32 = 0x3f | 0x100 | 0x200;
            let sensitive = hint & !PUBLIC_HINTS != 0 || !matches!(purpose, 0..=7 | 9..=12);
            self.terminal = purpose == 12;
            self.multiline = hint & 0x200 != 0;
            if self.sensitive != sensitive {
                self.reset(id);
                self.sensitive = sensitive;
            }
        }
    }
    fn target(&self, expected: u64) -> Result<(&T, u32), String> {
        self.current
            .as_ref()
            .filter(|_| self.generation == expected)
            .map(|id| (id, self.serial))
            .ok_or_else(|| "Missing or changed Wayland input context".into())
    }
}

#[derive(Default)]
struct State {
    method: Option<(u32, Method)>,
    focus: Focus<Endpoint>,
    v2: v2::V2,
}
impl Dispatch<wl_registry::WlRegistry, ()> for State {
    fn event(
        state: &mut Self,
        registry: &wl_registry::WlRegistry,
        event: wl_registry::Event,
        _: &(),
        _: &Connection,
        q: &QueueHandle<Self>,
    ) {
        match event {
            wl_registry::Event::Global {
                name,
                interface,
                version,
            } if interface == "zwp_input_method_v1"
                && version >= 1
                && state.method.is_none()
                && state.v2.method.is_none() =>
            {
                state.method = Some((name, registry.bind(name, 1, q, ())));
            }
            wl_registry::Event::GlobalRemove { name }
                if state.method.as_ref().is_some_and(|(n, _)| *n == name) =>
            {
                state.method = None;
                if let Some(id) = state.focus.current.clone() {
                    state.focus.deactivate(id);
                }
            }
            wl_registry::Event::Global {
                name,
                interface,
                version,
            } if version >= 1 => match interface.as_str() {
                "zwp_input_method_manager_v2" => {
                    state.v2.manager.get_or_insert(name);
                }
                "wl_seat" => {
                    state.v2.seat.get_or_insert(name);
                }
                _ => {}
            },
            wl_registry::Event::GlobalRemove { name } => state.v2.removed(name),
            _ => {}
        }
    }
}
impl Dispatch<Method, ()> for State {
    wayland_client::event_created_child!(State,Method,[ime::EVT_ACTIVATE_OPCODE => (Context,())]);
    fn event(
        state: &mut Self,
        method: &Method,
        event: ime::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            ime::Event::Activate { id }
                if state.method.as_ref().is_some_and(|(_, m)| m == method) =>
            {
                id.modifiers_map(b"Control\0Shift\0Mod1\0Mod4\0".to_vec());
                state.focus.activate(Endpoint::V1(id));
            }
            ime::Event::Deactivate { context } => {
                state.focus.deactivate(Endpoint::V1(context.clone()));
                context.destroy();
            }
            _ => {}
        }
    }
}
impl Dispatch<Context, ()> for State {
    fn event(
        state: &mut Self,
        id: &Context,
        event: ctx::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        let id = &Endpoint::V1(id.clone());
        match event {
            ctx::Event::CommitState { serial } => state.focus.serial(id.clone(), serial),
            ctx::Event::Reset => state.focus.reset(id.clone()),
            ctx::Event::SurroundingText {
                text,
                cursor,
                anchor,
            } if state.focus.current.as_ref() == Some(id) => {
                state.focus.before_cursor = if !state.focus.sensitive && cursor == anchor {
                    text.get(..cursor as usize).map(str::to_owned)
                } else {
                    None
                };
            }
            ctx::Event::ContentType { hint, purpose } => {
                state.focus.content(id.clone(), hint, purpose)
            }
            _ => {}
        }
    }
}
mod facade;
pub use facade::Backend;

struct Wayland {
    conn: Connection,
    queue: EventQueue<State>,
    state: State,
    started: Instant,
}
impl Wayland {
    pub fn capability_notice(&self) -> &'static str {
        if self.state.v2.method.is_some() {
            "Wayland v2: text and contextual edits only; shortcuts unavailable"
        } else {
            "Wayland v1: text and single keys; shortcuts unavailable"
        }
    }
    pub fn connect() -> Result<Self, String> {
        let conn = Connection::connect_to_env().map_err(|e| format!("Wayland connection: {e}"))?;
        Self::from_connection(conn)
    }
    pub fn from_connection(conn: Connection) -> Result<Self, String> {
        let mut queue = conn.new_event_queue();
        let registry = conn.display().get_registry(&queue.handle(), ());
        let mut state = State::default();
        // Discover the method, then surface compositor rejection of the bind.
        for pass in 0..2 {
            if pass == 1 && state.method.is_none() {
                state.v2.register(&registry, &queue.handle())?;
            }
            queue
                .roundtrip(&mut state)
                .map_err(|e| format!("Wayland IME registration: {e}"))?;
        }
        if state.v2.unavailable || (state.method.is_none() && state.v2.method.is_none()) {
            return Err("Wayland input method unavailable".into());
        }
        Ok(Self {
            conn,
            queue,
            state,
            started: Instant::now(),
        })
    }
    pub fn active(&self) -> bool {
        self.state.focus.current.is_some()
    }
    pub fn terminal(&self) -> bool {
        self.active() && !self.sensitive() && self.state.focus.terminal
    }
    pub fn sensitive(&self) -> bool {
        self.state.focus.sensitive || self.state.v2.transitioning()
    }
    pub fn generation(&self) -> u64 {
        self.state.focus.generation
    }
    pub fn poll(&mut self) -> Result<(), String> {
        self.read_events().inspect_err(|_| self.invalidate())?;
        self.flush()
    }
    fn invalidate(&mut self) {
        if let Some(id) = self.state.focus.current.clone() {
            self.state.focus.deactivate(id);
        }
    }
    fn read_events(&mut self) -> Result<(), String> {
        if let Some(read) = self.conn.prepare_read() {
            match read.read() {
                Ok(_) => {}
                Err(WaylandError::Io(e)) if e.kind() == ErrorKind::WouldBlock => {}
                Err(e) => return Err(format!("Wayland read: {e}")),
            }
        }
        self.queue
            .dispatch_pending(&mut self.state)
            .map_err(|e| format!("Wayland dispatch: {e}"))?;
        if self.state.v2.unavailable
            || (self.state.method.is_none() && self.state.v2.method.is_none())
        {
            return Err("Wayland input method removed".into());
        }
        Ok(())
    }
    fn flush(&mut self) -> Result<(), String> {
        self.conn
            .flush()
            .inspect_err(|_| self.invalidate())
            .map_err(|e| format!("Wayland flush: {e}"))
    }
    fn ensure_ready(&self) -> Result<(), String> {
        if self.state.v2.transitioning() {
            return Err("Wayland input state awaiting done".into());
        }
        Ok(())
    }
    fn target(&mut self) -> Result<(&Endpoint, u32), String> {
        let generation = self.generation();
        self.poll()?;
        self.ensure_ready()?;
        self.state.focus.target(generation)
    }
    pub fn preedit(&mut self, text: &str) -> Result<(), String> {
        check_text(text)?;
        let (ctx, serial) = self.target()?;
        let end = text.len() as i32;
        match ctx {
            Endpoint::V1(ctx) => {
                ctx.preedit_cursor(end);
                ctx.preedit_string(serial, text.into(), text.into());
            }
            Endpoint::V2(ctx) => {
                ctx.set_preedit_string(text.into(), end, end);
                ctx.commit(serial);
            }
        }
        self.flush()
    }
    pub fn commit(&mut self, text: &str) -> Result<(), String> {
        check_text(text)?;
        let (ctx, serial) = self.target()?;
        ctx.commit_string(serial, text.into());
        self.state.focus.before_cursor = None;
        self.state.focus.next_len = 0;
        self.flush()
    }
    /// Asynchronous output must retain the original non-private input context.
    pub fn commit_for(&mut self, generation: u64, text: &str) -> Result<(), String> {
        check_text(text)?;
        self.poll()?;
        self.ensure_ready()?;
        let focus = &self.state.focus;
        let (ctx, serial) = focus.target(generation)?;
        if focus.sensitive {
            return Err("Private Wayland input context".into());
        }
        ctx.commit_string(serial, text.into());
        self.state.focus.before_cursor = None;
        self.state.focus.next_len = 0;
        self.flush()
    }

    /// Preview a whitespace-delimited suffix without losing trailing spaces.
    pub fn word_before(&self, count: usize) -> Option<&str> {
        if self.sensitive() {
            return None;
        }
        let before = self.state.focus.before_cursor.as_deref()?;
        let mut prefix = before;
        for _ in 0..count {
            let end = prefix.trim_end();
            if end.is_empty() {
                return None;
            }
            prefix = end.trim_end_matches(|c: char| !c.is_whitespace());
        }
        (count != 0).then(|| &before[prefix.len()..])
    }

    pub fn can_replace(&self) -> bool {
        matches!(self.state.focus.current, Some(Endpoint::V2(_))) && !self.sensitive()
    }
    pub fn delete_before(&mut self, expected: &str) -> Result<(), String> {
        self.replace_before(expected, "")
    }
    pub fn replace_before(&mut self, expected: &str, replacement: &str) -> Result<(), String> {
        check_text(replacement)?;
        if replacement.chars().any(char::is_control) {
            return Err("Unsafe replacement".into());
        }
        check_text(expected)?;
        let generation = self.generation();
        self.poll()?;
        self.ensure_ready()?;
        let focus = &self.state.focus;
        let (ctx, serial) = focus.target(generation)?;
        if expected.is_empty()
            || focus.sensitive
            || !focus
                .before_cursor
                .as_ref()
                .is_some_and(|s| s.ends_with(expected))
        {
            return Err("No matching editable Wayland surrounding text".into());
        }
        // KWin's v1 bridge can send text-input-v3.done immediately after deletion.
        if !replacement.is_empty() && !matches!(ctx, Endpoint::V2(_)) {
            return Err("Atomic replacement unavailable".into());
        }
        let bytes = expected.len() as u32;
        match ctx {
            Endpoint::V1(ctx) => {
                ctx.delete_surrounding_text(-(bytes as i32), bytes);
                ctx.commit_string(serial, String::new());
            }
            Endpoint::V2(ctx) => {
                ctx.delete_surrounding_text(bytes, 0);
                if !replacement.is_empty() {
                    ctx.commit_string(replacement.to_owned());
                }
                ctx.commit(serial);
            }
        }
        self.state.focus.before_cursor = None;
        self.state.focus.next_len = 0;
        self.flush()
    }

    pub fn key(&mut self, evdev_key: u32) -> Result<(), String> {
        self.send_symbol(key_sym(evdev_key).ok_or("Unsupported key")?, 0)
    }
    pub fn chord(&mut self, keys: &[String]) -> Result<(), String> {
        let (sym, mods) = parse_chord(keys)?;
        self.send_symbol(sym, mods)
    }
    fn send_symbol(&mut self, sym: u32, mods: u32) -> Result<(), String> {
        let time = self.started.elapsed().as_millis() as u32;
        let generation = self.generation();
        self.poll()?;
        self.ensure_ready()?;
        let focus = &self.state.focus;
        let (ctx, serial) = focus.target(generation)?;
        let ctx = match ctx {
            Endpoint::V1(ctx) => ctx,
            Endpoint::V2(ctx) => {
                match sym {
                    0xff08 if mods == 0 && !focus.sensitive => {
                        let last = focus
                            .before_cursor
                            .as_deref()
                            .and_then(|s| s.graphemes(true).next_back())
                            .ok_or("No preceding grapheme")?;
                        ctx.delete_surrounding_text(last.len() as u32, 0);
                    }
                    0xffff if mods == 0 && !focus.sensitive && focus.next_len > 0 => {
                        ctx.delete_surrounding_text(0, focus.next_len);
                    }
                    0xff0d
                        if mods == 0 && !focus.sensitive && focus.multiline && !focus.terminal =>
                    {
                        ctx.commit_string("\n".into())
                    }
                    0x20 if mods == 0 => ctx.commit_string(" ".into()),
                    _ => return Err("Wayland v2: unsupported edit or shortcut".into()),
                }
                ctx.commit(serial);
                self.state.focus.before_cursor = None;
                self.state.focus.next_len = 0;
                return self.flush();
            }
        };
        // KWin strips modifiers on text-input-v3 but not v2. The IME cannot
        // distinguish the target protocol; never inject an unintended bare key.
        if mods != 0 {
            return Err("Cannot guarantee shortcut delivery to this Wayland target".into());
        }
        ctx.keysym(serial, time, sym, 1, 0);
        ctx.keysym(serial, time, sym, 0, 0);
        self.state.focus.before_cursor = None;
        self.state.focus.next_len = 0;
        self.flush()
    }
}

fn check_text(text: &str) -> Result<(), String> {
    // preedit_string carries two strings in one 4096-byte Wayland message.
    if text.len() > 2000 || text.contains('\0') {
        Err("Invalid or oversized IME text".into())
    } else {
        Ok(())
    }
}
const KEYS: &[(u32, &str, u32)] = &[
    (1, "esc", 0xff1b),
    (14, "backspace", 0xff08),
    (15, "tab", 0xff09),
    (28, "enter", 0xff0d),
    (57, "space", 0x20),
    (102, "home", 0xff50),
    (107, "end", 0xff57),
    (103, "up", 0xff52),
    (105, "left", 0xff51),
    (106, "right", 0xff53),
    (108, "down", 0xff54),
    (111, "delete", 0xffff),
];
fn key_sym(code: u32) -> Option<u32> {
    match code {
        59..=68 => Some(0xffbe + code - 59),
        87..=88 => Some(0xffc8 + code - 87),
        _ => KEYS.iter().find(|k| k.0 == code).map(|k| k.2),
    }
}
fn parse_chord(keys: &[String]) -> Result<(u32, u32), String> {
    let (key, mods) = keys.split_last().ok_or("Empty chord")?;
    let mut mask = 0;
    for name in mods {
        mask |= match name.to_ascii_lowercase().as_str() {
            "ctrl" | "control" => 1,
            "shift" => 2,
            "alt" => 4,
            "super" => 8,
            _ => return Err("Unsupported modifier".into()),
        };
    }
    let key = key.to_ascii_lowercase();
    let sym = if key.len() == 1 && key.as_bytes()[0].is_ascii_graphic() {
        key.as_bytes()[0] as u32
    } else if let Some(n) = key
        .strip_prefix('f')
        .and_then(|s| s.parse::<u32>().ok())
        .filter(|n| (1..=12).contains(n))
    {
        0xffbd + n
    } else {
        KEYS.iter()
            .find(|k| k.1 == key)
            .ok_or("Unsupported chord key")?
            .2
    };
    Ok((sym, mask))
}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn context_changes_invalidate_pending_edits() {
        let mut focus = Focus::<u32>::default();
        assert!(focus.target(0).is_err());
        focus.activate(12);
        let first = focus.generation;
        assert_eq!(focus.target(first), Ok((&12, 0)));
        focus.serial(12, 99);
        assert_eq!(focus.target(first), Ok((&12, 99)));
        focus.reset(12);
        assert!(focus.target(first).is_err());
        focus.activate(27);
        let second = focus.generation;
        focus.serial(12, 100);
        focus.deactivate(12);
        assert_eq!(focus.target(second), Ok((&27, 0)));
        focus.deactivate(27);
        assert!(focus.target(second).is_err());
    }

    #[test]
    fn validates_wayland_strings_by_bytes_and_allows_preedit_clear() {
        assert!(check_text("").is_ok());
        assert!(check_text("한글").is_ok());
        assert!(check_text("x\0y").is_err());
        assert!(check_text(&"한".repeat(1400)).is_err());
    }

    #[test]
    fn unknown_purpose_fails_closed() {
        let mut focus = Focus::default();
        focus.activate(4);
        focus.content(4, 0x300, 12);
        assert!(!focus.sensitive);
        focus.content(4, 0, 13);
        assert!(focus.sensitive);
    }

    #[test]
    fn unknown_hint_fails_closed_even_when_mixed_with_known_flags() {
        let mut focus = Focus::default();
        focus.activate(4);
        focus.content(4, 7, 0);
        assert!(!focus.sensitive);
        focus.content(4, 0x407, 0);
        assert!(focus.sensitive);
    }

    #[test]
    fn unknown_or_private_content_is_sensitive() {
        let mut focus = Focus::<u32>::default();
        focus.activate(4);
        assert!(focus.sensitive);
        focus.content(4, 0, 0);
        assert!(!focus.sensitive);
        focus.content(4, 0x80, 0);
        assert!(focus.sensitive);
        focus.content(4, 0, 8);
        assert!(focus.sensitive);
    }

    #[test]
    fn translates_keys_and_rejects_unsupported_chords() {
        assert_eq!(
            parse_chord(&["Ctrl".into(), "Shift".into(), "P".into()]),
            Ok((0x70, 3))
        );
        assert_eq!(parse_chord(&["F12".into()]), Ok((0xffc9, 0)));
        assert!(parse_chord(&["X".into(), "S".into()]).is_err());
        assert!(parse_chord(&[]).is_err());
        assert_eq!(key_sym(14), Some(0xff08));
        assert_eq!(key_sym(111), Some(0xffff));
        assert_eq!(key_sym(0), None);
    }
}
