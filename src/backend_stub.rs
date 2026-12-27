//! Minimal non-Linux `Backend` stub so pure-Rust core and `gauss-mobile-ffi`
//! cross-compile cleanly to iOS/iPadOS/macOS without pulling Wayland crates.

pub struct Backend;

impl Backend {
    pub fn active(&self) -> bool {
        false
    }

    pub fn generation(&self) -> u64 {
        0
    }

    pub fn sensitive(&self) -> bool {
        true
    }

    pub fn terminal(&self) -> bool {
        false
    }

    pub fn is_xim(&self) -> bool {
        false
    }

    pub fn can_replace(&self) -> bool {
        false
    }

    pub fn poll(&mut self) -> Result<(), String> {
        Ok(())
    }

    pub fn commit(&mut self, _text: &str) -> Result<(), String> {
        Err("Wayland backend is unavailable on this platform".into())
    }

    pub fn preedit(&mut self, _text: &str) -> Result<(), String> {
        Err("Wayland backend is unavailable on this platform".into())
    }

    pub fn key(&mut self, _code: u32) -> Result<(), String> {
        Err("Wayland backend is unavailable on this platform".into())
    }

    pub fn chord(&mut self, _keys: &[String]) -> Result<(), String> {
        Err("Wayland backend is unavailable on this platform".into())
    }

    pub fn replace_before(&mut self, _before: &str, _after: &str) -> Result<(), String> {
        Err("Wayland backend is unavailable on this platform".into())
    }

    pub fn word_before(&self, _count: usize) -> Option<&str> {
        None
    }
}
