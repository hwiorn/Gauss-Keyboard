//! GPUI surfaces for an active Wayland IME, isolated preview and settings.
mod dictation;
mod dictionaries;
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
fn candidate_row(enabled: bool, manual: bool, conversion: bool) -> bool {
    conversion || (enabled && manual)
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
            exclusive_zone: None,
            ..Default::default()
        });
    }
    opts
}
pub fn run(settings: bool) -> Result<(), String> {
    launch(settings, false, false)
}
pub fn preview() -> Result<(), String> {
    launch(false, true, false)
}
fn layer_size(width: f32, height: f32) -> (f32, f32) {
    (width.min(920.), height.min(340.))
}
fn sync_layer_bounds(
    requested: &mut Option<Size<Pixels>>,
    retries: &mut u8,
    wanted: Size<Pixels>,
    size: Size<Pixels>,
) -> bool {
    if wanted.width <= px(0.) || wanted.height <= px(0.) {
        return false;
    }
    if size == wanted {
        *requested = Some(wanted);
        *retries = 0;
        return false;
    }
    if *requested == Some(wanted) {
        return false;
    }
    if *retries < 8 {
        *retries += 1;
        if *retries >= 8 {
            *requested = Some(wanted);
        }
        return true;
    }
    *requested = Some(wanted);
    false
}
fn visible_key(raw: &str) -> String {
    match raw {
        "‌" => "ZWNJ".into(),
        s if s.chars().count() == 1
            && matches!(
                s.chars().next(),
                Some(
                    '\u{300}'..='\u{36f}'
                    | '\u{64b}'..='\u{65f}'
                    | '\u{e31}'
                    | '\u{e34}'..='\u{e3a}'
                    | '\u{e47}'..='\u{e4e}',
                )
            ) =>
        {
            format!("◌{s}")
        }
        _ => raw.into(),
    }
}
fn fit(mut opts: WindowOptions, x11: bool, width: f32, height: f32) -> WindowOptions {
    if x11 {
        opts.kind = WindowKind::PopUp;
        opts.titlebar = None;
        opts.focus = false;
    }
    if let Some(WindowBounds::Windowed(ref mut b)) = opts.window_bounds {
        b.size.width = b.size.width.min(px(width));
        b.size.height = b.size.height.min(px(height));
        let x = px(width) - b.size.width;
        let y = px(height) - b.size.height;
        b.origin = if x11 {
            point(x * 0.5, y)
        } else {
            point(px(20.).min(x), px(20.).min(y))
        };
        if let WindowKind::LayerShell(ref mut layer) = opts.kind {
            layer.exclusive_zone = Some(b.size.height);
        }
    }
    opts
}
pub fn run_x11() -> Result<(), String> {
    use std::os::unix::process::CommandExt;
    if std::env::var_os("DISPLAY").is_none_or(|v| v.is_empty()) {
        return Err("X11 keyboard needs DISPLAY".into());
    }
    // Replace this process only: avoid opening a GPUI XIM client against our own server.
    if ["WAYLAND_DISPLAY", "WAYLAND_SOCKET", "XMODIFIERS"]
        .iter()
        .any(|k| std::env::var_os(k).is_some())
    {
        let exe = std::env::current_exe().map_err(|_| "Cannot locate keyboard executable")?;
        let e = std::process::Command::new(exe)
            .arg("--keyboard-x11")
            .env_remove("WAYLAND_DISPLAY")
            .env_remove("WAYLAND_SOCKET")
            .env_remove("XMODIFIERS")
            .exec();
        return Err(format!("Cannot isolate X11 keyboard ({:?})", e.kind()));
    }
    launch(false, false, true)
}
fn launch(settings: bool, preview: bool, x11: bool) -> Result<(), String> {
    let normal = settings || preview;
    let present = |var: &str| std::env::var_os(var).is_some_and(|s| !s.is_empty());
    display(
        present("WAYLAND_DISPLAY"),
        present("DISPLAY"),
        normal || x11,
    )?;
    let config = if preview {
        Settings::default()
    } else {
        Settings::load().map_err(|e| format!("Cannot load settings ({:?})", e.kind()))?
    };
    let backend = if normal {
        None
    } else {
        Some(if x11 {
            Backend::connect_x11()?
        } else {
            Backend::connect()?
        })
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
        let mut opts = options(normal);
        if let Some(display) = cx
            .primary_display()
            .or_else(|| cx.displays().into_iter().next())
        {
            let bounds = display.bounds();
            opts = fit(
                opts,
                x11,
                bounds.size.width.into(),
                bounds.size.height.into(),
            );
        } else if x11 {
            err.replace(Some("No primary X11 display".into()));
            cx.quit();
            return;
        }
        let opened = cx.open_window(opts, move |_, cx| {
            cx.new(move |cx| {
                let mut ui = Desktop::new(settings, preview, config, backend, cx);
                ui.layer = !normal && !x11;
                ui
            })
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
    layer: bool,
    requested: Option<Size<Pixels>>,
    layer_resize_retries: u8,
    down: Option<(Instant, u64)>,
    trail: std::collections::VecDeque<Point<Pixels>>,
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
            layer: false,
            requested: None,
            layer_resize_retries: 0,
            down: None,
            trail: Default::default(),
        };
        ui.apply();
        if ui.backend.is_some() {
            dictionaries::watch(cx);
        }
        if ui.backend.is_some() {
            if let Err(e) = ui.session.monitor_desktop() {
                ui.status = e;
            }
            if let Err(e) = ui.session.enable_personal() {
                ui.status = e;
            }
        }
        if ui.backend.is_some() {
            cx.spawn(async move |this, cx| {
                let mut interval = 30;
                loop {
                    cx.background_executor()
                        .timer(Duration::from_millis(interval))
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
                            interval = if !s.session.active()
                                && !s.voice.busy()
                                && s.session.power_saver()
                            {
                                150
                            } else {
                                30
                            };
                            s.backend.is_some()
                        })
                        .ok()
                        != Some(true)
                    {
                        break;
                    }
                }
            })
            .detach();
        }
        ui
    }
    fn apply(&mut self) {
        self.session.replace_settings(self.config.clone());
        self.prefs.sync_voice(self.config.voice_enabled);
        if !self.config.clipboard_enabled {
            self.tools.close(true);
        }
        if !self.config.voice_enabled {
            self.voice.clear();
        }
        let field = self.shortcut_field();
        let action = self.session.check_shortcut(field);
        let _ = self.apply_shortcut(action);
        self.keyboard.configure_gestures(&self.config.gestures);
        self.keyboard.show_functions = self.config.show_functions;

        self.sync_layout();
    }
    fn sync_candidates(&mut self) {
        let conversion = self.session.allows_static_conversion();
        self.keyboard.show_suggestions = candidate_row(
            self.config.show_suggestions,
            self.session.allows_manual_profile(),
            conversion,
        );
        self.keyboard.suggestions = if self.keyboard.show_suggestions {
            self.session.candidates()
        } else {
            Vec::new()
        };
    }
    fn sync_layout(&mut self) {
        self.sync_candidates();
        self.cancel();
        self.keyboard.set_locale(self.session.language());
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
        self.trail.clear();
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
        self.voice.clear_raw_revert();
        self.tools.close(self.session.locked());
        if self.session.locked() {
            self.voice.clear();
        }
        self.keyboard.suggestions.clear();
        self.pending.clear();
        self.status.clear();
        self.menu = false;
        self.picker = false;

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
        self.sync_candidates();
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
        self.keyboard.set_locale(self.session.language());
        self.sync_candidates();
        Ok(())
    }
}
fn short_label(label: &str) -> &str {
    match label {
        "Shift" => "⇧",
        "Layout" => "▤",
        "Super" => "◆",
        "Right" => "→",
        "Down" => "↓",
        "Left" => "←",
        "Up" => "↑",
        "Space" => "␣",
        "Backspace" => "⌫",
        "Enter" => "↵",
        "Ctrl" => "⌃",
        "Alt" => "⌥",
        "Tab" => "⇥",
        "Escape" => "Esc",
        other => other,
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

#[derive(Clone, Copy, PartialEq, Eq)]
enum KeyRole {
    Char,
    Modifier,
    Enter,
    Suggestion,
}

fn unified_accent(accent: u32, dark: bool) -> u32 {
    // Map legacy default indigo to unified Gauss Apple-blue while preserving custom user accents.
    if accent == 0x4534b3 || accent == 0x5c47d6 {
        if dark {
            0x0a84ff
        } else {
            0x007aff
        }
    } else {
        accent
    }
}

fn flick_sub_label(raw: &str) -> Option<&'static str> {
    match raw {
        "q" => Some("1"),
        "w" => Some("2"),
        "e" => Some("3"),
        "r" => Some("4"),
        "t" => Some("5"),
        "y" => Some("6"),
        "u" => Some("7"),
        "i" => Some("8"),
        "o" => Some("9"),
        "p" => Some("0"),
        "a" => Some("@"),
        "s" => Some("#"),
        "d" => Some("$"),
        "f" => Some("%"),
        "g" => Some("&"),
        "h" => Some("-"),
        "j" => Some("+"),
        "k" => Some("("),
        "l" => Some(")"),
        "z" => Some("!"),
        "x" => Some("?"),
        "c" => Some(":"),
        "v" => Some(";"),
        "b" => Some("'"),
        "n" => Some("\""),
        "m" => Some("/"),
        _ => None,
    }
}

fn key_role(raw: &str, suggestion: bool) -> KeyRole {
    if suggestion {
        return KeyRole::Suggestion;
    }
    match raw {
        "Enter" | "Return" => KeyRole::Enter,
        "Shift" | "Backspace" | "Lang" | "Mode" | "123" | "ABC" | "Ctrl" | "Alt" | "Super"
        | "Tab" | "Esc" | "Escape" | "Space" | "Left" | "Right" | "Up" | "Down" | "Home"
        | "End" | "PgUp" | "PgDn" | "Del" | "Ins" | "Fn" => KeyRole::Modifier,
        s if s.starts_with('F') && s.len() <= 3 && s[1..].bytes().all(|b| b.is_ascii_digit()) => {
            KeyRole::Modifier
        }
        _ => KeyRole::Char,
    }
}

#[derive(Clone, Copy)]
struct KeyStyle {
    role: KeyRole,
    selected: bool,
    dark: bool,
    accent: u32,
    compact: bool,
}

fn surface_keycap(
    id: usize,
    title: String,
    sub: Option<&'static str>,
    style: KeyStyle,
) -> Stateful<Div> {
    let KeyStyle {
        role,
        selected,
        dark,
        accent,
        compact,
    } = style;
    let accent = unified_accent(accent, dark);
    let shadow = if dark { 0x101012 } else { 0x8e939b };
    let (bg, border, text_col, hover_bg) = if selected || role == KeyRole::Enter {
        (accent, 0x0051a8, 0xffffff, accent)
    } else {
        match role {
            KeyRole::Char => {
                if dark {
                    (0x464649, shadow, 0xf9fafb, 0x5a5a5e)
                } else {
                    (0xffffff, shadow, 0x111827, 0xe5e7eb)
                }
            }
            KeyRole::Modifier => {
                if dark {
                    (0x2c2c2e, shadow, 0xf9fafb, 0x3a3a3d)
                } else {
                    (0xadb3bc, shadow, 0x111827, 0x9ca3af)
                }
            }
            KeyRole::Suggestion => {
                if dark {
                    (0x2c2c2e, 0x3a3a3d, 0xf9fafb, 0x3a3a3d)
                } else {
                    (0xe5e7eb, 0xcbd5e1, 0x111827, 0xd1d5db)
                }
            }
            KeyRole::Enter => unreachable!(),
        }
    };
    let mut cap = div()
        .id(id)
        .relative()
        .flex()
        .items_center()
        .justify_center()
        .cursor_pointer()
        .rounded(px(6.))
        .bg(rgb(bg))
        .text_color(rgb(text_col))
        .border_b_2()
        .border_color(rgb(border))
        .hover(move |d| {
            d.bg(rgb(hover_bg))
                .text_color(rgb(if selected || role == KeyRole::Enter || dark {
                    0xf9fafb
                } else {
                    0x111827
                }))
        })
        .active(move |d| d.bg(rgb(accent)).text_color(white()))
        .child(title);
    if let Some(sub_lbl) = sub {
        let sub_color = if dark { 0xa1a1aa } else { 0x6b7280 };
        cap = cap.child(
            div()
                .absolute()
                .top(px(2.))
                .right(px(4.))
                .text_size(px(if compact { 8.5 } else { 10. }))
                .text_color(rgb(sub_color))
                .child(sub_lbl),
        );
    }
    cap
}

fn keycap(id: usize, title: String, selected: bool, dark: bool, accent: u32) -> Stateful<Div> {
    surface_keycap(
        id,
        title,
        None,
        KeyStyle {
            role: KeyRole::Modifier,
            selected,
            dark,
            accent,
            compact: false,
        },
    )
}

impl Render for Desktop {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let dark = self.config.theme.dark_for(matches!(
            window.appearance(),
            WindowAppearance::Dark | WindowAppearance::VibrantDark
        ));
        let accent = self.config.theme.accent_rgb();
        let size = window.viewport_size();
        if let Some(output) = window
            .display(cx)
            .or_else(|| cx.displays().into_iter().next())
            .filter(|_| self.layer)
        {
            let bounds = output.bounds();
            let (width, height) = layer_size(bounds.size.width.into(), bounds.size.height.into());
            let wanted = gpui::size(px(width), px(height));
            if sync_layer_bounds(
                &mut self.requested,
                &mut self.layer_resize_retries,
                wanted,
                size,
            ) {
                self.cancel();
                window.set_exclusive_zone(wanted.height);
                window.resize(wanted);
            }
        }
        let tray_bg = if self.config.theme.contrast {
            if dark {
                0x000000
            } else {
                0xf3f4f6
            }
        } else if dark {
            0x1c1c1e
        } else {
            0xd1d5db
        };
        let root_ink = if self.config.theme.contrast {
            if dark {
                0xffffff
            } else {
                0x000000
            }
        } else if dark {
            0xf9fafb
        } else {
            0x111827
        };
        let mut root = div()
            .font_family(self.config.theme.font.clone())
            .opacity(if self.config.theme.contrast {
                1.
            } else {
                f32::from(self.config.theme.opacity) / 100.
            })
            .size_full()
            .flex()
            .flex_col()
            .p(px(8.))
            .gap(px(8.))
            .bg(rgb(tray_bg))
            .text_color(rgb(root_ink));
        let compact = f32::from(size.width) < 560.;
        let padding = px(if compact { 4. } else { 12. });
        let lang = self.session.language().to_uppercase();
        let caption = if let Some(partial) = self.interim() {
            partial.to_owned()
        } else if self.settings {
            "Gauss   /   Settings".to_owned()
        } else if self.preview {
            if compact {
                format!("{}{}", self.sample, self.pending)
            } else {
                format!("Preview  ·  {lang}    {}{}", self.sample, self.pending)
            }
        } else if !self.session.active() {
            "Gauss   /   Waiting for text input".into()
        } else {
            format!("Gauss   /   {lang}")
        };
        let rtl = crate::locale::lookup(self.session.language()).is_some_and(|locale| locale.rtl);
        let mut bar = div()
            .h(px(44.))
            .flex_shrink_0()
            .w_full()
            .flex()
            .items_center()
            .gap(px(if compact { 3. } else { 8. }))
            .text_size(px(if compact { 13. } else { 16. }))
            .child(
                div()
                    .when(rtl, |d| d.text_right())
                    .min_w(px(0.))
                    .whitespace_nowrap()
                    .text_ellipsis()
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
                .px(padding)
                .min_w(px(44.))
                .on_click(cx.listener(|s, _, _, cx| {
                    if let Err(e) = s.microphone() {
                        s.status = e;
                    }
                    cx.notify();
                })),
            );
            if !self.session.restricted() {
                let reg_label = self
                    .voice
                    .register_label(self.session.profile().voice_config, false);
                bar = bar.child(
                    keycap(1104, reg_label.to_owned(), false, dark, accent)
                        .debug_selector(|| "voice-register-pill".into())
                        .h_full()
                        .px(padding)
                        .min_w(px(40.))
                        .on_click(cx.listener(|s, _, _, cx| {
                            let base = s.session.profile().voice_config;
                            let restricted = s.session.restricted();
                            let has_grant = s.session.allows_cloud()
                                && s.session.profile().allows(crate::voice::Feature::Voice);
                            s.status = s
                                .voice
                                .cycle_register(base, restricted, has_grant)
                                .to_owned();
                            cx.notify();
                        })),
                );
                if self.voice.has_raw_revert() {
                    bar = bar.child(
                        keycap(1105, "원문복원".into(), false, dark, accent)
                            .debug_selector(|| "voice-revert-pill".into())
                            .h_full()
                            .px(padding)
                            .min_w(px(48.))
                            .on_click(cx.listener(|s, _, _, cx| {
                                s.revert_voice_to_raw();
                                cx.notify();
                            })),
                    );
                }
            }
            if self.voice.busy() || self.voice.has_recovery() {
                bar = bar.child(
                    keycap(1101, "Cancel".into(), false, dark, accent)
                        .h_full()
                        .px(padding)
                        .min_w(px(44.))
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
                        .px(padding)
                        .min_w(px(44.))
                        .on_click(cx.listener(|s, _, _, cx| {
                            if let Err(e) = s.recover_voice() {
                                s.status = e;
                            }
                            cx.notify();
                        })),
                );
            }
        }
        if self.backend.is_some()
            && !self.settings
            && !self.voice.busy()
            && !self.voice.has_recovery()
        {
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
                .px(padding)
                .min_w(px(44.))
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
        if !self.settings
            && !self.voice.busy()
            && !self.voice.has_recovery()
            && (self.preview || self.session.visible())
        {
            bar = bar.child(
                keycap(
                    5000,
                    if self.tools.open { "Keys" } else { "Tools" }.into(),
                    self.tools.open,
                    dark,
                    accent,
                )
                .debug_selector(|| "gauss-tools".into())
                .px(padding)
                .min_w(px(44.))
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
                    .px(padding)
                    .min_w(px(44.))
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
        if (self.backend.is_some() || self.preview)
            && !(compact && (self.voice.busy() || self.voice.has_recovery()))
        {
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
                .px(padding)
                .min_w(px(44.))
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
                .px(padding)
                .min_w(px(44.))
                .h_full()
                .on_click(|_, _, cx| cx.quit()),
        );
        root = root.child(bar);
        if self.settings {
            return root.child(self.preferences(dark, accent, f32::from(size.width), cx));
        }
        if self.backend.is_some() && !self.session.visible() {
            return root;
        }
        if self.tools.open {
            return root.child(self.tools_panel(dark, accent, cx));
        }
        if self.picker {
            let mut choices = div()
                .id("languages")
                .flex_1()
                .overflow_y_scroll()
                .flex()
                .flex_wrap()
                .gap_2();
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
                        s.sync_layout();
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
            let label = if key.suggestion {
                label
            } else {
                visible_key(&label)
            };
            let label = if compact && !key.suggestion {
                short_label(&label).into()
            } else {
                label
            };
            let font = if compact && label.chars().count() > 1 {
                13.
            } else {
                f32::from(self.config.theme.font_size)
            };
            let role = key_role(&key.label, key.suggestion);
            let sub = if role == KeyRole::Char && key.width >= 26. && key.height >= 26. {
                flick_sub_label(&key.label)
            } else {
                None
            };
            let cap = surface_keycap(
                i,
                label,
                sub,
                KeyStyle {
                    role,
                    selected: self.keyboard.active(&key.label),
                    dark,
                    accent,
                    compact,
                },
            )
            .absolute()
            .text_size(px(font))
            .whitespace_nowrap()
            .debug_selector(|| format!("gauss-{}", key.label))
            .overflow_hidden()
            .rounded(px(f32::from(self.config.theme.radius).max(6.)))
            .left(px(key.x + 2.))
            .top(px(key.y + 2.))
            .w(px((key.width - 4.).max(1.)))
            .h(px((key.height - 4.).max(1.)));
            surface = surface.child(cap);
        }
        if self.config.theme.feedback {
            let color = u32::from_str_radix(self.config.theme.trail.trim_start_matches('#'), 16)
                .unwrap_or(accent);
            for (n, p) in self.trail.iter().enumerate() {
                let radius = px(2. + 5. * (n + 1) as f32 / self.trail.len() as f32);
                surface = surface.child(
                    div()
                        .absolute()
                        .left(p.x - px(8.) - radius)
                        .top(p.y - px(60.) - radius)
                        .size(radius * 2.)
                        .rounded_full()
                        .bg(rgb(color)),
                );
            }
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
                    s.trail.clear();
                    if s.config.theme.feedback {
                        s.trail.push_back(e.position);
                        cx.notify();
                    }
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
                    if s.config.theme.feedback {
                        s.trail.push_back(e.position);
                        while s.trail.len() > 1 + usize::from(s.config.theme.animation) / 5 {
                            s.trail.pop_front();
                        }
                    }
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
            self.trail.clear();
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
    fn x11_is_explicit_and_fits_phone() {
        let opts = super::fit(options(false), true, 360., 300.);
        assert!(!opts.focus);
        assert!(matches!(opts.kind, WindowKind::PopUp));
        let Some(gpui::WindowBounds::Windowed(b)) = opts.window_bounds else {
            panic!()
        };
        assert_eq!(b.size.width, gpui::px(360.));
        assert_eq!(b.size.height, gpui::px(300.));
    }
    #[test]
    fn small_native_output_does_not_require_primary_display() {
        let (w, h) = super::layer_size(360., 300.);
        assert_eq!((w, h), (360., 300.));
        assert_eq!(super::layer_size(300., 360.), (300., 340.));
        assert_eq!(super::layer_size(1920., 1080.), (920., 340.));
    }
    #[test]
    fn compact_layer_bounds_retry_until_converged() {
        let wanted = gpui::size(gpui::px(360.), gpui::px(300.));
        let stale = gpui::size(gpui::px(920.), gpui::px(340.));
        let mut requested = None;
        let mut retries = 0;
        assert!(super::sync_layer_bounds(
            &mut requested,
            &mut retries,
            wanted,
            stale
        ));
        assert_eq!(requested, None);
        assert!(super::sync_layer_bounds(
            &mut requested,
            &mut retries,
            wanted,
            stale
        ));
        assert!(!super::sync_layer_bounds(
            &mut requested,
            &mut retries,
            wanted,
            wanted
        ));
        assert_eq!(requested, Some(wanted));
        assert_eq!(retries, 0);
        // Once converged, no further resize is requested.
        assert!(!super::sync_layer_bounds(
            &mut requested,
            &mut retries,
            wanted,
            wanted
        ));
    }
    #[test]
    fn static_conversion_independent_of_general_predictions() {
        assert!(super::candidate_row(false, false, true));
        assert!(!super::candidate_row(true, false, false));
        assert!(!super::candidate_row(false, true, false));
        assert!(super::candidate_row(true, true, false));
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
    fn combining_labels_are_visible() {
        assert_eq!(super::visible_key("ِ"), "◌ِ");
        assert_eq!(super::visible_key("‌"), "ZWNJ");
        assert_eq!(super::visible_key("ش"), "ش");
    }
    #[test]
    fn compact_labels_fit() {
        for key in ["Shift", "Layout", "Super", "Right", "Down", "Backspace"] {
            assert!(super::short_label(key).chars().count() <= 2);
        }
    }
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
    fn phonetic_clicks(cx: &mut TestAppContext) {
        for (id, keys, result) in [
            ("ja", "nihon", "日本"),
            ("pinyin", "nihao", "你好"),
            ("chewing", "ㄋㄧㄏㄠ", "你好"),
        ] {
            let (view, cx) = cx.add_window_view(|_, cx| {
                Desktop::new(
                    false,
                    true,
                    Settings {
                        languages: vec![id.into()],
                        show_suggestions: false,
                        ..Default::default()
                    },
                    None,
                    cx,
                )
            });
            cx.run_until_parked();
            for key in keys.chars() {
                let name = match key {
                    'n' => "gauss-n",
                    'i' => "gauss-i",
                    'h' => "gauss-h",
                    'a' => "gauss-a",
                    'o' => "gauss-o",
                    'ㄋ' => "gauss-ㄋ",
                    'ㄧ' => "gauss-ㄧ",
                    'ㄏ' => "gauss-ㄏ",
                    'ㄠ' => "gauss-ㄠ",
                    _ => unreachable!(),
                };
                let at = cx
                    .debug_bounds(name)
                    .unwrap_or_else(|| panic!("missing {id} {name}"))
                    .center();
                cx.simulate_click(at, Modifiers::default());
                cx.run_until_parked();
                view.read_with(cx, |v, _| {
                    assert!(v.sample.is_empty(), "{id} after {key}: {}", v.sample)
                });
            }
            let at = cx
                .debug_bounds(if id == "ja" {
                    "gauss-日本"
                } else {
                    "gauss-你好"
                })
                .unwrap_or_else(|| panic!("missing candidate {id}"))
                .center();
            cx.simulate_click(at, Modifiers::default());
            cx.run_until_parked();
            view.read_with(cx, |v, _| assert_eq!(v.sample, result));
        }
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
    fn disable_voice_rejects_stale_callbacks(cx: &mut TestAppContext) {
        let (view, cx) =
            cx.add_window_view(|_, cx| Desktop::new(false, true, Settings::default(), None, cx));
        view.update(cx, |v, cx| {
            v.config.voice_enabled = false;
            v.apply();
            assert!(v.microphone().is_err());
            assert!(!v.voice.busy());
            cx.notify();
        });
        cx.run_until_parked();
        assert!(cx.debug_bounds("voice-button").is_none());
    }

    #[cfg(feature = "gui-tests")]
    #[gpui::test]
    fn voice_shortcut_consent_and_master_off(cx: &mut TestAppContext) {
        use crate::runtime::shortcut::Action;
        let (view, cx) =
            cx.add_window_view(|_, cx| Desktop::new(false, true, Settings::default(), None, cx));
        view.update(cx, |v, cx| {
            v.session.focus(1, "notes", "text", false);
            let field = v.shortcut_field();
            assert!(field.is_some());
            // Default: shortcut_consent is false -> denied
            assert_eq!(v.session.handle_shortcut("hold", true, 10, field), None);
            // Grant explicit consent -> Start permitted
            v.config.shortcut_consent = true;
            v.apply();
            let act = v.session.handle_shortcut("hold", true, 20, field);
            assert!(matches!(act, Some(Action::Start(..))));
            assert!(v.apply_shortcut(act).is_ok());
            // Revoke consent -> apply() cancels active shortcut
            v.config.shortcut_consent = false;
            v.apply();
            assert!(!v.voice.busy());
            assert_eq!(v.session.handle_shortcut("hold", true, 30, field), None);
            // Re-grant then master voice-off -> cancels and hides mic
            v.config.shortcut_consent = true;
            v.apply();
            let act = v.session.handle_shortcut("hold", true, 40, field);
            assert!(matches!(act, Some(Action::Start(..))));
            v.config.voice_enabled = false;
            v.apply();
            assert!(!v.voice.busy());
            assert!(v.microphone().is_err());
            cx.notify();
        });
        cx.run_until_parked();
        assert!(cx.debug_bounds("voice-button").is_none());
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
