//! Split panes' looks of their own: colour, texture, or both.

use crate::{Appearance, TextureMode};

/// A pane's own colour starts this strong when the window is untinted.
pub const PANE_TINT_STRENGTH: u8 = 35;

/// Which families a pane owns: the workspace settings and the split.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Routing {
    /// Independent themes: colour and texture are each pane's own.
    pub themes: bool,
    /// Independent textures: each pane gets a pattern of its own.
    pub textures: bool,
    /// Under independent themes, light, dark or dim stays shared.
    pub shared_base: bool,
    /// Both modes serve a split; one pane stands them down.
    pub split: bool,
}

impl Routing {
    /// Whether base and tint are each pane's.
    pub fn colour(self) -> bool {
        self.split && self.themes
    }

    /// Whether texture and its dials are each pane's.
    pub fn texture(self) -> bool {
        self.split && (self.themes || self.textures)
    }

    /// Whether any pane may differ from the window.
    pub fn any(self) -> bool {
        self.texture()
    }

    fn patterns(self) -> bool {
        self.split && self.textures
    }
}

/// Each pane's look while a mode is in effect; others show the window's.
#[derive(Clone, Debug)]
pub struct PaneLooks<K> {
    looks: Vec<(K, Appearance)>,
    /// The panes, and the one in front, at the last reconcile.
    placed: Vec<K>,
    front: Option<K>,
    /// The panes by age, eldest first.
    born: Vec<K>,
    /// The pane the window, and so the interface, wears the look of.
    crown: Option<K>,
}

impl<K> Default for PaneLooks<K> {
    fn default() -> Self {
        Self {
            looks: Vec::new(),
            placed: Vec::new(),
            front: None,
            born: Vec::new(),
            crown: None,
        }
    }
}

impl<K: Copy + PartialEq> PaneLooks<K> {
    /// `pane`'s look as drawn; grain is always the window's.
    pub fn shown(&self, pane: K, global: &Appearance, r: Routing) -> Appearance {
        let mut look = self.get(pane).unwrap_or(*global);
        if !r.colour() {
            copy_colour(&mut look, global);
        } else if r.shared_base {
            look.base = global.base;
        }
        if !r.texture() {
            copy_texture(&mut look, global);
        }
        look.noise = global.noise;
        look.noise_intensity = global.noise_intensity;
        look
    }

    /// Lands an edit of `pane`'s look, each family where it is owned.
    pub fn edit(&mut self, pane: K, global: &mut Appearance, r: Routing, after: Appearance) {
        let mut look = self.shown(pane, global, r);
        if r.colour() {
            // A shared base switch is the window's, so every pane follows.
            if r.shared_base {
                global.base = after.base;
            }
            copy_colour(&mut look, &after);
        } else {
            copy_colour(global, &after);
        }
        if r.texture() {
            copy_texture(&mut look, &after);
        } else {
            copy_texture(global, &after);
        }
        global.noise = after.noise;
        global.noise_intensity = after.noise_intensity;
        if r.any() {
            look.sanitize();
            self.set(pane, look);
            // The crowned pane's look is the window's too.
            if self.crown == Some(pane) {
                *global = self.shown(pane, global, r);
            }
        }
        global.sanitize();
    }

    /// Lands an edit of the window's look: the crowned pane's, while split.
    pub fn edit_window(&mut self, global: &mut Appearance, r: Routing, after: Appearance) {
        match self.crown.filter(|_| r.any()) {
            Some(crown) => self.edit(crown, global, r, after),
            None => {
                *global = after;
                global.sanitize();
            }
        }
    }

    /// The pane whose look the window wears, while panes have their own.
    pub fn crowned(&self) -> Option<K> {
        self.crown
    }

    /// Follows this frame's routing and panes from the last frame's.
    pub fn reconcile(
        &mut self,
        (was, now): (Routing, Routing),
        (placed, active): (&[K], K),
        global: &mut Appearance,
        random: &mut impl FnMut() -> f64,
    ) {
        let before = std::mem::replace(&mut self.placed, placed.to_vec());
        let front = self.front.replace(active);
        self.born.retain(|k| placed.contains(k));
        for &k in placed {
            if !self.born.contains(&k) {
                self.born.push(k);
            }
        }
        if was.split && !now.split {
            // The survivor's look becomes the window's.
            if let (true, Some(&survivor)) = (was.any(), placed.first()) {
                *global = self.shown(survivor, global, was);
            }
            self.crown = None;
            self.looks.clear();
            return;
        }
        if !now.any() {
            self.crown = None;
            self.looks.clear();
            return;
        }
        self.looks.retain(|(k, _)| placed.contains(k));
        // The pane in front keeps its look; one born now defers to its elder.
        let elder = |k: &K| before.contains(k) && placed.contains(k);
        let keeper = [Some(active), front]
            .into_iter()
            .flatten()
            .find(elder)
            .or_else(|| placed.iter().copied().find(elder))
            .unwrap_or(active);
        let mut enabled = false;
        if now.colour() && !was.colour() {
            self.enable_colours(placed, keeper, global, random);
            enabled = true;
        }
        if now.patterns() && !was.patterns() {
            self.enable_patterns(placed, keeper, global, random);
            enabled = true;
        } else if was.patterns() && !now.patterns() {
            for (_, look) in &mut self.looks {
                copy_texture(look, global);
            }
        }
        self.coronate(keeper, global, now);
        if enabled {
            return;
        }
        let from = self.shown(keeper, global, now);
        for &pane in placed.iter().filter(|k| !before.contains(k)) {
            let look = self.distinct_look(from, global, now, random);
            self.set(pane, look);
        }
    }

