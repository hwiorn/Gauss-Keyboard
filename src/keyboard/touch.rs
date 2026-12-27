use super::{Key, Keyboard, LayoutMode};
use std::collections::{BTreeMap, VecDeque};
use std::hash::{DefaultHasher, Hash, Hasher};

const MAX_CONTEXTS: usize = 64;
const OUTLIER_LIMIT: f32 = 0.40;
const MAX_MEAN: f32 = 0.25;
const MIN_VAR: f32 = 0.04;
const MAX_VAR: f32 = 0.36;
const DEFAULT_VAR: f32 = 0.16;
const INNER_CORE_LOCK: f32 = 0.45;
const MAX_VORONOI_SHIFT: f32 = 0.25;
const NEIGHBOR_RADIUS: f32 = 1.6;
const LM_LAMBDA: f32 = 0.65;
const LM_CLAMP: f32 = 2.25;

pub type PriorFn<'a> = &'a dyn Fn(&[char]) -> Vec<(char, f32)>;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Context {
    device_language: u64,
    mode: LayoutMode,
    portrait: bool,
    glide: bool,
    right: bool,
}

#[derive(Clone, Debug)]
struct KeyStats {
    mx: f32,
    my: f32,
    vx: f32,
    vy: f32,
    count: u16,
}

impl Default for KeyStats {
    fn default() -> Self {
        Self {
            mx: 0.0,
            my: 0.0,
            vx: DEFAULT_VAR,
            vy: DEFAULT_VAR,
            count: 0,
        }
    }
}

impl KeyStats {
    fn update(&mut self, dx: f32, dy: f32) {
        self.count = self.count.saturating_add(1).min(512);
        let alpha = (1.0 / f32::from(self.count)).max(0.08);
        self.mx = (self.mx + alpha * (dx - self.mx)).clamp(-MAX_MEAN, MAX_MEAN);
        self.my = (self.my + alpha * (dy - self.my)).clamp(-MAX_MEAN, MAX_MEAN);
        let rx = dx - self.mx;
        let ry = dy - self.my;
        self.vx = (self.vx + alpha * (rx * rx - self.vx)).clamp(MIN_VAR, MAX_VAR);
        self.vy = (self.vy + alpha * (ry * ry - self.vy)).clamp(MIN_VAR, MAX_VAR);
    }
}

#[derive(Clone, Debug, Default)]
struct Profile {
    global: KeyStats,
    per_key: BTreeMap<char, KeyStats>,
}

/// Per-context, per-key spatial calibration. Never stores raw tap history or typed text.
#[derive(Clone, Debug, Default)]
pub(super) struct Calibration {
    active: Option<u64>,
    profiles: VecDeque<(Context, Profile)>,
}

pub(super) fn trainable(key: &Key) -> bool {
    !key.suggestion && key.label.chars().count() == 1 && key.label.starts_with(char::is_alphabetic)
}

fn key_char(key: &Key) -> Option<char> {
    let mut chars = key.label.chars();
    let ch = chars.next()?;
    (chars.next().is_none() && ch.is_alphabetic()).then_some(ch)
}

