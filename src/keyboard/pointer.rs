use super::{Action, Key, Keyboard, LayoutMode, Panel, SpaceGesture, MODS};

const HOLD_MS: u64 = 450;
const SLOP: f32 = 8.;
const FLICK: f32 = 18.;
const LANGUAGE_SWIPE: f32 = 32.;
const EDGE_MARGIN: f32 = 4.;
const MAX_ROLLOVER_SLOTS: usize = 4;

struct RolloverSlot {
    id: u64,
    key: Key,
    width: f32,
    height: f32,
    x: f32,
    y: f32,
    committed: bool,
}

#[derive(Default)]
pub struct Pointer(Option<Stroke>, Vec<RolloverSlot>);

struct Stroke {
    keys: Vec<Key>,
    origin: usize,
    width: f32,
    height: f32,
    x: f32,
    y: f32,
    start: u64,
    path: String,
    steps: (i32, i32),
    moved: bool,
    handled: bool,
    selection_contact: bool,
    secondary_contacts: Vec<u64>,
    space_gesture: SpaceGesture,
    mode: LayoutMode,
    glide_pad: bool,
    panel: Option<(bool, Panel)>,
}

fn letter(key: &Key) -> bool {
    !key.suggestion && key.label.len() == 1 && key.label.as_bytes()[0].is_ascii_lowercase()
}

impl Pointer {
    pub fn down(&mut self, k: &Keyboard, width: f32, height: f32, x: f32, y: f32, now_ms: u64) {
        let keys = k.keys(width, height);
        self.0 = k.locate(&keys, width, height, x, y).map(|origin| {
            let key = &keys[origin];
            let right = x >= width * 0.5;
            let panel = (k.mode == LayoutMode::Split
                && !k.glide_pad
                && !key.suggestion
                && key.label == "Mode")
                .then_some((right, k.panels[right as usize]));
            let path = if letter(key) {
                key.label.clone()
            } else {
                String::new()
            };
            Stroke {
                keys,
                origin,
                width,
                height,
                x,
                y,
                start: now_ms,
                path,
                steps: (0, 0),
                moved: false,
                handled: false,
                selection_contact: false,
                secondary_contacts: Vec::new(),
                space_gesture: k.space_gesture,
                mode: k.mode,
                glide_pad: k.glide_pad,
                panel,
            }
        });
    }

    /// A second finger affects only the current Space stroke, never modifier locks.
    pub fn set_selection_contact(&mut self, active: bool) {
        if let Some(s) = self.0.as_mut() {
            let key = &s.keys[s.origin];
            if !key.suggestion && key.label == "Space" {
                s.selection_contact = active || !s.secondary_contacts.is_empty();
                s.handled |= s.selection_contact;
            }
        }
    }

    /// Track a secondary touch contact during an active Spacebar stroke without
    /// aborting the primary stroke, enabling continuous Shift+Arrow selection.
    pub fn secondary_down(&mut self, id: u64) -> bool {
        if let Some(s) = self.0.as_mut() {
            let key = &s.keys[s.origin];
            if !key.suggestion && key.label == "Space" {
                if !s.secondary_contacts.contains(&id) {
                    s.secondary_contacts.push(id);
                }
                s.selection_contact = true;
                s.handled = true;
                return true;
            }
        }
        false
    }

    pub fn secondary_up(&mut self, id: u64) -> bool {
        if let Some(s) = self.0.as_mut() {
            let before = s.secondary_contacts.len();
            s.secondary_contacts.retain(|&c| c != id);
            if s.secondary_contacts.len() != before {
                s.selection_contact = !s.secondary_contacts.is_empty();
                return true;
            }
        }
        false
    }

    pub fn cancel(&mut self, k: &mut Keyboard) {
        if let Some((right, original)) = self.0.take().and_then(|s| s.panel) {
            k.panels[right as usize] = original;
        }
        self.1.clear();
        k.reset_input();
    }

