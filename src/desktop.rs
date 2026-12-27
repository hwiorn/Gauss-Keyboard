//! GPUI surfaces for an active Wayland IME, isolated preview and settings.
mod dictation;
mod prefs;
mod tools;
use crate::{
    backend::Backend,
    keyboard::{Action as KeyAction, Keyboard, LayoutMode, Pointer},
    runtime::{Edit, Session},
    settings::Settings,
};
use gpui::{layer_shell::*, prelude::*, *};
use std::{
    cell::RefCell,
    rc::Rc,
    time::{Duration, Instant},
};

fn display(wayland: bool, x11: bool, normal: bool) -> Result<(), String> {
    if wayland || normal && x11 {
        Ok(())
    } else {
        Err("Gauss needs a Wayland session for the keyboard or a desktop display for settings/preview.".into())
    }
}
fn current(active: bool, start: u64, now: u64) -> bool {
    active && start == now
}

fn options(normal: bool) -> WindowOptions {
    let bounds = Bounds {
        origin: point(px(20.), px(20.)),
        size: size(px(920.), px(if normal { 520. } else { 340. })),
    };
    let mut opts = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(bounds)),
        app_id: Some("gauss-keyboard".into()),
        focus: normal,
        ..Default::default()
    };
    if !normal {
        opts.titlebar = None;
        opts.kind = WindowKind::LayerShell(LayerShellOptions {
            namespace: "gauss-keyboard".into(),
            anchor: layer_shell::Anchor::BOTTOM
                | layer_shell::Anchor::LEFT
                | layer_shell::Anchor::RIGHT,
            keyboard_interactivity: KeyboardInteractivity::None,
            exclusive_zone: Some(px(340.)),
            ..Default::default()
        });
    }
    opts
}
pub fn run(settings: bool) -> Result<(), String> {
    launch(settings, false)
}
pub fn preview() -> Result<(), String> {
    launch(false, true)
}
fn launch(settings: bool, preview: bool) -> Result<(), String> {
    let normal = settings || preview;
    let present = |var: &str| std::env::var_os(var).is_some_and(|s| !s.is_empty());
    display(present("WAYLAND_DISPLAY"), present("DISPLAY"), normal)?;
    let config = if preview {
        Settings::default()
    } else {
        Settings::load().map_err(|e| format!("Cannot load settings ({:?})", e.kind()))?
    };
    let backend = if normal {
        None
    } else {
        Some(Backend::connect()?)
    };
    let error = Rc::new(RefCell::new(None));
    let err = error.clone();
    gpui_platform::application().run(move |cx: &mut App| {
        cx.on_window_closed(|cx, _| {
            if cx.windows().is_empty() {
                cx.quit();
            }
        })
        .detach();
        let opened = cx.open_window(options(normal), move |_, cx| {
            cx.new(move |cx| Desktop::new(settings, preview, config, backend, cx))
        });
        cx.spawn(async move |cx| {
            if let Err(e) = opened.await {
                err.replace(Some(e.to_string()));
                cx.update(|cx| cx.quit());
            }
        })
        .detach();
    });
    let outcome = error.take();
    outcome.map_or(Ok(()), Err)
}

