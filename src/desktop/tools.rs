use super::{keycap, Desktop, Instant};
use crate::settings::Clipboard;
use gpui::{div, prelude::*, Context, Div};

#[derive(Clone, Copy, PartialEq, Eq, Default)]
enum Tool {
    #[default]
    Emoji,
    Symbols,
    Snippets,
    Clipboard,
}

fn can_send(preview: bool, verified: bool, text: &str) -> bool {
    !preview && verified && !text.trim().is_empty()
}
fn allow(tool: Tool, public: bool, restricted: bool, history: bool) -> bool {
    public
        && match tool {
            Tool::Emoji | Tool::Symbols => true,
            Tool::Snippets => !restricted,
            Tool::Clipboard => !restricted && history,
        }
}

#[derive(Default)]
pub(super) struct Tools {
    pub(super) open: bool,
    tab: Tool,
    history: Clipboard,
    epoch: Option<Instant>,
    job: Option<crate::voice::TextJob>,
    proposal: Option<String>,
}
impl Tools {
    pub(super) fn close(&mut self, erase: bool) {
        self.open = false;
        self.job = None;
        self.proposal = None;
        self.tab = Tool::Emoji;
        if erase {
            self.history.clear();
        }
    }
    fn now(&mut self) -> u64 {
        self.epoch
            .get_or_insert_with(Instant::now)
            .elapsed()
            .as_secs()
    }
}
impl Desktop {
    pub(super) fn update_provider(&mut self) -> bool {
        let Some(result) = self
            .tools
            .job
            .as_mut()
            .and_then(|job| job.poll(&self.session))
        else {
            return false;
        };
        self.tools.job = None;
        match result {
            Ok(text) if !text.trim().is_empty() => {
                self.tools.proposal = Some(text);
                self.status = "Review before inserting".into();
            }
            _ => {
                self.status = "Correction unavailable · Original preserved".into();
            }
        }
        true
    }
    fn tool_allowed(&self) -> bool {
        allow(
            self.tools.tab,
            self.preview || self.session.allows_tools(),
            self.session.restricted(),
            self.session.allows_clipboard() && !self.preview,
        )
    }
    fn insert_item(&mut self, generation: u64, item: &str) -> Result<(), String> {
        if self.poll()? || !self.tool_allowed() || generation != self.generation {
            return Err("Input changed · Open tools again".into());
        }
        let edit = self.session.commit();
        self.edit(edit)?;
        if self.preview {
            self.sample.push_str(item);
        } else if let Some(b) = &mut self.backend {
            b.commit_for(generation, item)?;
        } else {
            return Err("Input unavailable".into());
        }
        if self.tools.tab == Tool::Emoji && !self.session.restricted() {
            self.config.record_emoji(item);
            if !self.preview && self.config.save().is_err() {
                self.status = "Emoji inserted · Recent list not saved".into();
            }
        }
        self.tools.close(false);
        Ok(())
    }
    pub(super) fn tools_panel(&mut self, dark: bool, accent: u32, cx: &mut Context<Self>) -> Div {
        let mut tabs = div().flex().flex_wrap().gap_1();
        for (n, (label, tab)) in [
            ("Emoji", Tool::Emoji),
            ("Symbols", Tool::Symbols),
            ("Snippets", Tool::Snippets),
            ("Clipboard", Tool::Clipboard),
        ]
        .into_iter()
        .enumerate()
        {
            tabs = tabs.child(
                keycap(5100 + n, label.into(), self.tools.tab == tab, dark, accent)
                    .debug_selector(|| format!("tab-{label}"))
                    .px_2()
                    .h(gpui::px(44.))
                    .on_click(cx.listener(move |s, _, _, cx| {
                        s.tools.tab = tab;
                        s.tools.job = None;
                        s.tools.proposal = None;
                        s.status.clear();
                        cx.notify();
                    })),
            );
        }
        tabs = tabs.child(
            keycap(5200, "Profiles".into(), false, dark, accent)
                .px_2()
                .h(gpui::px(44.))
                .on_click(cx.listener(|s, _, _, cx| {
                    s.tools.close(false);
                    s.prefs.open_profiles();
                    s.settings = true;
                    cx.notify();
                })),
        );
        if self.preview {
            tabs = tabs.child(
                keycap(5210, "Select".into(), self.keyboard.selecting, dark, accent)
                    .px_2()
                    .h(gpui::px(44.))
                    .on_click(cx.listener(|s, _, _, cx| {
                        s.tools.close(false);
                        s.keyboard.selecting = !s.keyboard.selecting;
                        cx.notify();
                    })),
            );
        }
        let mut pane = div().flex().flex_col().gap_1().flex_1().child(tabs);
        if let Some(b) = &self.backend {
            pane = pane.child(
                div()
                    .text_sm()
                    .child(format!("{} · Selection unavailable", b.capability_notice())),
            );
        }
        if !self.tool_allowed() {
            return pane.child(if self.preview {
                "No system clipboard access in Preview"
            } else if self.session.restricted() {
                "Choose a trusted, non-private field"
            } else {
                "Enable clipboard history in Settings"
            });
        }
        let now = self.tools.now();
        if self.tools.tab == Tool::Clipboard {
            let controls = div()
                .flex()
                .gap_2()
                .child(
                    keycap(5201, "Remember current clip".into(), false, dark, accent)
                        .px_2()
                        .h(gpui::px(44.))
                        .on_click(cx.listener(|s, _, _, cx| {
                            if matches!(s.poll(), Ok(false))
                                && s.tool_allowed()
                                && s.tools.tab == Tool::Clipboard
                            {
                                if let Some(value) = cx.read_from_clipboard().and_then(|v| v.text())
                                {
                                    let now = s.tools.now();
                                    s.tools.history.copy(&s.config, &value, false, now);
                                } else {
                                    s.status = "No text available".into();
                                }
                            } else {
                                s.status = "Clipboard unavailable".into();
                            }
                            cx.notify();
                        })),
                )
                .child(
                    keycap(5202, "Clear".into(), false, dark, accent)
                        .px_2()
                        .h(gpui::px(44.))
                        .on_click(cx.listener(|s, _, _, cx| {
                            s.tools.history.clear();
                            cx.notify();
                        })),
                );
            pane = pane.child(controls);
        }
        if self.tools.tab == Tool::Snippets {
            if self.tools.job.is_some() {
                return pane.child(
                    keycap(5220, "Cancel correction".into(), true, dark, accent)
                        .h(gpui::px(44.))
                        .on_click(cx.listener(|s, _, _, cx| {
                            s.tools.job = None;
                            s.status = "Cancelled".into();
                            cx.notify();
                        })),
                );
            }
            if let Some(text) = self.tools.proposal.clone() {
                let generation = self.generation;
                return pane
                    .child(
                        div()
                            .flex_1()
                            .id("proposal")
                            .overflow_y_scroll()
                            .child(text.clone()),
                    )
                    .child(
                        keycap(5221, "Insert correction".into(), true, dark, accent)
                            .h(gpui::px(44.))
                            .on_click(cx.listener(move |s, _, _, cx| {
                                if let Err(e) = s.insert_item(generation, &text) {
                                    s.status = e;
                                }
                                cx.notify();
                            })),
                    );
            }
            pane = pane.child(
                if !self.preview && self.session.provider_target().is_some() {
                    "Correct sends this snippet to your configured provider · Charges may apply"
                } else {
                    "Correction requires a verified app"
                },
            );
        }
        let query = "";
        let items: Vec<String> = match self.tools.tab {
            Tool::Emoji => self.config.emoji(query),
            Tool::Symbols => self.config.symbols(query),
            Tool::Snippets => self
                .config
                .snippets
                .iter()
                .filter(|(name, value)| name.contains(query) || value.contains(query))
                .map(|(_, value)| value.clone())
                .collect(),
            Tool::Clipboard => self.tools.history.search(&self.config, query, now),
        };
        let mut grid = div()
            .id("items")
            .flex_1()
            .overflow_y_scroll()
            .flex()
            .flex_wrap()
            .gap_1();
        if items.is_empty() {
            grid = grid.child("No saved items");
        }
        for (i, item) in items.into_iter().enumerate() {
            let generation = self.generation;
            let clip = self.tools.tab == Tool::Clipboard;
            let mut tile = div().flex().gap_1();
            if self.tools.tab == Tool::Snippets
                && can_send(
                    self.preview,
                    self.session.provider_target().is_some(),
                    &item,
                )
            {
                let text = item.clone();
                tile = tile.child(
                    keycap(6100 + 2 * i, "Correct".into(), false, dark, accent)
                        .px_2()
                        .h(gpui::px(44.))
                        .on_click(cx.listener(move |s, _, _, cx| {
                            if matches!(s.poll(), Ok(false))
                                && s.generation == generation
                                && s.tools.tab == Tool::Snippets
                                && s.tools.open
                                && s.tools.job.is_none()
                                && s.tool_allowed()
                            {
                                match crate::voice::TextJob::start(
                                    &s.session,
                                    crate::voice::Feature::Correction,
                                    &text,
                                    &crate::voice::Context::default(),
                                ) {
                                    Ok(job) => {
                                        s.tools.job = Some(job);
                                        s.status = "Requesting correction".into();
                                    }
                                    Err(_) => {
                                        s.status = "Check per-app correction permission".into()
                                    }
                                }
                            } else {
                                s.status = "Input changed".into();
                            }
                            cx.notify();
                        })),
                );
            }
            if clip {
                let pinned = self.tools.history.is_pinned(&item);
                let value = item.clone();
                tile = tile.child(
                    keycap(
                        6100 + 2 * i,
                        if pinned { "Unpin" } else { "Pin" }.into(),
                        pinned,
                        dark,
                        accent,
                    )
                    .px_2()
                    .h(gpui::px(44.))
                    .on_click(cx.listener(move |s, _, _, cx| {
                        let now = s.tools.now();
                        if !s.tools.history.pin(&s.config, &value, !pinned, now) {
                            s.status = "Clip unavailable".into();
                        }
                        cx.notify();
                    })),
                );
            }
            let title = if item.chars().count() > 24 {
                format!("{}…", item.chars().take(23).collect::<String>())
            } else {
                item.clone()
            };
            grid = grid.child(
                tile.child(
                    keycap(6101 + 2 * i, title, false, dark, accent)
                        .debug_selector(|| format!("tools-item-{i}"))
                        .min_w(gpui::px(46.))
                        .px_2()
                        .h(gpui::px(46.))
                        .on_click(cx.listener(move |s, _, _, cx| {
                            if let Err(e) = s.insert_item(generation, &item) {
                                s.status = e;
                            }
                            cx.notify();
                        })),
                ),
            );
        }
        pane.child(grid)
    }
}
#[cfg(test)]
mod tests {
    use super::{allow, Tool};
    #[test]
    fn correction_requires_a_verified_live_field_and_explicit_text() {
        assert!(!super::can_send(true, true, "example"));
        assert!(!super::can_send(false, false, "example"));
        assert!(!super::can_send(false, true, "  "));
        assert!(super::can_send(false, true, "example"));
    }
    #[test]
    fn unknown_app_can_only_insert_static_items() {
        assert!(allow(Tool::Emoji, true, true, false));
        assert!(allow(Tool::Symbols, true, true, false));
        assert!(!allow(Tool::Snippets, true, true, false));
        assert!(!allow(Tool::Clipboard, true, false, false));
        assert!(!allow(Tool::Emoji, false, false, true));
    }
}