    /// Multi-touch down with 4-slot alphabetic rollover, 4px outer viewport edge
    /// rejection, and Spacebar 2nd-finger selection preservation.
    #[allow(clippy::too_many_arguments)]
    pub fn touch_down(
        &mut self,
        id: u64,
        k: &mut Keyboard,
        width: f32,
        height: f32,
        x: f32,
        y: f32,
        now_ms: u64,
        prior: Option<super::touch::PriorFn<'_>>,
    ) -> Vec<Action> {
        if !x.is_finite()
            || !y.is_finite()
            || x <= EDGE_MARGIN
            || x >= width - EDGE_MARGIN
            || y <= EDGE_MARGIN
            || y >= height - EDGE_MARGIN
        {
            return vec![];
        }
        // Preserve Spacebar 2nd-finger selection without aborting the primary stroke.
        if self.secondary_down(id) {
            return vec![];
        }
        if self.1.iter().any(|s| s.id == id) {
            return vec![];
        }
        let keys = k.keys(width, height);
        let Some(idx) = k.resolve_tap(&keys, width, height, x, y, prior) else {
            return vec![];
        };
        let key = keys[idx].clone();
        // Non-alphabetic / gesture keys use the single-stroke gesture path when idle.
        if !super::touch::trainable(&key) {
            if self.0.is_none() && self.1.is_empty() {
                self.down(k, width, height, x, y, now_ms);
            }
            return vec![];
        }
        // Fast 4-slot two-thumb rollover: if another alphabetic slot is still held,
        // commit any uncommitted earlier slot(s) in press order before tracking this tap.
        let mut out = Vec::new();
        for slot in &mut self.1 {
            if !slot.committed {
                slot.committed = true;
                k.learn(&slot.key, slot.width, slot.height, slot.x, slot.y);
                out.extend(k.tap(&slot.key.label));
            }
        }
        if self.1.len() >= MAX_ROLLOVER_SLOTS {
            self.1.remove(0);
        }
        self.1.push(RolloverSlot {
            id,
            key,
            width,
            height,
            x,
            y,
            committed: false,
        });
        out
    }

    /// Multi-touch up paired with `touch_down`. Commits the slot if not already
    /// committed during rollover, or lifts a Spacebar secondary contact.
    pub fn touch_up(
        &mut self,
        id: u64,
        k: &mut Keyboard,
        x: f32,
        y: f32,
        now_ms: u64,
    ) -> Vec<Action> {
        if self.secondary_up(id) {
            return vec![];
        }
        if let Some(pos) = self.1.iter().position(|s| s.id == id) {
            let slot = self.1.remove(pos);
            if slot.committed {
                return vec![];
            }
            k.learn(&slot.key, slot.width, slot.height, slot.x, slot.y);
            return k.tap(&slot.key.label);
        }
        self.up(k, x, y, now_ms)
    }

    pub fn move_to(&mut self, k: &mut Keyboard, x: f32, y: f32, now_ms: u64) -> Vec<Action> {
        if !x.is_finite() || !y.is_finite() {
            self.cancel(k);
            return vec![];
        }
        let Some(s) = self.0.as_mut() else {
            return vec![];
        };
        if s.mode != k.mode || s.glide_pad != k.glide_pad || s.space_gesture != k.space_gesture {
            self.cancel(k);
            return vec![];
        }
        let (dx, dy) = (x - s.x, y - s.y);
        s.moved |= dx.abs().max(dy.abs()) >= SLOP;
        let key = &s.keys[s.origin];
        if key.suggestion {
            return vec![];
        }
        if let Some((right, p)) = s.panel {
            if s.moved {
                k.set_panel(right, p.x + dx / s.width, p.y + dy / s.height, p.w, p.h);
                s.handled = true;
            }
            return vec![];
        }
        match key.label.as_str() {
            "Space" => {
                // Non-cursor modes wait for release so a reversed or canceled stroke is inert.
                if s.space_gesture != SpaceGesture::Cursor {
                    return vec![];
                }
                if now_ms.saturating_sub(s.start) >= HOLD_MS {
                    k.hold("Space", true);
                    s.handled = true;
                }
                let steps = ((dx / 16.) as i32, (dy / 22.) as i32);
                if steps != s.steps {
                    let delta = (
                        steps.0.saturating_sub(s.steps.0),
                        steps.1.saturating_sub(s.steps.1),
                    );
                    s.steps = steps;
                    s.handled = true;
                    return k.space_drag(delta.0, delta.1, s.selection_contact);
                }
            }
            "Backspace" => {
                let n = ((-dx / 32.) as usize).min(128);
                if n != k.preview {
                    s.handled = true;
                    return k.delete_drag(n);
                }
            }
            _ if !s.path.is_empty() && s.moved => {
                if let Some(i) = k.locate(&s.keys, s.width, s.height, x, y) {
                    let to = &s.keys[i];
                    if letter(to) && !s.path.ends_with(&to.label) && s.path.len() < 256 {
                        s.path.push_str(&to.label);
                    }
                }
            }
            _ => {}
        }
        vec![]
    }

