//! The seat-scoped v2 protocol double-buffers changes until done.
use super::{Endpoint, State};
use unicode_segmentation::UnicodeSegmentation;
use wayland_client::{
    protocol::{wl_registry::WlRegistry, wl_seat::WlSeat},
    Connection, Dispatch, QueueHandle,
};
use wayland_protocols_misc::zwp_input_method_v2::client::{
    zwp_input_method_manager_v2::ZwpInputMethodManagerV2 as Manager,
    zwp_input_method_v2::{Event, ZwpInputMethodV2 as Method},
};

wayland_client::delegate_noop!(State: ignore WlSeat);
wayland_client::delegate_noop!(State: ignore Manager);

#[derive(Default)]
pub(super) struct V2 {
    pub(super) manager: Option<u32>,
    pub(super) seat: Option<u32>,
    pub(super) method: Option<Method>,
    pub(super) unavailable: bool,
    serial: u32,
    pending: Pending,
}
#[derive(Default)]
struct Pending {
    active: Option<bool>,
    content: Option<(u32, u32)>,
    before: Option<Option<String>>,
    next_len: u32,
}
impl V2 {
    pub(super) fn register(
        &mut self,
        reg: &WlRegistry,
        q: &QueueHandle<State>,
    ) -> Result<(), String> {
        let (Some(m), Some(s)) = (self.manager, self.seat) else {
            return Err("Wayland input method not advertised (need v1 or v2 with wl_seat)".into());
        };
        let manager: Manager = reg.bind(m, 1, q, ());
        let seat: WlSeat = reg.bind(s, 1, q, ());
        self.method = Some(manager.get_input_method(&seat, q, ()));
        Ok(())
    }
    pub(super) fn transitioning(&self) -> bool {
        self.pending.active.is_some()
            || self.pending.content.is_some()
            || self.pending.before.is_some()
    }
    pub(super) fn removed(&mut self, name: u32) {
        if self.manager == Some(name) || self.seat == Some(name) {
            if self.method.is_some() {
                self.unavailable = true;
            }
            if self.manager == Some(name) {
                self.manager = None;
            } else {
                self.seat = None;
            }
        }
    }
}

impl Dispatch<Method, ()> for State {
    fn event(
        state: &mut Self,
        id: &Method,
        event: Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        let v = &mut state.v2;
        if v.unavailable || v.method.as_ref() != Some(id) {
            return;
        }
        let p = &mut v.pending;
        match event {
            Event::Activate => {
                *p = Pending {
                    active: Some(true),
                    ..Pending::default()
                }
            }
            Event::Deactivate => {
                *p = Pending {
                    active: Some(false),
                    ..Pending::default()
                }
            }
            Event::ContentType { hint, purpose } => p.content = Some((hint.into(), purpose.into())),
            Event::SurroundingText {
                mut text,
                cursor,
                anchor,
            } => {
                p.next_len = 0;
                p.before = Some(
                    if cursor == anchor
                        && (cursor as usize == text.len()
                            || text
                                .grapheme_indices(true)
                                .any(|(i, _)| i == cursor as usize))
                    {
                        p.next_len = text[cursor as usize..]
                            .graphemes(true)
                            .next()
                            .map_or(0, |g| g.len() as u32);
                        text.truncate(cursor as usize);
                        Some(text)
                    } else {
                        None
                    },
                );
            }
            Event::Unavailable => {
                v.unavailable = true;
                v.pending = Pending::default();
                id.destroy();
            }
            Event::Done => {
                v.serial = v.serial.wrapping_add(1);
                let update = std::mem::take(p);
                let focus = &mut state.focus;
                let endpoint = Endpoint::V2(id.clone());
                match update.active {
                    Some(true) => focus.activate(endpoint.clone()),
                    Some(false) => focus.deactivate(endpoint.clone()),
                    None => {}
                }
                if focus.current.as_ref() != Some(&endpoint) {
                    return;
                }
                if let Some((hint, purpose)) = update.content {
                    // Text-input-v3 adds PIN at 9 and shifts date through terminal by one.
                    let v1_purpose = match purpose {
                        9 => 8,
                        10..=13 => purpose - 1,
                        other => other,
                    };
                    focus.content(endpoint.clone(), hint, v1_purpose);
                }
                if !focus.sensitive {
                    if let Some(before) = update.before {
                        focus.before_cursor = before;
                        focus.next_len = update.next_len;
                    }
                }
                focus.serial(endpoint, v.serial);
            }
            _ => {}
        }
    }
}
