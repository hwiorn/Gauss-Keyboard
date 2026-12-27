#[cfg(target_os = "linux")]
pub mod backend;
#[cfg(not(target_os = "linux"))]
#[path = "backend_stub.rs"]
pub mod backend;
pub mod conversion;
#[cfg(feature = "gui")]
pub mod desktop;
pub mod dictionary;
pub mod hangul;
pub mod keyboard;
pub mod language;
pub mod layouts;
pub mod locale;
pub mod model;
#[cfg(target_os = "linux")]
pub mod platform;
#[cfg(not(target_os = "linux"))]
pub mod platform {
    pub fn diagnose() -> Result<(), String> {
        Err("Wayland is only supported on Linux".into())
    }
}
pub mod runtime;
pub mod settings;
pub mod voice;

#[cfg(feature = "x11-input")]
pub mod x11_input;