struct Desktop {
    config: Settings,
    session: Session,
    keyboard: Keyboard,
    backend: Option<Backend>,
    generation: u64,
    settings: bool,
    preview: bool,
    menu: bool,
    picker: bool,
    voice: dictation::Dictation,
    status: String,
    sample: String,
    pending: String,
    prefs: prefs::Prefs,
    tools: tools::Tools,
    pointer: Pointer,
    down: Option<(Instant, u64)>,
}
impl Desktop {
    fn new(
        settings: bool,
        preview: bool,
        config: Settings,
        backend: Option<Backend>,
        cx: &mut Context<Self>,
    ) -> Self {
        let mut session = Session::new(config.clone());
        if preview {
            session.focus(1, "preview", "", false);
        }
        let mut ui = Self {
            session,
            config,
            keyboard: Keyboard::default(),
            backend,
            generation: 0,
            settings,
            preview,
            menu: false,
            picker: false,
            voice: Default::default(),
            status: String::new(),
            sample: String::new(),
            pending: String::new(),
            prefs: Default::default(),
            tools: Default::default(),
            pointer: Default::default(),
            down: None,
        };
        ui.apply();
        if ui.backend.is_some() {
            if let Err(e) = ui.session.monitor_desktop() {
                ui.status = e;
            }
            if let Err(e) = ui.session.enable_personal() {
                ui.status = e;
            }
        }
        if ui.backend.is_some() {
            cx.spawn(async move |this, cx| loop {
                cx.background_executor()
                    .timer(Duration::from_millis(30))
                    .await;
                if this
                    .update(cx, |s, cx| {
                        match s.poll() {
                            Ok(true) => cx.notify(),
                            Ok(false) => {}
                            Err(e) => {
                                s.voice.clear();
                                s.tools.close(true);
                                s.session.blur();
                                s.backend = None;
                                s.status = e;
                                cx.notify();
                            }
                        }
                        if s.update_provider() {
                            cx.notify();
                        }
                        if s.update_voice() {
                            cx.notify();
                        }
                        s.backend.is_some()
                    })
                    .ok()
                    != Some(true)
                {
                    break;
                }
            })
            .detach();
        }
        ui
    }
    fn apply(&mut self) {
        self.session.replace_settings(self.config.clone());
        if !self.config.clipboard_enabled {
            self.tools.close(true);
        }
        if !self.config.voice_enabled {
            self.voice.clear();
        }
        self.keyboard.configure_gestures(&self.config.gestures);
        self.keyboard.show_functions = self.config.show_functions;
        self.keyboard.show_suggestions = self.config.show_suggestions && !self.session.restricted();
        self.sync_layout();
    }
    fn sync_layout(&mut self) {
        self.cancel();
        let profile = self.session.profile();
        self.keyboard.function_keys = if profile.functions.is_empty() {
            Keyboard::default().function_keys
        } else {
            profile.functions.clone()
        };
        let edited = self
            .config
            .layouts
            .get(&profile.layout)
            .map(Vec::as_slice)
            .unwrap_or_default();
        self.keyboard.set_custom_layout(edited);
    }
    fn cancel(&mut self) {
        self.pointer.cancel(&mut self.keyboard);
        self.down = None;
    }
    fn poll(&mut self) -> Result<bool, String> {
        let Some(b) = &mut self.backend else {
            return Ok(false);
        };
        b.poll()?;
        if !self.session.sync_desktop(b) {
            return Ok(false);
        }
        self.generation = b.generation();
        self.tools.close(self.session.locked());
        if self.session.locked() {
            self.voice.clear();
        }
        self.keyboard.suggestions.clear();
        self.pending.clear();
        self.status.clear();
        self.menu = false;
        self.picker = false;
        self.keyboard.show_suggestions = self.config.show_suggestions && !self.session.restricted();
        self.sync_layout();
        Ok(true)
    }
    fn edit(&mut self, e: Edit) -> Result<(), String> {
        if let Some(b) = &mut self.backend {
            if !e.commit.is_empty() {
                b.commit(&e.commit)?;
            }
            if e.backspace {
                b.key(14)?;
            }
            if !e.preedit.is_empty() || !self.pending.is_empty() {
                b.preedit(&e.preedit)?;
            }
        } else if self.preview {
            if e.backspace {
                self.sample.pop();
            }
            self.sample.push_str(&e.commit);
        } else {
            return Err("No active input method".into());
        }
        self.pending = e.preedit;
        self.keyboard.suggestions = if self.pending.is_empty() || !self.keyboard.show_suggestions {
            vec![]
        } else {
            self.session.suggest(&self.pending)
        };
        Ok(())
    }
    fn send(&mut self, a: KeyAction) -> Result<(), String> {
        use KeyAction::*;
        if matches!(a, ShowLanguages) {
            self.picker = !self.picker;
            return Ok(());
        }
        if matches!(a, ShowLayouts) {
            self.menu = !self.menu;
            return Ok(());
        }
        if !self.session.active() {
            return Err("Waiting for a focused text field".into());
        }
        self.status = self.session.dispatch(
            a,
            self.backend.as_mut(),
            &mut self.sample,
            &mut self.pending,
        )?;
        self.keyboard.suggestions = self.session.candidates();
        Ok(())
    }
}
fn cap_label(raw: &str, korean: bool, shift: bool) -> String {
    let alias = match raw {
        "Lang" => {
            if korean {
                "한"
            } else {
                "EN"
            }
        }
        "Mode" => "Layout",
        "Backspace" => "⌫",
        _ => raw,
    };
    if raw.len() != 1 || !raw.as_bytes()[0].is_ascii_lowercase() {
        return alias.into();
    }
    if korean {
        let labels = if shift {
            "ㅃㅉㄸㄲㅆㅛㅕㅑㅒㅖㅁㄴㅇㄹㅎㅗㅓㅏㅣㅋㅌㅊㅍㅠㅜㅡ"
        } else {
            "ㅂㅈㄷㄱㅅㅛㅕㅑㅐㅔㅁㄴㅇㄹㅎㅗㅓㅏㅣㅋㅌㅊㅍㅠㅜㅡ"
        };
        if let Some(c) = "qwertyuiopasdfghjklzxcvbnm"
            .find(raw)
            .and_then(|i| labels.chars().nth(i))
        {
            return c.to_string();
        }
    }
    if shift {
        alias.to_uppercase()
    } else {
        alias.into()
    }
}