    /// Crowns the keeper when none is, the eldest when the crowned closed.
    fn coronate(&mut self, keeper: K, global: &mut Appearance, r: Routing) {
        if self.crown.is_some_and(|c| self.placed.contains(&c)) {
            return;
        }
        let heir = match self.crown {
            Some(_) => self.born.first().copied().unwrap_or(keeper),
            None => keeper,
        };
        self.crown = Some(heir);
        // The window, and the interface with it, takes on the heir's look.
        *global = self.shown(heir, global, r);
    }

    fn get(&self, pane: K) -> Option<Appearance> {
        self.looks.iter().find(|(k, _)| *k == pane).map(|(_, a)| *a)
    }

    fn set(&mut self, pane: K, look: Appearance) {
        match self.looks.iter_mut().find(|(k, _)| *k == pane) {
            Some((_, a)) => *a = look,
            None => self.looks.push((pane, look)),
        }
    }

    /// The keeper shows the window's colour; every other pane its own.
    fn enable_colours(
        &mut self,
        placed: &[K],
        keeper: K,
        global: &Appearance,
        random: &mut impl FnMut() -> f64,
    ) {
        // Old colours would otherwise count as taken.
        for (_, look) in &mut self.looks {
            copy_colour(look, global);
        }
        for &pane in placed {
            let from = self.get(pane).unwrap_or(*global);
            let look = if pane == keeper {
                from
            } else {
                self.distinct_colour(from, global, random)
            };
            self.set(pane, look);
        }
    }

    /// Every pane gets a texture unlike the others'; the keeper keeps one.
    fn enable_patterns(
        &mut self,
        placed: &[K],
        keeper: K,
        global: &Appearance,
        random: &mut impl FnMut() -> f64,
    ) {
        let mut taken = vec![global.texture];
        for &pane in placed {
            let mut look = self.get(pane).unwrap_or(*global);
            copy_texture(&mut look, global);
            if pane != keeper || look.texture == TextureMode::None {
                look.texture = distinct_texture(&taken, random());
                taken.push(look.texture);
            }
            self.set(pane, look);
        }
    }

    /// A new pane's look: `from` with what the modes make distinct.
    fn distinct_look(
        &self,
        from: Appearance,
        global: &Appearance,
        r: Routing,
        random: &mut impl FnMut() -> f64,
    ) -> Appearance {
        let mut look = if r.colour() {
            self.distinct_colour(from, global, random)
        } else {
            from
        };
        if r.patterns() {
            let mut taken: Vec<TextureMode> = self.looks.iter().map(|(_, a)| a.texture).collect();
            taken.push(global.texture);
            look.texture = distinct_texture(&taken, random());
        }
        look.sanitize();
        look
    }

    /// `from` tinted with a hue unlike every pane's and the window's.
    fn distinct_colour(
        &self,
        from: Appearance,
        global: &Appearance,
        random: &mut impl FnMut() -> f64,
    ) -> Appearance {
        let mut taken: Vec<u16> = self
            .looks
            .iter()
            .filter(|(_, a)| a.has_tint())
            .map(|(_, a)| a.tint_hue)
            .collect();
        if global.has_tint() {
            taken.push(global.tint_hue);
        }
        let mut look = from;
        look.tint_hue = distinct_hue(&taken, random());
        if !look.has_tint() {
            look.tint_strength = PANE_TINT_STRENGTH;
        }
        look.sanitize();
        look
    }
}

fn copy_colour(dst: &mut Appearance, src: &Appearance) {
    dst.base = src.base;
    dst.tint_hue = src.tint_hue;
    dst.tint_strength = src.tint_strength;
}

fn copy_texture(dst: &mut Appearance, src: &Appearance) {
    dst.texture = src.texture;
    dst.texture_opacity = src.texture_opacity;
    dst.texture_scale = src.texture_scale;
}

/// A hue in the middle half of the widest gap between `taken` hues.
fn distinct_hue(taken: &[u16], random: f64) -> u16 {
    let random = random.clamp(0.0, 1.0);
    let mut hues: Vec<f64> = taken.iter().map(|h| f64::from(h % 360)).collect();
    hues.sort_by(f64::total_cmp);
    hues.dedup();
    let (Some(&first), Some(&last)) = (hues.first(), hues.last()) else {
        return ((random * 360.0) as u16) % 360;
    };
    let (mut start, mut gap) = (last, first + 360.0 - last);
    for pair in hues.windows(2) {
        if let [a, b] = *pair
            && b - a > gap
        {
            (start, gap) = (a, b - a);
        }
    }
    let hue = start + gap * (0.25 + 0.5 * random);
    (hue.round() as u16) % 360
}

/// A painted texture not in `taken`, or any painted one if none is left.
fn distinct_texture(taken: &[TextureMode], random: f64) -> TextureMode {
    let painted = TextureMode::ALL
        .into_iter()
        .filter(|m| *m != TextureMode::None);
    let free: Vec<TextureMode> = painted.clone().filter(|m| !taken.contains(m)).collect();
    let pool = if free.is_empty() {
        painted.collect()
    } else {
        free
    };
    let pick = (random.clamp(0.0, 1.0) * pool.len() as f64) as usize;
    pool.get(pick.min(pool.len().saturating_sub(1)))
        .copied()
        .unwrap_or(TextureMode::Paper)
}

#[cfg(test)]
mod tests;