fn dist_to_rect(x: f32, y: f32, key: &Key) -> (f32, f32) {
    let dx = if x < key.x {
        key.x - x
    } else if x > key.x + key.width {
        x - (key.x + key.width)
    } else {
        0.0
    };
    let dy = if y < key.y {
        key.y - y
    } else if y > key.y + key.height {
        y - (key.y + key.height)
    } else {
        0.0
    };
    (dx, dy)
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
        let Some(ch) = key_char(key) else {
            return;
        };
        let dx = (x - key.x) / key.width - 0.5;
        let dy = (y - key.y) / key.height - 0.5;
        if dx.abs() > OUTLIER_LIMIT
            || dy.abs() > OUTLIER_LIMIT
            || !dx.is_finite()
            || !dy.is_finite()
        {
            return;
        }
        let profiles = &mut self.calibration.profiles;
        let mut profile = profiles
            .iter()
            .position(|(c, _)| *c == context)
            .and_then(|i| profiles.remove(i))
            .map(|(_, p)| p)
            .unwrap_or_default();
        profile.global.update(dx, dy);
        profile.per_key.entry(ch).or_default().update(dx, dy);
        if profiles.len() >= MAX_CONTEXTS {
            profiles.pop_front();
        }
        profiles.push_back((context, profile));
    }

    /// Resolve a tap using per-key spatial calibration + optional dynamic invisible
    /// hit-target expansion from next-character LM priors. Visible key rects never move.
    pub fn resolve_tap(
        &self,
        keys: &[Key],
        width: f32,
        height: f32,
        x: f32,
        y: f32,
        prior_fn: Option<PriorFn<'_>>,
    ) -> Option<usize> {
        let raw = |px: f32, py: f32| {
            keys.iter()
                .position(|p| px >= p.x && px < p.x + p.width && py >= p.y && py < p.y + p.height)
        };
        let raw_idx = raw(x, y)?;
        let raw_key = &keys[raw_idx];
        // 1. Trainable-Only Gate: never warp control/modifier/digit/punctuation keys.
        if !trainable(raw_key) || self.symbols {
            return Some(raw_idx);
        }

        let context = self.context(width, height, x);
        let profile = context.and_then(|ctx| {
            self.calibration
                .profiles
                .iter()
                .rev()
                .find(|(c, _)| *c == ctx)
                .map(|(_, p)| p)
        });

        // 2. 45% Inner Core Lock: if tap lands inside the inner 45% core of raw_key,
        //    bypass LM warping (lambda = 0) and respect direct user intent.
        let core_x = ((x - (raw_key.x + 0.5 * raw_key.width)) / (0.5 * raw_key.width)).abs();
        let core_y = ((y - (raw_key.y + 0.5 * raw_key.height)) / (0.5 * raw_key.height)).abs();
        let in_inner_core = core_x.max(core_y) <= INNER_CORE_LOCK;
        if profile.is_none() && (prior_fn.is_none() || in_inner_core) {
            return Some(raw_idx);
        }

        // Collect spatial neighbors within 1.6 * raw_key.width on the same split panel.
        let radius = NEIGHBOR_RADIUS * raw_key.width;
        let radius_sq = radius * radius;
        let raw_right =
            self.mode == LayoutMode::Split && !self.glide_pad && raw_key.x >= width * 0.5;
        let mut neighbors: Vec<(usize, char)> = Vec::with_capacity(8);
        for (i, k) in keys.iter().enumerate() {
            let Some(ch) = key_char(k) else {
                continue;
            };
            if self.mode == LayoutMode::Split && !self.glide_pad {
                let k_right = k.x >= width * 0.5;
                if k_right != raw_right {
                    continue;
                }
            }
            let cx = k.x + 0.5 * k.width;
            let cy = k.y + 0.5 * k.height;
            let d2 = (x - cx) * (x - cx) + (y - cy) * (y - cy);
            if i == raw_idx || d2 <= radius_sq {
                neighbors.push((i, ch));
            }
        }
        if neighbors.len() <= 1 {
            return Some(raw_idx);
        }

        let use_lm = !in_inner_core && prior_fn.is_some();
        let priors: Vec<(char, f32)> = if use_lm {
            let chars: Vec<char> = neighbors.iter().map(|&(_, c)| c).collect();
            prior_fn.map(|f| f(&chars)).unwrap_or_default()
        } else {
            Vec::new()
        };
        let p_ref = 1.0 / (neighbors.len() as f32);

        let mut best_idx = raw_idx;
        let mut best_score = f32::NEG_INFINITY;
        for (idx, ch) in neighbors {
            let k = &keys[idx];
            // 3. 25% Max Voronoi Shift: never let a neighbor steal a tap that is more than
            //    25% of raw_key's width/height away from that neighbor's boundary.
            if idx != raw_idx {
                let (bdx, bdy) = dist_to_rect(x, y, k);
                if bdx > MAX_VORONOI_SHIFT * raw_key.width
                    || bdy > MAX_VORONOI_SHIFT * raw_key.height
                {
                    continue;
                }
            }
            let stats = profile
                .and_then(|p| {
                    p.per_key
                        .get(&ch)
                        .filter(|s| s.count >= 3)
                        .or_else(|| (p.global.count >= 4).then_some(&p.global))
                })
                .cloned()
                .unwrap_or_default();
            let cx = k.x + k.width * (0.5 + stats.mx);
            let cy = k.y + k.height * (0.5 + stats.my);
            let dx = (x - cx) / k.width;
            let dy = (y - cy) / k.height;
            let sx = stats.vx.sqrt();
            let sy = stats.vy.sqrt();
            let spatial = -0.5 * ((dx / sx).powi(2) + (dy / sy).powi(2)) - (sx * sy).ln();
            let lm = if use_lm {
                let p_k = priors
                    .iter()
                    .find(|&&(c, _)| c == ch)
                    .map_or(p_ref, |&(_, p)| p)
                    .max(1e-6);
                LM_LAMBDA * (p_k.ln() - p_ref.ln()).clamp(-LM_CLAMP, LM_CLAMP)
            } else {
                0.0
            };
            let score = spatial + lm;
            if score > best_score {
                best_score = score;
                best_idx = idx;
            }
        }
        Some(best_idx)
    }

    pub(super) fn locate(
        &self,
        keys: &[Key],
        width: f32,
        height: f32,
        x: f32,
        y: f32,
    ) -> Option<usize> {
        self.resolve_tap(keys, width, height, x, y, None)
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
        for (_, p) in kb.calibration.profiles {
            assert!(p.global.mx.abs() <= MAX_MEAN && p.global.my.abs() <= MAX_MEAN);
            assert!((MIN_VAR..=MAX_VAR).contains(&p.global.vx));
            assert!((MIN_VAR..=MAX_VAR).contains(&p.global.vy));
        }
    }

    #[test]
    fn per_key_ema_converges_rejects_outliers_and_respects_privacy() {
        let mut kb = Keyboard::default();
        kb.set_touch_context("panel", "en", false);
        let keys = kb.keys(1000., 500.);
        let key_e = keys.iter().find(|k| k.label == "e").unwrap().clone();

        // Outlier (> 0.40 key width) must be rejected completely
        kb.learn(
            &key_e,
            1000.,
            500.,
            key_e.x + key_e.width * 0.99,
            key_e.y + key_e.height * 0.5,
        );
        assert!(kb.calibration.profiles.is_empty());

        // Valid consistent right-offset taps (+0.20) converge per-key mx toward +0.20
        for _ in 0..12 {
            kb.learn(
                &key_e,
                1000.,
                500.,
                key_e.x + key_e.width * 0.70,
                key_e.y + key_e.height * 0.50,
            );
        }
        let (_, prof) = kb.calibration.profiles.back().unwrap();
        let stats = prof.per_key.get(&'e').unwrap();
        assert!(stats.mx > 0.12 && stats.mx <= MAX_MEAN, "mx={}", stats.mx);
        assert!((MIN_VAR..=MAX_VAR).contains(&stats.vx));

        // Private context disables learning completely (no mutation)
        let before = stats.count;
        kb.set_touch_context("panel", "en", true);
        kb.learn(
            &key_e,
            1000.,
            500.,
            key_e.x + key_e.width * 0.50,
            key_e.y + key_e.height * 0.50,
        );
        let (_, prof_after) = kb.calibration.profiles.back().unwrap();
        assert_eq!(prof_after.per_key.get(&'e').unwrap().count, before);
    }

    #[test]
    fn dynamic_hit_expansion_warps_border_but_respects_inner_core_and_control_keys() {
        let kb = Keyboard::default();
        let keys = kb.keys(1000., 500.);
        let idx_e = keys.iter().position(|k| k.label == "e").unwrap();
        let idx_r = keys.iter().position(|k| k.label == "r").unwrap();
        let key_r = &keys[idx_r];

        // Strong LM prior favoring 'e' over 'r' (e.g. after prefix "th")
        let prior = |cands: &[char]| -> Vec<(char, f32)> {
            cands
                .iter()
                .map(|&c| (c, if c == 'e' { 0.92 } else { 0.01 }))
                .collect()
        };

        // Tap just inside 'r''s left border (8% inside 'r', adjacent to 'e') -> expands to 'e'
        let border_x = key_r.x + key_r.width * 0.08;
        let mid_y = key_r.y + key_r.height * 0.50;
        assert_eq!(
            kb.resolve_tap(&keys, 1000., 500., border_x, mid_y, Some(&prior)),
            Some(idx_e)
        );

        // Tap inside 'r''s 45% inner core -> NEVER hijacked by 'e'
        let core_x = key_r.x + key_r.width * 0.50;
        assert_eq!(
            kb.resolve_tap(&keys, 1000., 500., core_x, mid_y, Some(&prior)),
            Some(idx_r)
        );

        // Space/Backspace control keys are NEVER warped
        let idx_space = keys.iter().position(|k| k.label == "Space").unwrap();
        let key_space = &keys[idx_space];
        assert_eq!(
            kb.resolve_tap(
                &keys,
                1000.,
                500.,
                key_space.x + 2.0,
                key_space.y + 2.0,
                Some(&prior)
            ),
            Some(idx_space)
        );
    }
}