fn keycap(id: usize, title: String, selected: bool, dark: bool, accent: u32) -> Stateful<Div> {
    div()
        .id(id)
        .flex()
        .items_center()
        .justify_center()
        .cursor_pointer()
        .rounded_md()
        .bg(rgb(if selected {
            accent
        } else if dark {
            0x1a2a52
        } else {
            0xffffff
        }))
        .text_color(rgb(if selected || dark { 0xffffff } else { 0x1a1a1a }))
        .border_1()
        .border_color(rgb(if selected {
            accent
        } else if dark {
            0x1a2a52
        } else {
            0xe5e3df
        }))
        .hover(|d| {
            d.bg(rgb(if dark { 0x4534b3 } else { 0xe6e0f5 }))
                .text_color(if dark { rgb(0xffffff) } else { rgb(0x1a1a1a) })
        })
        .active(|d| d.bg(rgb(0x4534b3)).text_color(white()))
        .child(title)
}

impl Render for Desktop {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let dark = self.config.theme.dark.unwrap_or(matches!(
            window.appearance(),
            WindowAppearance::Dark | WindowAppearance::VibrantDark
        ));
        let accent = u32::from_str_radix(self.config.theme.accent.trim_start_matches('#'), 16)
            .unwrap_or(0x5645d4);
        let size = window.viewport_size();
        let mut root = div()
            .size_full()
            .flex()
            .flex_col()
            .p(px(8.))
            .gap(px(8.))
            .bg(rgb(if dark { 0x0a1530 } else { 0xf0eeec }))
            .text_color(rgb(if dark { 0xffffff } else { 0x1a1a1a }));
        let lang = self.session.language().to_uppercase();
        let caption = if self.settings {
            "Gauss   /   Settings".to_owned()
        } else if self.preview {
            format!("Preview  ·  {lang}    {}{}", self.sample, self.pending)
        } else if !self.session.active() {
            "Gauss   /   Waiting for text input".into()
        } else {
            format!("Gauss   /   {lang}")
        };
        let mut bar = div()
            .h(px(44.))
            .flex_shrink_0()
            .w_full()
            .flex()
            .items_center()
            .gap_2()
            .child(
                div()
                    .flex_1()
                    .overflow_hidden()
                    .child(if self.status.is_empty() {
                        caption
                    } else {
                        self.status.clone()
                    }),
            );
        if (self.backend.is_some() || self.preview) && self.config.voice_enabled && !self.settings {
            let title = self.voice.stage().unwrap_or("Mic");
            bar = bar.child(
                keycap(
                    1100,
                    title.to_owned(),
                    self.voice.busy(),
                    dark,
                    if self.voice.busy() { 0x793400 } else { accent },
                )
                .debug_selector(|| "voice-button".into())
                .h_full()
                .px_3()
                .on_click(cx.listener(|s, _, _, cx| {
                    if let Err(e) = s.microphone() {
                        s.status = e;
                    }
                    cx.notify();
                })),
            );
            if self.voice.busy() || self.voice.has_recovery() {
                bar = bar.child(
                    keycap(1101, "Cancel".into(), false, dark, accent)
                        .h_full()
                        .px_3()
                        .on_click(cx.listener(|s, _, _, cx| {
                            s.voice.clear();
                            s.status.clear();
                            cx.notify();
                        })),
                );
            }
            if self.voice.has_recovery() && !self.voice.busy() {
                bar = bar.child(
                    keycap(1102, "Recover".into(), false, dark, accent)
                        .h_full()
                        .px_3()
                        .on_click(cx.listener(|s, _, _, cx| {
                            if let Err(e) = s.recover_voice() {
                                s.status = e;
                            }
                            cx.notify();
                        })),
                );
            }
        }
        if self.backend.is_some() && !self.settings && !self.voice.busy() {
            bar = bar.child(
                keycap(
                    1103,
                    if self.session.visible() {
                        "Hide"
                    } else {
                        "Show"
                    }
                    .into(),
                    false,
                    dark,
                    accent,
                )
                .h_full()
                .px_3()
                .on_click(cx.listener(|s, _, _, cx| {
                    if s.session.visible() {
                        s.session.hide();
                        s.cancel();
                    } else {
                        s.session.show();
                    }
                    cx.notify();
                })),
            );
        }
        if !self.settings && !self.voice.busy() && (self.preview || self.session.visible()) {
            bar = bar.child(
                keycap(
                    5000,
                    if self.tools.open { "Keys" } else { "Tools" }.into(),
                    self.tools.open,
                    dark,
                    accent,
                )
                .debug_selector(|| "gauss-tools".into())
                .px_3()
                .h_full()
                .on_click(cx.listener(|s, _, _, cx| {
                    s.cancel();
                    s.menu = false;
                    s.picker = false;
                    s.status.clear();
                    if s.tools.open {
                        s.tools.close(false);
                    } else {
                        s.tools.open = true;
                    }
                    cx.notify();
                })),
            );
        }
        if self.preview {
            bar = bar.child(
                keycap(1000, "Clear".into(), false, dark, accent)
                    .px_3()
                    .h_full()
                    .on_click(cx.listener(|s, _, _, cx| {
                        s.sample.clear();
                        s.pending.clear();
                        s.session.commit();
                        s.keyboard.suggestions.clear();
                        cx.notify();
                    })),
            );
        }
        if self.backend.is_some() || self.preview {
            bar = bar.child(
                keycap(
                    1001,
                    if self.settings {
                        "Keyboard"
                    } else {
                        "Settings"
                    }
                    .into(),
                    false,
                    dark,
                    accent,
                )
                .px_3()
                .h_full()
                .on_click(cx.listener(|s, _, _, cx| {
                    s.cancel();
                    s.tools.close(false);
                    s.settings = !s.settings;
                    s.status.clear();
                    cx.notify();
                })),
            );
        }
        bar = bar.child(
            keycap(1002, "Close".into(), false, dark, accent)
                .px_3()
                .h_full()
                .on_click(|_, _, cx| cx.quit()),
        );
        root = root.child(bar);
        if self.settings {
            return root.child(self.preferences(dark, accent, cx));
        }
        if self.backend.is_some() && !self.session.visible() {
            return root;
        }
        if self.tools.open {
            return root.child(self.tools_panel(dark, accent, cx));
        }
        if self.picker {
            let mut choices = div().flex().flex_wrap().gap_2();
            for (i, code) in self.config.languages.iter().enumerate() {
                let name = code.clone();
                choices = choices.child(
                    keycap(
                        1200 + i,
                        code.to_uppercase(),
                        self.session.language() == code,
                        dark,
                        accent,
                    )
                    .h(px(48.))
                    .px_4()
                    .on_click(cx.listener(move |s, _, _, cx| {
                        let result = s
                            .poll()
                            .and_then(|changed| {
                                if changed {
                                    Err("Input target changed".into())
                                } else {
                                    s.session.set_language(&name)
                                }
                            })
                            .and_then(|edit| s.edit(edit));
                        if let Err(e) = result {
                            s.status = e;
                        }
                        s.picker = false;
                        cx.notify();
                    })),
                );
            }
            return root.child(choices);
        }
        if self.menu {
            let mut modes = div().flex().flex_wrap().gap_2();
            for (i, (name, mode)) in [
                ("Docked", LayoutMode::Docked),
                ("Split", LayoutMode::Split),
                ("Float", LayoutMode::Floating),
                ("Left", LayoutMode::LeftHand),
                ("Right", LayoutMode::RightHand),
            ]
            .into_iter()
            .enumerate()
            {
                modes = modes.child(
                    keycap(i, name.into(), self.keyboard.mode == mode, dark, accent)
                        .debug_selector(|| format!("layout-{name}"))
                        .px_4()
                        .h(px(48.))
                        .on_click(cx.listener(move |s, _, _, cx| {
                            s.keyboard.mode = mode;
                            s.keyboard.glide_pad = false;
                            s.menu = false;
                            cx.notify();
                        })),
                );
            }
            return root.child(modes);
        }
        let mut surface = div()
            .w_full()
            .flex_1()
            .relative()
            .text_size(px(f32::from(self.config.theme.font_size)));
        let w = f32::from(size.width) - 16.;
        let h = f32::from(size.height) - 68.;
        for (i, key) in self.keyboard.keys(w, h).into_iter().enumerate() {
            let label = if key.suggestion {
                key.label.clone()
            } else {
                let shift = self.keyboard.active("Shift");
                let layout = crate::layouts::Layout::parse(&self.session.profile().layout);
                let mapped = if self.session.is_korean() && key.label.len() == 1 {
                    let c = key.label.as_bytes()[0] as char;
                    layout.and_then(|l| l.key_label(if shift { c.to_ascii_uppercase() } else { c }))
                } else {
                    None
                };
                mapped
                    .map(|c| c.to_string())
                    .unwrap_or_else(|| cap_label(&key.label, self.session.is_korean(), shift))
            };
            let cap = keycap(i, label, self.keyboard.active(&key.label), dark, accent)
                .absolute()
                .debug_selector(|| format!("gauss-{}", key.label))
                .overflow_hidden()
                .rounded(px(f32::from(self.config.theme.radius)))
                .left(px(key.x + 2.))
                .top(px(key.y + 2.))
                .w(px((key.width - 4.).max(1.)))
                .h(px((key.height - 4.).max(1.)));
            surface = surface.child(cap);
        }
        surface = surface
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |s, e: &MouseDownEvent, _, cx| {
                    if let Err(msg) = s.poll() {
                        s.status = msg;
                        s.cancel();
                        cx.notify();
                        return;
                    }
                    if !s.session.active() {
                        return;
                    }
                    s.status.clear();
                    s.down = Some((Instant::now(), s.generation));
                    s.keyboard.set_touch_context(
                        "display",
                        s.session.language(),
                        s.preview || s.session.restricted(),
                    );
                    s.pointer.down(
                        &s.keyboard,
                        w,
                        h,
                        f32::from(e.position.x) - 8.,
                        f32::from(e.position.y) - 60.,
                        0,
                    );
                }),
            )
            .on_mouse_move(cx.listener(|s, e: &MouseMoveEvent, _, cx| {
                if s.down.is_some() && e.pressed_button == Some(MouseButton::Left) {
                    s.pointer.set_selection_contact(e.modifiers.shift);
                    s.route(e.position, false);
                    cx.notify();
                }
            }))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|s, e: &MouseUpEvent, _, cx| {
                    s.route(e.position, true);
                    cx.notify();
                }),
            )
            .on_mouse_up_out(
                MouseButton::Left,
                cx.listener(|s, _, _, cx| {
                    if s.down.is_some() {
                        s.cancel();
                        cx.notify();
                    }
                }),
            );
        root.child(surface)
    }
}
impl Desktop {
    fn route(&mut self, p: Point<Pixels>, released: bool) {
        let Some((start, generation)) = self.down else {
            return;
        };
        let elapsed = start.elapsed().as_millis() as u64;
        let x = f32::from(p.x) - 8.;
        let y = f32::from(p.y) - 60.;
        let actions = if released {
            self.down = None;
            self.pointer.up(&mut self.keyboard, x, y, elapsed)
        } else {
            self.pointer.move_to(&mut self.keyboard, x, y, elapsed)
        };
        for a in actions {
            let outcome = self.poll().and_then(|changed| {
                if changed || !current(self.session.active(), generation, self.generation) {
                    Err("Input target changed".into())
                } else {
                    self.send(a)
                }
            });
            if let Err(e) = outcome {
                self.status = e;
                self.cancel();
                break;
            }
        }
    }
}
#[cfg(test)]
mod tests {
    use super::{current, display, options, KeyboardInteractivity, LayerShellOptions, WindowKind};
    #[test]
    fn missing_display_does_not_start_gpui() {
        assert!(display(false, false, true).is_err());
        assert!(display(false, true, false).is_err());
        assert!(display(false, true, true).is_ok());
    }
    #[test]
    fn only_current_target_accepts_input() {
        assert!(current(true, 23, 23));
        assert!(!current(true, 22, 23));
        assert!(!current(false, 23, 23));
    }
    #[test]
    fn keyboard_does_not_take_focus() {
        assert!(!options(false).focus);
        assert!(matches!(
            options(false).kind,
            WindowKind::LayerShell(LayerShellOptions {
                keyboard_interactivity: KeyboardInteractivity::None,
                ..
            })
        ));
        assert!(options(true).focus);
    }
}

