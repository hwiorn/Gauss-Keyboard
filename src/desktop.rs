//! GPUI surfaces for an active Wayland IME, isolated preview and settings.
use crate::{
    backend::Backend,
    keyboard::{Action as KeyAction, Keyboard, LayoutMode},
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
        Settings::load().map_err(|e| e.to_string())?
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
    status: String,
    sample: String,
    pending: String,
    down: Option<(Instant, f32, u64)>,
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
            status: String::new(),
            sample: String::new(),
            pending: String::new(),
            down: None,
        };
        ui.apply();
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
                                s.session.blur();
                                s.backend = None;
                                s.status = e;
                                cx.notify();
                            }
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
        self.keyboard.show_functions = self.config.show_functions;
        self.keyboard.show_suggestions = self.config.show_suggestions && !self.session.restricted();
        let functions = &self.session.profile().functions;
        if !functions.is_empty() {
            self.keyboard.function_keys = functions.clone();
        }
    }
    fn poll(&mut self) -> Result<bool, String> {
        let Some(b) = &mut self.backend else {
            return Ok(false);
        };
        b.poll()?;
        if self.generation == b.generation()
            && self.session.active() == b.active()
            && (!b.active() || self.session.restricted() == b.sensitive())
        {
            return Ok(false);
        }
        self.generation = b.generation();
        self.session.blur();
        self.keyboard.reset_input();
        self.keyboard.suggestions.clear();
        self.down = None;
        self.pending.clear();
        self.status.clear();
        if b.active() {
            self.session.focus(self.generation, "", "", b.sensitive());
        }
        self.keyboard.show_suggestions = self.config.show_suggestions && !self.session.restricted();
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
        if matches!(a, ShowLayouts) {
            self.menu = !self.menu;
            return Ok(());
        }
        if !self.session.active() {
            return Err("Waiting for a focused text field".into());
        }
        match a {
            Text(t) => {
                for c in t.chars() {
                    let edit = self.session.push(c);
                    self.edit(edit)?;
                }
            }
            SwitchLanguage => {
                let edit = self.session.set_korean(!self.session.is_korean());
                self.edit(edit)?;
            }
            Key(k) if k == "Backspace" => {
                let edit = self.session.backspace();
                self.edit(edit)?;
            }
            SelectSuggestion(s) => {
                self.session.commit();
                self.edit(Edit {
                    commit: s,
                    ..Edit::default()
                })?;
            }
            PreviewDelete(_) | DeleteWords(_) => return Err("Selection unavailable".into()),
            other => {
                let keys = match other {
                    Key(k) => vec![k],
                    Chord(c) => c,
                    Undo => vec!["Ctrl".into(), "z".into()],
                    _ => return Err("Unsupported action".into()),
                };
                let edit = self.session.commit();
                self.edit(edit)?;
                if let Some(b) = &mut self.backend {
                    b.chord(&keys)?;
                } else if keys == ["Enter"] {
                    self.sample.push('\n');
                } else {
                    self.status = keys.join(" + ");
                }
            }
        }
        Ok(())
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
        .hover(|d| d.bg(rgb(accent)).text_color(white()))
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
            .p_2()
            .gap_2()
            .bg(rgb(if dark { 0x0a1530 } else { 0xf0eeec }))
            .text_color(rgb(if dark { 0xffffff } else { 0x1a1a1a }));
        let lang = if self.session.is_korean() { "KO" } else { "EN" };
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
            .h(px(34.))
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
        bar = bar
            .child(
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
                    s.settings = !s.settings;
                    s.status.clear();
                    cx.notify();
                })),
            )
            .child(
                keycap(1002, "Close".into(), false, dark, accent)
                    .px_3()
                    .h_full()
                    .on_click(|_, _, cx| cx.quit()),
            );
        root = root.child(bar);
        if self.settings {
            let mut panel = div()
                .id("settings")
                .flex_1()
                .overflow_y_scroll()
                .flex()
                .flex_col()
                .gap_1();
            let c = &self.config;
            for (i, (name, enabled)) in [
                ("Function row", c.show_functions),
                ("Suggestions", c.show_suggestions),
                ("Hide when attached", c.hide_when_attached),
                ("Pin keyboard", c.pinned),
                ("Voice", c.voice_enabled),
                ("Voice shortcuts", c.shortcuts_enabled),
                ("Clipboard history", c.clipboard_enabled),
                ("Dark theme", dark),
            ]
            .into_iter()
            .enumerate()
            {
                panel = panel.child(
                    keycap(
                        i,
                        format!("{name}   ·   {}", if enabled { "On" } else { "Off" }),
                        enabled,
                        dark,
                        accent,
                    )
                    .h(px(44.))
                    .flex_shrink_0()
                    .on_click(cx.listener(move |s, _, _, cx| {
                        let mut next = s.config.clone();
                        match i {
                            0 => next.show_functions = !enabled,
                            1 => next.show_suggestions = !enabled,
                            2 => next.hide_when_attached = !enabled,
                            3 => next.pinned = !enabled,
                            4 => next.voice_enabled = !enabled,
                            5 => next.shortcuts_enabled = !enabled,
                            6 => next.clipboard_enabled = !enabled,
                            _ => next.theme.dark = Some(!enabled),
                        }
                        match if s.preview { Ok(()) } else { next.save() } {
                            Ok(()) => {
                                s.config = next;
                                s.apply();
                                s.status = if s.preview { "Preview only" } else { "Saved" }.into();
                            }
                            Err(e) => s.status = e.to_string(),
                        }
                        cx.notify();
                    })),
                );
            }
            if self.session.active() && !self.session.restricted() {
                for (index, name) in self.config.profiles.keys().enumerate() {
                    let profile = name.clone();
                    panel = panel.child(
                        keycap(
                            2000 + index,
                            format!("Profile: {name}"),
                            false,
                            dark,
                            accent,
                        )
                        .h(px(44.))
                        .flex_shrink_0()
                        .on_click(cx.listener(move |s, _, _, cx| {
                            if s.session.active() && !s.session.restricted() {
                                s.session.select_profile(Some(&profile));
                                s.keyboard.function_keys = s.session.profile().functions.clone();
                                s.settings = false;
                                s.status = format!("Profile: {profile}");
                                cx.notify();
                            }
                        })),
                    );
                }
            }
            return root.child(panel);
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
        let h = f32::from(size.height) - 58.;
        for (i, key) in self.keyboard.keys(w, h).into_iter().enumerate() {
            let label = if self.session.is_korean() && key.label.len() == 1 {
                "qwertyuiopasdfghjklzxcvbnm"
                    .find(&key.label)
                    .and_then(|p| {
                        "ㅂㅈㄷㄱㅅㅛㅕㅑㅐㅔㅁㄴㅇㄹㅎㅗㅓㅏㅣㅋㅌㅊㅍㅠㅜㅡ"
                            .chars()
                            .nth(p)
                    })
                    .map(|c| c.to_string())
                    .unwrap_or_else(|| key.label.clone())
            } else {
                key.label.clone()
            };
            let cap = keycap(i, label, self.keyboard.active(&key.label), dark, accent)
                .absolute()
                .overflow_hidden()
                .rounded(px(f32::from(self.config.theme.radius)))
                .left(px(key.x + 2.))
                .top(px(key.y + 2.))
                .w(px((key.width - 4.).max(1.)))
                .h(px((key.height - 4.).max(1.)))
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|s, e: &MouseDownEvent, _, _| {
                        s.down = Some((Instant::now(), e.position.y.into(), s.generation));
                    }),
                )
                .on_mouse_up(
                    MouseButton::Left,
                    cx.listener(move |s, e: &MouseUpEvent, _, cx| {
                        let Some((time, y, gen)) = s.down.take() else {
                            return;
                        };
                        s.status.clear();
                        let result = (|| -> Result<(), String> {
                            if s.poll()? || !current(s.session.active(), gen, s.generation) {
                                return Err("Input target changed".into());
                            }
                            let actions = if !key.suggestion && y - f32::from(e.position.y) > 12. {
                                s.keyboard.flick_up(&key.label)
                            } else if !key.suggestion
                                && time.elapsed() >= Duration::from_millis(450)
                            {
                                s.keyboard.long_press(&key.label)
                            } else {
                                s.keyboard.activate(&key)
                            };
                            for action in actions {
                                s.send(action)?;
                            }
                            Ok(())
                        })();
                        if let Err(e) = result {
                            s.status = e;
                        }
                        cx.notify();
                    }),
                );
            surface = surface.child(cap);
        }
        root.child(surface)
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
