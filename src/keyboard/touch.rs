use super::{Key, Keyboard, LayoutMode};
use std::collections::VecDeque;
use std::hash::{DefaultHasher, Hash, Hasher};

const MAX_CONTEXTS: usize = 64;
const MAX_OFFSET: f32 = 0.15;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Context {
    device_language: u64,
    mode: LayoutMode,
    portrait: bool,
    glide: bool,
    right: bool,
}

#[derive(Clone, Debug, Default)]
struct Offset {
    x: f32,
    y: f32,
    count: u8,
}

/// Keep only a normalized, per-context aggregate. No sample history or typed keys.
#[derive(Clone, Debug, Default)]
pub(super) struct Calibration {
    active: Option<u64>,
    profiles: VecDeque<(Context, Offset)>,
}

fn trainable(key: &Key) -> bool {
    !key.suggestion && key.label.chars().count() == 1 && key.label.starts_with(char::is_alphabetic)
}

impl Keyboard {
    pub fn set_touch_context(&mut self, device: &str, language: &str, private: bool) {
        self.calibration.active = if private || device.is_empty() || language.is_empty() {
            None
        } else {
            let mut h = DefaultHasher::new();
            (device, language).hash(&mut h);
            Some(h.finish())
        };
    }

    pub fn reset_calibration(&mut self) {
        self.calibration.profiles.clear();
    }

    fn context(&self, width: f32, height: f32, x: f32) -> Option<Context> {
        Some(Context {
            device_language: self.calibration.active?,
            mode: self.mode,
            portrait: height > width,
            glide: self.glide_pad,
            right: self.mode == LayoutMode::Split && !self.glide_pad && x >= width * 0.5,
        })
    }

    pub(super) fn learn(&mut self, key: &Key, width: f32, height: f32, x: f32, y: f32) {
        let Some(context) = self.context(width, height, x) else {
            return;
        };
        if !trainable(key) || self.symbols {
            return;
        }
        let dx = (x - key.x) / key.width - 0.5;
        let dy = (y - key.y) / key.height - 0.5;
        if dx.abs() > 0.35 || dy.abs() > 0.35 || !dx.is_finite() || !dy.is_finite() {
            return;
        }
        let profiles = &mut self.calibration.profiles;
        let mut offset = profiles
            .iter()
            .position(|(c, _)| *c == context)
            .and_then(|i| profiles.remove(i))
            .map(|(_, o)| o)
            .unwrap_or_default();
        offset.count = (offset.count + 1).min(16);
        let weight = 1. / f32::from(offset.count);
        offset.x = (offset.x + weight * (dx - offset.x)).clamp(-MAX_OFFSET, MAX_OFFSET);
        offset.y = (offset.y + weight * (dy - offset.y)).clamp(-MAX_OFFSET, MAX_OFFSET);
        if profiles.len() >= MAX_CONTEXTS {
            profiles.pop_front();
        }
        profiles.push_back((context, offset));
    }

    pub(super) fn locate(
        &self,
        keys: &[Key],
        width: f32,
        height: f32,
        x: f32,
        y: f32,
    ) -> Option<usize> {
        let raw = |x: f32, y: f32| {
            keys.iter()
                .position(|p| x >= p.x && x < p.x + p.width && y >= p.y && y < p.y + p.height)
        };
        let index = raw(x, y)?;
        let key = &keys[index];
        if !trainable(key) || self.symbols {
            return Some(index);
        }
        let Some(context) = self.context(width, height, x) else {
            return Some(index);
        };
        let Some((_, offset)) = self
            .calibration
            .profiles
            .iter()
            .rev()
            .find(|(c, o)| *c == context && o.count >= 4)
        else {
            return Some(index);
        };
        // Never expand a letter target into a control or bridge the gap between panels.
        let adjusted = x - key.width * offset.x;
        if self.context(width, height, adjusted) != Some(context) {
            return Some(index);
        }
        raw(adjusted, y - key.height * offset.y)
            .filter(|i| trainable(&keys[*i]))
            .or(Some(index))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn learning_is_bounded_and_does_not_overwrite_geometry() {
        let mut kb = Keyboard::default();
        let key = kb
            .keys(1000., 500.)
            .into_iter()
            .find(|k| k.label == "q")
            .unwrap();
        for i in 0..100 {
            kb.set_touch_context("panel", &format!("lang-{i}"), false);
            kb.learn(
                &key,
                1000.,
                500.,
                key.x + key.width * 0.8,
                key.y + key.height * 0.2,
            );
        }
        assert_eq!(kb.calibration.profiles.len(), MAX_CONTEXTS);
        for (_, o) in kb.calibration.profiles {
            assert!(o.x.abs() <= MAX_OFFSET && o.y.abs() <= MAX_OFFSET);
        }
    }
}
