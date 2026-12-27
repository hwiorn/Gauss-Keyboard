use super::Wayland;
use wayland_client::Connection;

#[cfg(feature = "x11-input")]
use crate::x11_input::{Focus, XimSession};

#[cfg(feature = "x11-input")]
struct Xim {
    session: XimSession,
    route: Route<Focus>,
}

#[cfg(any(test, feature = "x11-input"))]
struct Route<T> {
    token: Option<T>,
    generation: u64,
}
#[cfg(any(test, feature = "x11-input"))]
impl<T> Default for Route<T> {
    fn default() -> Self {
        Self {
            token: None,
            generation: 0,
        }
    }
}
#[cfg(any(test, feature = "x11-input"))]
impl<T: Copy + Eq> Route<T> {
    fn observe(&mut self, now: Option<T>) {
        if self.token != now {
            self.token = now;
            self.generation = self.generation.wrapping_add(1);
        }
    }
    fn capture(&mut self, now: Option<T>) -> Result<T, String> {
        let prior = self.token;
        self.observe(now);
        now.filter(|_| prior == now)
            .ok_or_else(|| "Missing or changed XIM focus".into())
    }
}

#[cfg(feature = "x11-input")]
impl Xim {
    fn pump(&mut self) -> Result<Option<Focus>, String> {
        self.session
            .pump()
            .inspect_err(|_| self.route.observe(None))
    }
    fn write(&mut self, text: &str, commit: bool) -> Result<(), String> {
        super::check_text(text)?;
        let now = self.pump()?;
        let token = self.route.capture(now)?;
        let sent = if commit {
            self.session.commit(token, text)
        } else {
            self.session.preedit(token, text)
        };
        match sent {
            Ok(true) => Ok(()),
            other => {
                self.route.observe(None);
                Err(other
                    .err()
                    .unwrap_or_else(|| "XIM edit not accepted".into()))
            }
        }
    }
}

enum Driver {
    Wayland(Box<Wayland>),
    #[cfg(feature = "x11-input")]
    Xim(Box<Xim>),
}
pub struct Backend(Driver);
impl Backend {
    pub fn connect() -> Result<Self, String> {
        Wayland::connect().map(|w| Self(Driver::Wayland(Box::new(w))))
    }
    pub fn from_connection(conn: Connection) -> Result<Self, String> {
        Wayland::from_connection(conn).map(|w| Self(Driver::Wayland(Box::new(w))))
    }
    #[cfg(feature = "x11-input")]
    pub fn connect_x11() -> Result<Self, String> {
        Ok(Self(Driver::Xim(Box::new(Xim {
            session: XimSession::connect()?,
            route: Route::default(),
        }))))
    }
    pub fn capability_notice(&self) -> &'static str {
        match &self.0 {
            Driver::Wayland(w) => w.capability_notice(),
            #[cfg(feature = "x11-input")]
            Driver::Xim(_) => "XIM: focused text only; shortcuts and personalization disabled",
        }
    }
    pub fn is_xim(&self) -> bool {
        match &self.0 {
            Driver::Wayland(_) => false,
            #[cfg(feature = "x11-input")]
            Driver::Xim(_) => true,
        }
    }
    pub fn active(&self) -> bool {
        match &self.0 {
            Driver::Wayland(w) => w.active(),
            #[cfg(feature = "x11-input")]
            Driver::Xim(x) => x.route.token.is_some(),
        }
    }
    pub fn sensitive(&self) -> bool {
        match &self.0 {
            Driver::Wayland(w) => w.sensitive(),
            #[cfg(feature = "x11-input")]
            Driver::Xim(_) => true,
        }
    }
    pub fn terminal(&self) -> bool {
        match &self.0 {
            Driver::Wayland(w) => w.terminal(),
            #[cfg(feature = "x11-input")]
            Driver::Xim(_) => false,
        }
    }
    pub fn generation(&self) -> u64 {
        match &self.0 {
            Driver::Wayland(w) => w.generation(),
            #[cfg(feature = "x11-input")]
            Driver::Xim(x) => x.route.generation,
        }
    }
    pub fn poll(&mut self) -> Result<(), String> {
        match &mut self.0 {
            Driver::Wayland(w) => w.poll(),
            #[cfg(feature = "x11-input")]
            Driver::Xim(x) => {
                let now = x.pump()?;
                x.route.observe(now);
                Ok(())
            }
        }
    }
    pub fn preedit(&mut self, text: &str) -> Result<(), String> {
        match &mut self.0 {
            Driver::Wayland(w) => w.preedit(text),
            #[cfg(feature = "x11-input")]
            Driver::Xim(x) => x.write(text, false),
        }
    }
    pub fn commit(&mut self, text: &str) -> Result<(), String> {
        match &mut self.0 {
            Driver::Wayland(w) => w.commit(text),
            #[cfg(feature = "x11-input")]
            Driver::Xim(x) => x.write(text, true),
        }
    }
    pub fn commit_for(&mut self, generation: u64, text: &str) -> Result<(), String> {
        match &mut self.0 {
            Driver::Wayland(w) => w.commit_for(generation, text),
            #[cfg(feature = "x11-input")]
            Driver::Xim(_) => Err("XIM does not authorize this operation".into()),
        }
    }
    pub fn word_before(&self, count: usize) -> Option<&str> {
        match &self.0 {
            Driver::Wayland(w) => w.word_before(count),
            #[cfg(feature = "x11-input")]
            Driver::Xim(_) => None,
        }
    }
    pub fn can_replace(&self) -> bool {
        match &self.0 {
            Driver::Wayland(w) => w.can_replace(),
            #[cfg(feature = "x11-input")]
            Driver::Xim(_) => false,
        }
    }
    pub fn replace_before(&mut self, expected: &str, replacement: &str) -> Result<(), String> {
        match &mut self.0 {
            Driver::Wayland(w) => w.replace_before(expected, replacement),
            #[cfg(feature = "x11-input")]
            Driver::Xim(_) => Err("Atomic replacement unavailable".into()),
        }
    }
    pub fn delete_before(&mut self, expected: &str) -> Result<(), String> {
        match &mut self.0 {
            Driver::Wayland(w) => w.delete_before(expected),
            #[cfg(feature = "x11-input")]
            Driver::Xim(_) => Err("XIM does not authorize this operation".into()),
        }
    }
    pub fn key(&mut self, evdev_key: u32) -> Result<(), String> {
        match &mut self.0 {
            Driver::Wayland(w) => w.key(evdev_key),
            #[cfg(feature = "x11-input")]
            Driver::Xim(_) => Err("XIM does not authorize this operation".into()),
        }
    }
    pub fn chord(&mut self, keys: &[String]) -> Result<(), String> {
        match &mut self.0 {
            Driver::Wayland(w) => w.chord(keys),
            #[cfg(feature = "x11-input")]
            Driver::Xim(_) => Err("XIM does not authorize this operation".into()),
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn scoped_xim_keys_reject_reactivated_or_missing_focus() {
        let mut route = Route::<u64>::default();
        assert!(route.capture(None).is_err());
        assert!(route.capture(Some(1)).is_err());
        let first = route.generation;
        assert_eq!(route.capture(Some(1)), Ok(1));
        assert!(route.capture(Some(2)).is_err());
        assert_ne!(route.generation, first);
        assert!(route.capture(None).is_err());
        assert!(route.capture(Some(2)).is_err());
    }
}
