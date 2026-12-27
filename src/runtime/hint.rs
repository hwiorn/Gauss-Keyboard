#[derive(Default)]
pub(super) struct Hint {
    generation: Option<u64>,
    sequence: u64,
    current: Option<(String, std::time::Instant)>,
}

impl Hint {
    pub(super) fn observe(&mut self, generation: Option<u64>) -> Option<String> {
        if self.generation != generation {
            self.sequence = self.sequence.wrapping_add(1);
            self.current = None;
            self.generation = generation;
        }
        self.current
            .as_ref()
            .filter(|(_, at)| at.elapsed() < std::time::Duration::from_secs(2))
            .map(|(app, _)| app.clone())
    }
    pub(super) fn ticket(&self) -> String {
        if self.generation.is_some() {
            self.sequence.to_string()
        } else {
            String::new()
        }
    }
    pub(super) fn publish(&mut self, ticket: &str, app: &str) {
        if ticket.is_empty() || ticket != self.ticket() {
            return;
        }
        let app = app.strip_suffix(".desktop").unwrap_or(app);
        self.current = (!app.is_empty()
            && app.len() <= 128
            && app.as_bytes()[0].is_ascii_alphanumeric()
            && app
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || b"._-".contains(&c)))
        .then(|| (app.to_owned(), std::time::Instant::now()));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn stale_focus_replay_and_paths_are_rejected() {
        let mut h = Hint::default();
        h.observe(Some(32));
        let ticket = h.ticket();
        h.publish(&ticket, "org.kde.konsole.desktop");
        assert_eq!(h.observe(Some(32)).as_deref(), Some("org.kde.konsole"));
        h.observe(None);
        h.observe(Some(32));
        h.publish(&ticket, "org.kde.konsole");
        assert!(h.observe(Some(32)).is_none());
        h.publish(&h.ticket(), "private document title");
        assert!(h.observe(Some(32)).is_none());
        h.publish(&h.ticket(), "/secret/path");
        assert!(h.observe(Some(32)).is_none());
    }
}