#[cfg(test)]
mod interaction {
    use super::cap_label;
    #[cfg(feature = "gui-tests")]
    use super::{Desktop, Modifiers, Settings, TestAppContext};
    #[test]
    fn shifted_and_plain_korean() {
        assert_eq!(cap_label("q", true, false), "ㅂ");
        assert_eq!(cap_label("q", true, true), "ㅃ");
        assert_eq!(cap_label("a", true, true), "ㅁ");
        assert_eq!(cap_label("t", false, true), "T");
        assert_eq!(cap_label("Enter", true, false), "Enter");
    }
    #[cfg(feature = "gui-tests")]
    #[gpui::test]
    fn interactive_preview(cx: &mut TestAppContext) {
        let (view, cx) =
            cx.add_window_view(|_, cx| Desktop::new(false, true, Settings::default(), None, cx));
        cx.run_until_parked();
        if view.read_with(cx, |v, _| v.session.is_korean()) {
            let lang = cx.debug_bounds("gauss-Lang").unwrap().center();
            cx.simulate_click(lang, Modifiers::default());
            cx.run_until_parked();
        }
        let a = cx.debug_bounds("gauss-a").unwrap().center();
        cx.simulate_mouse_down(a, super::MouseButton::Left, Modifiers::default());
        view.read_with(cx, |v, _| {
            assert!(v.down.is_some(), "press {a:?} {}", v.status)
        });
        cx.simulate_mouse_up(a, super::MouseButton::Left, Modifiers::default());
        cx.run_until_parked();
        view.read_with(cx, |v, _| {
            assert_eq!(
                v.sample, "a",
                "pending {} status {} down {:?}",
                v.pending, v.status, v.down
            )
        });
        for name in ["gauss-Lang", "gauss-g", "gauss-k", "gauss-s"] {
            let at = cx.debug_bounds(name).unwrap().center();
            cx.simulate_click(at, Modifiers::default());
            cx.run_until_parked();
        }
        view.read_with(cx, |v, _| assert_eq!(v.pending, "한"));
        for name in ["gauss-Mode", "layout-Split"] {
            let at = cx.debug_bounds(name).unwrap().center();
            cx.simulate_click(at, Modifiers::default());
            cx.run_until_parked();
        }
        view.read_with(cx, |v, _| {
            assert_eq!(v.keyboard.mode, super::LayoutMode::Split)
        });
    }