    pub fn up(&mut self, k: &mut Keyboard, x: f32, y: f32, now_ms: u64) -> Vec<Action> {
        let mut actions = self.move_to(k, x, y, now_ms);
        let Some(s) = self.0.take() else {
            return actions;
        };
        let key = &s.keys[s.origin];
        let end = k.locate(&s.keys, s.width, s.height, x, y);
        if !key.suggestion && key.label == "Space" && s.space_gesture != SpaceGesture::Cursor {
            if s.handled {
                return vec![];
            }
            let dx = (x - s.x).abs();
            if s.space_gesture == SpaceGesture::Language
                && dx >= LANGUAGE_SWIPE
                && dx > 1.5 * (y - s.y).abs()
            {
                return vec![Action::SwitchLanguage];
            }
            if s.moved || now_ms.saturating_sub(s.start) >= HOLD_MS {
                return vec![];
            }
        }
        if s.handled {
            if key.label == "Backspace" {
                actions.extend(k.finish_delete(false));
            }
            if key.label == "Space" {
                k.hold("Space", false);
            }
            return actions;
        }
        if !key.suggestion {
            if s.moved
                && (MODS.contains(&key.label.as_str()) || key.label == "123")
                && end != Some(s.origin)
            {
                if let Some(target) = end.map(|i| &s.keys[i]).filter(|target| !target.suggestion) {
                    return k.drag_to(&key.label, &target.label);
                }
                return vec![];
            }
            if s.path.len() > 1 {
                return vec![Action::Glide(s.path)];
            }
            let up = s.y - y;
            if up >= FLICK && up > 1.5 * (x - s.x).abs() {
                if k.flick_enabled {
                    if let Some(a) = k.custom_output(key, false) {
                        return vec![a];
                    }
                }
                let result = k.flick_up(&key.label);
                if !result.is_empty() {
                    return result;
                }
            }
            if !s.moved && now_ms.saturating_sub(s.start) >= HOLD_MS {
                if let Some(a) = k.custom_output(key, true) {
                    return vec![a];
                }
                let result = k.long_press(&key.label);
                if !result.is_empty() {
                    return result;
                }
            }
        }
        if end == Some(s.origin) {
            if !s.moved {
                k.learn(key, s.width, s.height, s.x, s.y);
            }
            k.activate(key)
        } else {
            vec![]
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use Action::*;

    fn xy(kb: &Keyboard, name: &str) -> (f32, f32) {
        let key = kb
            .keys(1000., 500.)
            .into_iter()
            .find(|p| p.label == name)
            .unwrap();
        (key.x + key.width / 2., key.y + key.height / 2.)
    }
    fn start(kb: &Keyboard, key: &str) -> (Pointer, f32, f32) {
        let mut p = Pointer::default();
        let (x, y) = xy(kb, key);
        p.down(kb, 1000., 500., x, y, 100);
        (p, x, y)
    }

    #[test]
    fn tap_flick_and_long_press_are_exclusive() {
        let mut k = Keyboard::default();
        let (mut p, x, y) = start(&k, "a");
        assert_eq!(p.up(&mut k, x + 3., y - 2., 145), [Text("a".into())]);
        assert!(p.up(&mut k, x, y, 147).is_empty());
        let (mut p, x, y) = start(&k, "q");
        assert_eq!(p.up(&mut k, x, y - 25., 190), [Text("1".into())]);
        let (mut p, x, y) = start(&k, "w");
        assert_eq!(p.up(&mut k, x, y, 600), [Text("2".into())]);
        let (mut p, x, y) = start(&k, "Mode");
        assert_eq!(p.up(&mut k, x, y, 951), [ShowLayouts]);
    }

    #[test]
    fn glide_distinguishes_flick_and_collapses_jitter() {
        let mut k = Keyboard::default();
        let (mut p, _, _) = start(&k, "s");
        for label in ["s", "w", "w", "i", "p"] {
            let (x, y) = xy(&k, label);
            assert!(p.move_to(&mut k, x, y, 175).is_empty());
        }
        let (x, y) = xy(&k, "e");
        assert_eq!(p.up(&mut k, x, y, 840), [Glide("swipe".into())]);
        let (mut p, _, _) = start(&k, "a");
        let (x, y) = xy(&k, "q");
        assert_eq!(p.up(&mut k, x, y, 270), [Glide("aq".into())]);
    }

    #[test]
    fn space_moves_are_incremental_and_dragged_chord_is_transient() {
        let mut k = Keyboard::default();
        let (mut p, x, y) = start(&k, "Space");
        assert_eq!(p.move_to(&mut k, x - 18., y, 165), [Key("Left".into())]);
        assert!(p.up(&mut k, x - 18., y, 180).is_empty());
        let (mut p, x, y) = start(&k, "Space");
        p.move_to(&mut k, x, y, 630);
        assert!(k.trackpad);
        assert_eq!(p.up(&mut k, x, y + 24., 700), [Key("Down".into())]);
        assert!(!k.trackpad);
        let (mut p, _, _) = start(&k, "Ctrl");
        let (x, y) = xy(&k, "p");
        assert_eq!(
            p.up(&mut k, x, y, 410),
            [Chord(vec!["Ctrl".into(), "p".into()])]
        );
        assert!(!k.active("Ctrl"));
    }

    #[test]
    fn delete_reversal_and_focus_cancellation_never_submit() {
        let mut k = Keyboard::default();
        let (mut p, x, y) = start(&k, "Backspace");
        assert_eq!(p.move_to(&mut k, x - 65., y, 130), [PreviewDelete(2)]);
        assert_eq!(p.move_to(&mut k, x - 33., y, 140), [PreviewDelete(1)]);
        assert_eq!(p.up(&mut k, x - 33., y, 150), [DeleteWords(1)]);
        let (mut p, x, y) = start(&k, "Backspace");
        p.move_to(&mut k, x - 40., y, 150);
        p.move_to(&mut k, x, y, 160);
        assert!(p.up(&mut k, x, y, 170).is_empty());
        let (mut p, x, y) = start(&k, "Backspace");
        k.tap("Shift");
        p.move_to(&mut k, x - 55., y, 130);
        p.cancel(&mut k);
        assert!(p.up(&mut k, x, y, 180).is_empty());
        assert!(k.finish_delete(false).is_empty());
        assert!(!k.active("Shift"));
    }

    #[test]
    fn split_drag_is_local_clamped_and_reversible_on_cancel() {
        let mut k = Keyboard {
            mode: LayoutMode::Split,
            ..Keyboard::default()
        };
        let keys = k.keys(1000., 500.);
        assert_eq!(keys.iter().filter(|key| key.label == "Mode").count(), 2);
        let [left, right] = k.panels;
        let (mut p, x, y) = start(&k, "Mode");
        p.move_to(&mut k, x - 100., y - 700., 300);
        assert_eq!(k.panels[0].y, 0.);
        assert_eq!(k.panels[0].x, 0.);
        assert_eq!(k.panels[1].y, right.y);
        p.cancel(&mut k);
        assert_eq!(k.panels[0].y, left.y);
        let (mut p, x, y) = start(&k, "Mode");
        assert!(p.up(&mut k, x, y - 80., 300).is_empty());
        assert!(k.panels[0].y < left.y);
    }

    #[test]
    fn no_input_when_pointer_lost_or_outside() {
        let mut k = Keyboard::default();
        let (mut p, x, y) = start(&k, "Enter");
        assert!(p.up(&mut k, x, y - 220., 200).is_empty());
        let (mut p, x, _) = start(&k, "Enter");
        assert!(p.up(&mut k, x, f32::NAN, 240).is_empty());
        p.down(&k, 1000., 500., -10., -30., 300);
        assert!(p.up(&mut k, x, y, 350).is_empty());
    }

    #[test]
    fn secondary_touch_on_spacebar_selects_continuously_without_aborting_stroke() {
        let mut k = Keyboard::default();
        let (mut p, x, y) = start(&k, "Space");
        // Enter Spacebar trackpad mode
        assert_eq!(p.move_to(&mut k, x + 16., y, 560), [Key("Right".into())]);
        // 2nd finger down activates Shift+Arrow selection without aborting primary stroke
        assert!(p.secondary_down(2));
        assert_eq!(
            p.move_to(&mut k, x + 32., y, 580),
            [Chord(vec!["Shift".into(), "Right".into()])]
        );
        assert_eq!(
            p.move_to(&mut k, x + 48., y, 600),
            [Chord(vec!["Shift".into(), "Right".into()])]
        );
        // Lifting 2nd finger returns to plain cursor movement on the same Spacebar stroke
        assert!(p.secondary_up(2));
        assert_eq!(p.move_to(&mut k, x + 64., y, 620), [Key("Right".into())]);
        // Releasing primary Spacebar does not emit a stray Space tap
        assert!(p.up(&mut k, x + 64., y, 640).is_empty());
        assert!(!k.active("Shift"));
    }
}

#[test]
fn custom_layout_controls_hit_testing_and_text() {
    use crate::settings::LayoutKey;
    let mut k = Keyboard::default();
    k.set_custom_layout(&[
        LayoutKey {
            tap: "각".into(),
            flick: "!".into(),
            hold: "::".into(),
            width: 96,
            ..Default::default()
        },
        LayoutKey {
            tap: "나".into(),
            width: 48,
            ..Default::default()
        },
        LayoutKey {
            tap: "?".into(),
            layer: "symbols".into(),
            ..Default::default()
        },
    ]);
    let keys = k.keys(800., 500.);
    let a = keys.iter().find(|p| p.label == "각").unwrap();
    let b = keys.iter().find(|p| p.label == "나").unwrap();
    assert!(a.width > b.width * 1.9);
    let x = a.x + a.width / 2.;
    let y = a.y + a.height / 2.;
    let mut pointer = Pointer::default();
    for (dy, t, result) in [(0., 150, "각"), (-25., 210, "!"), (0., 640, "::")] {
        pointer.down(&k, 800., 500., x, y, 100);
        assert_eq!(
            pointer.up(&mut k, x, y + dy, t),
            [Action::Text(result.into())]
        );
    }
    k.tap("123");
    assert!(k.keys(800., 500.).iter().any(|p| p.label == "?"));
    k.set_custom_layout(&[]);
    assert!(k.keys(800., 500.).iter().any(|p| p.label == "q"));
}

#[test]
fn two_finger_selection_is_temporary_sticky_selection_is_independent() {
    let mut k = Keyboard::default();
    let key = k
        .keys(1000., 500.)
        .into_iter()
        .find(|p| p.label == "Space")
        .unwrap();
    let x = key.x + key.width / 2.;
    let y = key.y + key.height / 2.;
    let mut p = Pointer::default();
    p.down(&k, 1000., 500., x, y, 100);
    p.set_selection_contact(true);
    assert_eq!(
        p.move_to(&mut k, x - 16., y, 150),
        [Action::Chord(vec!["Shift".into(), "Left".into()])]
    );
    p.set_selection_contact(false);
    assert_eq!(
        p.move_to(&mut k, x - 32., y, 160),
        [Action::Key("Left".into())]
    );
    assert!(p.up(&mut k, x - 32., y, 175).is_empty());
    p.down(&k, 1000., 500., x, y, 300);
    p.set_selection_contact(true);
    p.set_selection_contact(false);
    assert!(p.up(&mut k, x, y, 430).is_empty());
    k.tap("Select");
    p.down(&k, 1000., 500., x, y, 500);
    p.set_selection_contact(false);
    assert_eq!(
        p.move_to(&mut k, x - 16., y, 580),
        [Action::Chord(vec!["Shift".into(), "Left".into()])]
    );
    k.mode = LayoutMode::Floating;
    assert!(p.up(&mut k, x - 32., y, 680).is_empty());
    assert!(!k.selecting);
    p.down(&k, 1000., 500., x, y, 900);
    p.cancel(&mut k);
    assert!(p.up(&mut k, x, y, 950).is_empty());
}

#[test]
fn space_modes_do_not_fire_before_release_or_after_cancel() {
    let mut k = Keyboard::default();
    let key = k
        .keys(1000., 500.)
        .into_iter()
        .find(|p| p.label == "Space")
        .unwrap();
    let x = key.x + key.width / 2.;
    let y = key.y + key.height / 2.;
    let mut p = Pointer::default();
    k.configure_gestures(&[("space".into(), "language".into())].into());
    p.down(&k, 1000., 500., x, y, 100);
    for delta in [16., 38., -64.] {
        assert!(p.move_to(&mut k, x + delta, y, 150).is_empty());
    }
    assert_eq!(p.up(&mut k, x - 64., y, 200), [Action::SwitchLanguage]);
    assert!(p.up(&mut k, x - 64., y, 210).is_empty());
    for (dx, dy) in [(22., 0.), (40., 55.), (0., -80.)] {
        p.down(&k, 1000., 500., x, y, 100);
        assert!(p.up(&mut k, x + dx, y + dy, 150).is_empty());
    }
    p.down(&k, 1000., 500., x, y, 100);
    p.move_to(&mut k, x + 90., y, 150);
    p.cancel(&mut k);
    assert!(p.up(&mut k, x + 90., y, 180).is_empty());
    p.down(&k, 1000., 500., x, y, 100);
    k.configure_gestures(&[("space".into(), "cursor".into())].into());
    assert!(p.up(&mut k, x + 90., y, 180).is_empty());
}

#[test]
fn disabled_space_does_not_select_or_start_trackpad_and_still_taps() {
    let mut k = Keyboard::default();
    k.configure_gestures(&[("space".into(), "disabled".into())].into());
    k.selecting = true;
    let key = k
        .keys(1000., 500.)
        .into_iter()
        .find(|p| p.label == "Space")
        .unwrap();
    let x = key.x + key.width / 2.;
    let y = key.y + key.height / 2.;
    let mut p = Pointer::default();
    p.down(&k, 1000., 500., x, y, 100);
    p.set_selection_contact(true);
    assert!(p.move_to(&mut k, x + 80., y, 650).is_empty());
    assert!(!k.trackpad);
    assert!(p.up(&mut k, x + 80., y, 670).is_empty());
    p.down(&k, 1000., 500., x, y, 700);
    assert_eq!(p.up(&mut k, x, y, 800), [Action::Text(" ".into())]);
    k.configure_gestures(&[("space".into(), "unknown".into())].into());
    assert_eq!(k.space_gesture, SpaceGesture::Cursor);
}