    #[cfg(feature = "gui-tests")]
    #[gpui::test]
    fn preview_mic_is_inert(cx: &mut TestAppContext) {
        let (view, cx) = cx.add_window_view(|_, cx| {
            Desktop::new(
                false,
                true,
                Settings {
                    voice_enabled: true,
                    ..Default::default()
                },
                None,
                cx,
            )
        });
        cx.run_until_parked();
        let at = cx.debug_bounds("voice-button").unwrap().center();
        cx.simulate_click(at, Modifiers::default());
        cx.run_until_parked();
        view.read_with(cx, |v, _| {
            assert_eq!(v.status, "Preview · No microphone");
            assert!(!v.voice.busy());
            assert!(v.backend.is_none());
            assert!(v.sample.is_empty());
        });
    }

    #[cfg(feature = "gui-tests")]
    #[gpui::test]
    fn preview_symbols(cx: &mut TestAppContext) {
        let (view, cx) =
            cx.add_window_view(|_, cx| Desktop::new(false, true, Settings::default(), None, cx));
        cx.run_until_parked();
        for name in ["gauss-tools", "tab-Symbols", "tools-item-0"] {
            let at = cx.debug_bounds(name).unwrap().center();
            cx.simulate_click(at, Modifiers::default());
            cx.run_until_parked();
        }
        view.read_with(cx, |v, _| {
            assert!(!v.sample.is_empty());
            assert!(!v.tools.open);
        });
    }
}
