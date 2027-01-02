//! Split panes' looks of their own: colour, texture, or both.

use crate::{Appearance, BackdropChoice, OverlayMode};

/// A pane's own colour starts this strong when the window is untinted.
pub const PANE_TINT_STRENGTH: u8 = 35;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Routing {
    /// Independent themes: colour and texture are each pane's own.
    pub themes: bool,
    /// Independent overlays: each pane gets a pattern of its own.
    pub overlays: bool,
    /// Independent backdrops: each pane gets a picture of its own.
    pub backdrops: bool,
    /// One picture spans every pane, aligned to the window.
    pub backdrop_window: bool,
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

    /// Whether overlay and its dials are each pane's.
    pub fn overlay(self) -> bool {
        self.split && (self.themes || self.overlays)
    }

    /// Whether any pane may differ from the window.
    pub fn any(self) -> bool {
        self.overlay() || self.backdrop()
    }

    /// Whether the backdrop picture is each pane's own.
    pub fn backdrop(self) -> bool {
        self.backdrops()
    }

    fn overlays(self) -> bool {
        self.split && self.overlays
    }

    fn backdrops(self) -> bool {
        self.split && self.backdrops && !self.backdrop_window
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
    /// `pane`'s look as drawn; linked dims use its own theme surface.
    /// Grain is always the window's.
    pub fn shown(&self, pane: K, global: &Appearance, r: Routing) -> Appearance {
        self.shown_edit(pane, global, r)
    }

    /// `pane`'s look with the shared dim selection intact for editing.
    pub fn shown_edit(&self, pane: K, global: &Appearance, r: Routing) -> Appearance {
        let mut look = self.get(pane).unwrap_or(*global);
        if !r.colour() {
            copy_colour(&mut look, global);
        } else if r.shared_base {
            look.base = global.base;
        }
        if !r.overlay() {
            copy_overlay(&mut look, global);
        }
        if !r.backdrop() {
            copy_backdrop(&mut look, global);
        }
        look.noise = global.noise;
        look.noise_intensity = global.noise_intensity;
        look.backdrop_dim_follow_theme = global.backdrop_dim_follow_theme;
        look.backdrop_dim_color = if look.backdrop_dim_follow_theme {
            look.ui_tokens().surface
        } else {
            global.resolved_backdrop_dim_color()
        };
        look.backdrop_dim_strength = global.backdrop_dim_strength;
        copy_treatment(&mut look, global);
        look
    }

    /// Lands an edit of `pane`'s look, each family where it is owned.
    pub fn edit(&mut self, pane: K, global: &mut Appearance, r: Routing, after: Appearance) {
        let mut look = self.shown_edit(pane, global, r);
        if r.colour() {
            // A shared base switch is the window's, so every pane follows.
            if r.shared_base {
                global.base = after.base;
            }
            copy_colour(&mut look, &after);
        } else {
            copy_colour(global, &after);
        }
        if r.overlay() {
            copy_overlay(&mut look, &after);
        } else {
            copy_overlay(global, &after);
        }
        if r.backdrop() {
            copy_backdrop(&mut look, &after);
        } else {
            copy_backdrop(global, &after);
        }
        global.noise = after.noise;
        global.noise_intensity = after.noise_intensity;
        global.backdrop_dim_color = after.backdrop_dim_color;
        global.backdrop_dim_follow_theme = after.backdrop_dim_follow_theme;
        global.backdrop_dim_strength = after.backdrop_dim_strength;
        copy_treatment(&mut look, &after);
        copy_treatment(global, &after);
        if r.any() {
            look.sanitize();
            self.set(pane, look);
            // The crowned pane's look is the window's too.
            if self.crown == Some(pane) {
                *global = self.shown_edit(pane, global, r);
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

    /// Clears `choice` from the global look and every stored pane look.
    ///
    /// The crowned pane remains the source of the window's backdrop when split
    /// routing owns that family; all other appearance fields stay as they were.
    pub fn clear_backdrop(
        &mut self,
        choice: BackdropChoice,
        global: &mut Appearance,
        r: Routing,
    ) -> bool {
        let mut changed = false;
        if global.backdrop == choice {
            global.backdrop = BackdropChoice::None;
            changed = true;
        }
        for (_, look) in &mut self.looks {
            if look.backdrop == choice {
                look.backdrop = BackdropChoice::None;
                changed = true;
            }
        }
        if changed && let Some(crown) = self.crown.filter(|_| r.any()) {
            let shown = self.shown_edit(crown, global, r);
            if global.backdrop != shown.backdrop || global.backdrop_ui != shown.backdrop_ui {
                global.backdrop = shown.backdrop;
                global.backdrop_ui = shown.backdrop_ui;
                changed = true;
            }
        }
        changed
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
                *global = self.shown_edit(survivor, global, was);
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
        if now.overlays() && !was.overlays() {
            self.enable_patterns(placed, keeper, global, random);
            enabled = true;
        } else if was.overlays() && !now.overlays() {
            for (_, look) in &mut self.looks {
                copy_overlay(look, global);
            }
        }
        if now.backdrops() && !was.backdrops() {
            self.enable_backdrops(placed, keeper, global, random);
            enabled = true;
        } else if was.backdrops() && !now.backdrops() {
            for (_, look) in &mut self.looks {
                copy_backdrop(look, global);
            }
        }
        self.coronate(keeper, global, now);
        if enabled {
            return;
        }
        let from = self.shown_edit(keeper, global, now);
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
        *global = self.shown_edit(heir, global, r);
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
        let mut taken = vec![global.overlay];
        for &pane in placed {
            let mut look = self.get(pane).unwrap_or(*global);
            copy_overlay(&mut look, global);
            if pane != keeper || look.overlay == OverlayMode::None {
                look.overlay = distinct_overlay(&taken, random());
                taken.push(look.overlay);
            }
            self.set(pane, look);
        }
    }

    /// The keeper keeps the window's picture; others get unlike ones.
    fn enable_backdrops(
        &mut self,
        placed: &[K],
        keeper: K,
        global: &Appearance,
        random: &mut impl FnMut() -> f64,
    ) {
        let mut taken = vec![global.backdrop];
        for &pane in placed {
            let mut look = self.get(pane).unwrap_or(*global);
            if pane == keeper {
                taken.push(look.backdrop);
            } else {
                look.backdrop = distinct_backdrop(&taken, random());
                taken.push(look.backdrop);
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
        if r.overlays() {
            let mut taken: Vec<OverlayMode> = self.looks.iter().map(|(_, a)| a.overlay).collect();
            taken.push(global.overlay);
            look.overlay = distinct_overlay(&taken, random());
        }
        if r.backdrops() {
            let mut taken: Vec<BackdropChoice> =
                self.looks.iter().map(|(_, a)| a.backdrop).collect();
            taken.push(global.backdrop);
            look.backdrop = distinct_backdrop(&taken, random());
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

fn copy_overlay(dst: &mut Appearance, src: &Appearance) {
    dst.overlay = src.overlay;
    dst.overlay_opacity = src.overlay_opacity;
    dst.overlay_scale = src.overlay_scale;
}

fn copy_backdrop(dst: &mut Appearance, src: &Appearance) {
    dst.backdrop = src.backdrop;
    dst.backdrop_ui = src.backdrop_ui;
}

/// Readability and cutouts belong to the window, never a pane.
fn copy_treatment(dst: &mut Appearance, src: &Appearance) {
    dst.backdrop_readability = src.backdrop_readability;
    dst.backdrop_shadow_color = src.backdrop_shadow_color;
    dst.backdrop_stroke_color = src.backdrop_stroke_color;
    dst.backdrop_stroke_size = src.backdrop_stroke_size;
    dst.cut_pdf_images = src.cut_pdf_images;
    dst.knock_pictures = src.knock_pictures;
    dst.knock_comics = src.knock_comics;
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

/// A bundled picture not in `taken`, or any bundled one if none is left.
fn distinct_backdrop(taken: &[BackdropChoice], random: f64) -> BackdropChoice {
    let all: Vec<BackdropChoice> = (0..crate::BUILTINS.len())
        .map(|i| BackdropChoice::Builtin(i as u16))
        .collect();
    let free: Vec<BackdropChoice> = all.iter().copied().filter(|b| !taken.contains(b)).collect();
    let pool = if free.is_empty() { all } else { free };
    let pick = (random.clamp(0.0, 1.0) * pool.len() as f64) as usize;
    pool.get(pick.min(pool.len().saturating_sub(1)))
        .copied()
        .unwrap_or(BackdropChoice::Builtin(0))
}

/// A painted texture not in `taken`, or any painted one if none is left.
fn distinct_overlay(taken: &[OverlayMode], random: f64) -> OverlayMode {
    let painted = OverlayMode::ALL
        .into_iter()
        .filter(|m| *m != OverlayMode::None);
    let free: Vec<OverlayMode> = painted.clone().filter(|m| !taken.contains(m)).collect();
    let pool = if free.is_empty() {
        painted.collect()
    } else {
        free
    };
    let pick = (random.clamp(0.0, 1.0) * pool.len() as f64) as usize;
    pool.get(pick.min(pool.len().saturating_sub(1)))
        .copied()
        .unwrap_or(OverlayMode::Paper1)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{BaseMode, NoiseMode};

    const SPLIT: Routing = Routing {
        themes: true,
        overlays: false,
        backdrops: false,
        backdrop_window: false,
        shared_base: false,
        split: true,
    };

    const PICKS: Routing = Routing {
        themes: false,
        overlays: false,
        backdrops: true,
        backdrop_window: false,
        shared_base: false,
        split: true,
    };

    fn gap(a: u16, b: u16) -> u16 {
        let d = a.abs_diff(b) % 360;
        d.min(360 - d)
    }

    fn fixed(r: f64) -> impl FnMut() -> f64 {
        move || r
    }

    fn split(r: Routing, global: &mut Appearance) -> PaneLooks<u8> {
        let mut looks = PaneLooks::default();
        let one = Routing { split: false, ..r };
        looks.reconcile((one, one), (&[1], 1), global, &mut fixed(0.5));
        looks.reconcile((one, r), (&[1, 2], 2), global, &mut fixed(0.5));
        looks
    }

    #[test]
    fn shared_pictures_ignore_themes_and_edits_stay_in_their_owner() {
        let shared_routing = Routing {
            split: true,
            ..SPLIT
        };
        assert!(!shared_routing.backdrop());
        assert!(shared_routing.any(), "theme-only panes still keep looks");
        let own_routing = Routing {
            backdrops: true,
            ..SPLIT
        };
        assert!(own_routing.backdrop());

        let global = Appearance {
            backdrop: crate::BackdropChoice::Builtin(1),
            backdrop_ui: true,
            ..Appearance::default()
        };
        let mut looks = PaneLooks::<u8>::default();
        looks.set(
            3,
            Appearance {
                backdrop: crate::BackdropChoice::Builtin(2),
                backdrop_ui: false,
                ..Appearance::default()
            },
        );
        let shared = looks.shown(3, &global, shared_routing);
        assert_eq!(shared.backdrop, crate::BackdropChoice::Builtin(1));
        assert!(shared.backdrop_ui);
        let own = looks.shown(3, &global, own_routing);
        assert_eq!(own.backdrop, crate::BackdropChoice::Builtin(2));
        assert!(!own.backdrop_ui);

        // Shared edits change the window; independent edits stay on the pane.
        let mut global = global;
        let edited = Appearance {
            backdrop: crate::BackdropChoice::Builtin(3),
            ..Appearance::default()
        };
        looks.edit(3, &mut global, shared_routing, edited);
        assert_eq!(global.backdrop, crate::BackdropChoice::Builtin(3));
        assert_eq!(
            looks.shown(3, &global, shared_routing).backdrop,
            crate::BackdropChoice::Builtin(3)
        );
        let edited = Appearance {
            backdrop: crate::BackdropChoice::Builtin(0),
            ..Appearance::default()
        };
        looks.edit(3, &mut global, own_routing, edited);
        assert_eq!(
            looks.shown(3, &global, own_routing).backdrop,
            crate::BackdropChoice::Builtin(0)
        );
        assert_eq!(global.backdrop, crate::BackdropChoice::Builtin(3));
    }

    #[test]
    fn clearing_a_custom_backdrop_touches_every_stored_look_only() {
        let choice = crate::BackdropChoice::Custom(7);
        let mut global = Appearance {
            backdrop: choice,
            backdrop_ui: true,
            ..Appearance::default()
        };
        let mut looks = PaneLooks::<u8> {
            crown: Some(1),
            ..Default::default()
        };
        looks.set(
            1,
            Appearance {
                backdrop: choice,
                backdrop_ui: true,
                ..Appearance::default()
            },
        );
        looks.set(
            2,
            Appearance {
                backdrop: choice,
                ..Appearance::default()
            },
        );
        looks.set(
            3,
            Appearance {
                backdrop: crate::BackdropChoice::Builtin(2),
                ..Appearance::default()
            },
        );

        assert!(looks.clear_backdrop(choice, &mut global, PICKS));
        assert_eq!(global.backdrop, crate::BackdropChoice::None);
        for pane in [1, 2] {
            assert_eq!(
                looks.shown(pane, &global, PICKS).backdrop,
                crate::BackdropChoice::None
            );
        }
        assert_eq!(
            looks.shown(3, &global, PICKS).backdrop,
            crate::BackdropChoice::Builtin(2),
            "an unrelated pane picture is not changed"
        );
        assert!(
            !looks.clear_backdrop(choice, &mut global, PICKS),
            "a repeated clear is quiet"
        );
    }

    #[test]
    fn clearing_a_non_crowned_pane_picture_preserves_the_window_picture() {
        let choice = crate::BackdropChoice::Custom(7);
        let mut global = Appearance {
            backdrop: crate::BackdropChoice::Builtin(1),
            ..Appearance::default()
        };
        let mut looks = PaneLooks::<u8> {
            crown: Some(1),
            ..Default::default()
        };
        looks.set(
            1,
            Appearance {
                backdrop: crate::BackdropChoice::Builtin(1),
                ..Appearance::default()
            },
        );
        looks.set(
            2,
            Appearance {
                backdrop: choice,
                ..Appearance::default()
            },
        );

        assert!(looks.clear_backdrop(choice, &mut global, PICKS));
        assert_eq!(global.backdrop, crate::BackdropChoice::Builtin(1));
        assert_eq!(
            looks.shown(2, &global, PICKS).backdrop,
            crate::BackdropChoice::None
        );
    }

    #[test]
    fn any_hue_when_nothing_is_taken() {
        assert_eq!(distinct_hue(&[], 0.0), 0);
        assert_eq!(distinct_hue(&[], 0.5), 180);
        assert!(distinct_hue(&[], 1.0) < 360);
    }

    #[test]
    fn a_new_hue_lands_well_away_from_every_taken_one() {
        for r in [0.0, 0.3, 0.7, 1.0] {
            let h = distinct_hue(&[10], r);
            assert!(gap(h, 10) >= 90, "{h} too near 10");
            let taken = [0, 120, 240];
            let h = distinct_hue(&taken, r);
            assert!(taken.iter().all(|t| gap(h, *t) >= 30), "{h} near {taken:?}");
        }
    }

    #[test]
    fn a_new_texture_is_painted_and_unlike_the_taken() {
        let taken = [OverlayMode::None, OverlayMode::Grid, OverlayMode::Paper1];
        for r in [0.0, 0.5, 1.0] {
            let t = distinct_overlay(&taken, r);
            assert!(!taken.contains(&t), "{t:?} repeats");
        }
        let all = OverlayMode::ALL;
        assert_ne!(distinct_overlay(&all, 1.0), OverlayMode::None);
    }

    #[test]
    fn a_split_born_with_themes_on_colours_the_new_pane_only() {
        let mut global = Appearance::default();
        let looks = split(SPLIT, &mut global);
        assert_eq!(
            looks.shown(1, &global, SPLIT),
            global,
            "the elder keeps the look"
        );
        let two = looks.shown(2, &global, SPLIT);
        assert_eq!(two.tint_strength, PANE_TINT_STRENGTH);
        assert_eq!(two.base, global.base);
    }

    #[test]
    fn grain_and_unowned_families_are_the_window_s() {
        let r = Routing {
            themes: false,
            overlays: true,
            ..SPLIT
        };
        let mut global = Appearance::default();
        let mut looks = split(r, &mut global);
        let two = looks.shown(2, &global, r);
        assert_ne!(two.overlay, OverlayMode::None, "a pattern of its own");
        let mut after = two;
        after.base = BaseMode::Dark;
        after.overlay_scale = 200;
        after.noise = NoiseMode::Static;
        looks.edit(2, &mut global, r, after);
        assert_eq!(global.base, BaseMode::Dark, "colour is the window's here");
        assert_eq!(global.noise, NoiseMode::Static, "grain is always shared");
        assert_eq!(global.overlay_scale, 100, "the texture stayed the pane's");
        assert_eq!(looks.shown(1, &global, r).noise, NoiseMode::Static);
        assert_eq!(looks.shown(2, &global, r).overlay_scale, 200);
    }

    #[test]
    fn readability_and_cutouts_are_the_window_s() {
        let mut global = Appearance {
            backdrop: crate::BackdropChoice::Builtin(1),
            ..Appearance::default()
        };
        let mut looks = split(PICKS, &mut global);
        let mut after = looks.shown(2, &global, PICKS);
        after.backdrop_readability = crate::BackdropReadability::Shadow;
        after.backdrop_stroke_size = 4;
        after.cut_pdf_images = true;
        after.knock_pictures = false;
        looks.edit(2, &mut global, PICKS, after);
        assert_eq!(
            global.backdrop_readability,
            crate::BackdropReadability::Shadow
        );
        assert_eq!(global.backdrop_stroke_size, 4);
        assert!(global.cut_pdf_images);
        assert!(!global.knock_pictures);
        assert_eq!(
            looks.shown(1, &global, PICKS).backdrop_readability,
            crate::BackdropReadability::Shadow,
            "the other pane follows"
        );
        assert!(!looks.shown(2, &global, PICKS).knock_pictures);
    }

    #[test]
    fn a_shared_base_switch_moves_every_pane() {
        let r = Routing {
            shared_base: true,
            ..SPLIT
        };
        let mut global = Appearance::default();
        let mut looks = split(r, &mut global);
        let mut after = looks.shown(2, &global, r);
        after.base = BaseMode::Dim;
        after.tint_hue = 300;
        looks.edit(2, &mut global, r, after);
        assert_eq!(looks.shown(1, &global, r).base, BaseMode::Dim);
        assert_eq!(looks.shown(2, &global, r).tint_hue, 300);
        assert_ne!(global.tint_hue, 300, "the hue stayed the pane's");
    }

    #[test]
    fn closing_to_one_pane_promotes_the_survivor_s_look() {
        let mut global = Appearance::default();
        let mut looks = split(SPLIT, &mut global);
        let two = looks.shown(2, &global, SPLIT);
        let one = Routing {
            split: false,
            ..SPLIT
        };
        looks.reconcile((SPLIT, one), (&[2], 2), &mut global, &mut fixed(0.5));
        assert_eq!(global, two);
        assert_eq!(looks.shown(2, &global, one), two);
    }

    #[test]
    fn the_window_wears_the_first_pane_s_look_as_it_changes() {
        let mut global = Appearance::default();
        let mut looks = split(SPLIT, &mut global);
        assert_eq!(looks.crowned(), Some(1), "the pane split from");
        let mut dark = looks.shown(1, &global, SPLIT);
        dark.base = BaseMode::Dark;
        looks.edit(1, &mut global, SPLIT, dark);
        assert_eq!(global.base, BaseMode::Dark, "the interface follows it");
        let mut light = looks.shown(2, &global, SPLIT);
        light.base = BaseMode::Light;
        looks.edit(2, &mut global, SPLIT, light);
        assert_eq!(global.base, BaseMode::Dark, "not another pane");
        let mut dim = global;
        dim.base = BaseMode::Dim;
        looks.edit_window(&mut global, SPLIT, dim);
        assert_eq!(looks.shown(1, &global, SPLIT).base, BaseMode::Dim);
        assert_eq!(looks.shown(2, &global, SPLIT).base, BaseMode::Light);
    }

    #[test]
    fn closing_the_crowned_pane_crowns_the_eldest_left() {
        let mut global = Appearance::default();
        let mut looks = split(SPLIT, &mut global);
        let all = [1, 2, 3];
        looks.reconcile((SPLIT, SPLIT), (&all, 3), &mut global, &mut fixed(0.5));
        let two = looks.shown(2, &global, SPLIT);
        looks.reconcile((SPLIT, SPLIT), (&[2, 3], 3), &mut global, &mut fixed(0.5));
        assert_eq!(looks.crowned(), Some(2));
        assert_eq!(global, two, "the window wears the heir's look");
        assert_eq!(looks.shown(2, &global, SPLIT), two);
        assert_ne!(looks.shown(3, &global, SPLIT), two, "the other keeps its");
    }

    #[test]
    fn enabling_in_a_split_crowns_the_front_pane() {
        let off = Routing {
            themes: false,
            ..SPLIT
        };
        let mut global = Appearance::default();
        let mut looks = PaneLooks::default();
        let placed = [1, 2, 3];
        looks.reconcile((off, off), (&placed, 2), &mut global, &mut fixed(0.5));
        looks.reconcile((off, SPLIT), (&placed, 2), &mut global, &mut fixed(0.5));
        assert_eq!(looks.crowned(), Some(2));
        assert_eq!(global, Appearance::default(), "its look was the window's");
    }

    #[test]
    fn turning_themes_off_shows_the_window_s_look_again() {
        let mut global = Appearance::default();
        let mut looks = split(SPLIT, &mut global);
        let off = Routing {
            themes: false,
            ..SPLIT
        };
        looks.reconcile((SPLIT, off), (&[1, 2], 2), &mut global, &mut fixed(0.5));
        assert_eq!(looks.shown(2, &global, off), global);
        assert_eq!(global, Appearance::default(), "nothing promoted");
    }

    #[test]
    fn enabling_in_a_split_keeps_the_front_pane_and_spreads_the_rest() {
        let off = Routing {
            themes: false,
            ..SPLIT
        };
        let mut global = Appearance {
            tint_strength: 50,
            tint_hue: 30,
            ..Appearance::default()
        };
        let mut looks = PaneLooks::default();
        let placed = [1, 2, 3];
        looks.reconcile((off, off), (&placed, 2), &mut global, &mut fixed(0.5));
        looks.reconcile((off, SPLIT), (&placed, 2), &mut global, &mut fixed(0.5));
        assert_eq!(looks.shown(2, &global, SPLIT), global);
        let (one, three) = (
            looks.shown(1, &global, SPLIT),
            looks.shown(3, &global, SPLIT),
        );
        assert_eq!(one.tint_strength, 50, "a tinted window keeps its strength");
        for h in [one.tint_hue, three.tint_hue] {
            assert!(gap(h, 30) >= 30, "{h} near the window's 30");
        }
        assert!(gap(one.tint_hue, three.tint_hue) >= 30);
    }

    #[test]
    fn enabling_overlays_paints_every_pane_unlike_the_others() {
        let r = Routing {
            themes: false,
            overlays: true,
            ..SPLIT
        };
        let off = Routing {
            overlays: false,
            ..r
        };
        let placed = [1, 2, 3];
        for (window, r0) in [(OverlayMode::None, 0.0), (OverlayMode::Grid, 0.9)] {
            let mut global = Appearance {
                overlay: window,
                ..Appearance::default()
            };
            let mut looks = PaneLooks::default();
            looks.reconcile((off, off), (&placed, 2), &mut global, &mut fixed(r0));
            looks.reconcile((off, r), (&placed, 2), &mut global, &mut fixed(r0));
            let shown = placed.map(|k| looks.shown(k, &global, r).overlay);
            assert!(!shown.contains(&OverlayMode::None), "{window:?}: {shown:?}");
            let mut unique = shown.to_vec();
            unique.sort_by_key(|m| *m as u8);
            unique.dedup();
            assert_eq!(unique.len(), 3, "{window:?}: {shown:?}");
            if window != OverlayMode::None {
                assert_eq!(shown.get(1), Some(&window), "the front pane keeps its");
            }
        }
    }

    #[test]
    fn a_pane_split_later_gets_a_colour_of_its_own() {
        let mut global = Appearance::default();
        let mut looks = split(SPLIT, &mut global);
        looks.reconcile(
            (SPLIT, SPLIT),
            (&[1, 2, 3], 3),
            &mut global,
            &mut fixed(0.5),
        );
        let hues: Vec<u16> = [2, 3]
            .map(|k| looks.shown(k, &global, SPLIT).tint_hue)
            .into();
        assert!(
            hues.windows(2)
                .all(|w| matches!(*w, [a, b] if gap(a, b) >= 30))
        );
        looks.reconcile((SPLIT, SPLIT), (&[1, 3], 3), &mut global, &mut fixed(0.5));
        assert_eq!(
            looks.shown(2, &global, SPLIT),
            global,
            "a closed pane is forgotten"
        );
    }

    #[test]
    fn enabling_backdrops_gives_every_pane_a_picture_of_its_own() {
        let off = Routing {
            backdrops: false,
            ..PICKS
        };
        let mut global = Appearance {
            backdrop: BackdropChoice::Builtin(0),
            ..Appearance::default()
        };
        let mut looks = PaneLooks::<u8>::default();
        let placed = [1, 2, 3];
        looks.reconcile((off, off), (&placed, 2), &mut global, &mut fixed(0.3));
        looks.reconcile((off, PICKS), (&placed, 2), &mut global, &mut fixed(0.3));
        let shown: Vec<BackdropChoice> = placed
            .map(|k| looks.shown(k, &global, PICKS).backdrop)
            .to_vec();
        assert_eq!(
            shown[1],
            BackdropChoice::Builtin(0),
            "front keeps window pic"
        );
        assert!(shown.iter().all(|b| b.is_some()), "{shown:?}");
        let mut unique = shown.clone();
        unique.sort_by_key(|b| format!("{b:?}"));
        unique.dedup();
        assert_eq!(unique.len(), 3, "{shown:?}");
    }

    #[test]
    fn a_pane_opened_later_gets_a_picture_of_its_own() {
        let mut global = Appearance {
            backdrop: BackdropChoice::Builtin(4),
            ..Appearance::default()
        };
        let mut looks = split(PICKS, &mut global);
        looks.reconcile(
            (PICKS, PICKS),
            (&[1, 2, 3], 3),
            &mut global,
            &mut fixed(0.5),
        );
        let three = looks.shown(3, &global, PICKS).backdrop;
        let one = looks.shown(1, &global, PICKS).backdrop;
        assert!(matches!(three, BackdropChoice::Builtin(_)), "{three:?}");
        assert_ne!(three, one, "the new pane differs from the elder");
        assert_ne!(three, BackdropChoice::Builtin(4), "and from the window");
    }

    #[test]
    fn one_picture_for_all_panes_shows_the_window_s() {
        let r = Routing {
            backdrop_window: true,
            ..PICKS
        };
        assert!(!r.backdrop());
        let global = Appearance {
            backdrop: BackdropChoice::Builtin(1),
            ..Appearance::default()
        };
        let mut looks = PaneLooks::<u8>::default();
        looks.set(
            2,
            Appearance {
                backdrop: BackdropChoice::Builtin(3),
                ..Appearance::default()
            },
        );
        assert_eq!(
            looks.shown(2, &global, r).backdrop,
            BackdropChoice::Builtin(1),
            "the window pic covers every pane"
        );
    }

    #[test]
    fn closing_to_one_pane_promotes_the_survivor_s_picture() {
        let mut global = Appearance {
            backdrop: BackdropChoice::Builtin(0),
            ..Appearance::default()
        };
        let mut looks = split(PICKS, &mut global);
        let mut after = looks.shown(2, &global, PICKS);
        after.backdrop = BackdropChoice::Builtin(2);
        looks.edit(2, &mut global, PICKS, after);
        let one = Routing {
            split: false,
            ..PICKS
        };
        looks.reconcile((PICKS, one), (&[2], 2), &mut global, &mut fixed(0.5));
        assert_eq!(global.backdrop, BackdropChoice::Builtin(2));
        assert_eq!(
            looks.shown(2, &global, one).backdrop,
            BackdropChoice::Builtin(2)
        );
    }

    #[test]
    fn the_dim_is_always_the_windows() {
        let mut global = Appearance {
            backdrop_dim_color: crate::Rgb(10, 20, 30),
            backdrop_dim_strength: 40,
            ..Appearance::default()
        };
        let mut looks = PaneLooks::<u8>::default();
        looks.set(
            2,
            Appearance {
                backdrop_dim_color: crate::Rgb(1, 2, 3),
                backdrop_dim_strength: 90,
                ..Appearance::default()
            },
        );
        let shown = looks.shown(2, &global, PICKS);
        assert_eq!(shown.backdrop_dim_color, crate::Rgb(10, 20, 30));
        assert_eq!(shown.backdrop_dim_strength, 40);
        let mut after = shown;
        after.backdrop_dim_strength = 70;
        looks.edit(2, &mut global, PICKS, after);
        assert_eq!(global.backdrop_dim_strength, 70);
        assert_eq!(looks.shown(2, &global, PICKS).backdrop_dim_strength, 70);
    }

    #[test]
    fn the_dim_theme_link_is_shared_and_can_be_released() {
        let mut global = Appearance {
            backdrop_dim_strength: 40,
            ..Appearance::default()
        };
        let surface = global.ui_tokens().surface;
        global.select_theme_backdrop_dim(surface);
        let mut looks = PaneLooks::<u8>::default();
        looks.set(
            2,
            Appearance {
                backdrop_dim_color: crate::Rgb(1, 2, 3),
                ..Appearance::default()
            },
        );
        let editing = looks.shown_edit(2, &global, PICKS);
        assert!(editing.backdrop_dim_follow_theme);
        assert_eq!(editing.backdrop_dim_color, surface);

        let mut after = editing;
        after.select_backdrop_dim_color(crate::Rgb(7, 8, 9));
        looks.edit(2, &mut global, PICKS, after);
        assert!(!global.backdrop_dim_follow_theme);
        assert_eq!(global.backdrop_dim_color, crate::Rgb(7, 8, 9));
        assert!(
            !looks
                .shown_edit(2, &global, PICKS)
                .backdrop_dim_follow_theme
        );

        let mut relinked = looks.shown_edit(2, &global, PICKS);
        let window_surface = global.ui_tokens().surface;
        relinked.select_theme_backdrop_dim(window_surface);
        looks.edit(2, &mut global, PICKS, relinked);
        assert!(global.backdrop_dim_follow_theme);
        assert_eq!(global.backdrop_dim_color, window_surface);
    }

    #[test]
    fn drawn_panes_resolve_their_own_linked_dim_surface() {
        let mut global = Appearance {
            base: BaseMode::Dark,
            backdrop_dim_strength: 40,
            ..Appearance::default()
        };
        let window_surface = global.ui_tokens().surface;
        global.select_theme_backdrop_dim(window_surface);
        let pane = Appearance {
            base: BaseMode::Light,
            tint_hue: 200,
            tint_strength: 80,
            ..Appearance::default()
        };
        let pane_surface = pane.ui_tokens().surface;
        assert_ne!(pane_surface, window_surface);
        let mut looks = PaneLooks::<u8>::default();
        looks.set(2, pane);

        let drawn = looks.shown(2, &global, SPLIT);
        assert_eq!(drawn.ui_tokens().surface, pane_surface);
        assert_eq!(drawn.resolved_backdrop_dim_color(), pane_surface);
        assert_eq!(drawn.backdrop_dim_color, pane_surface);
        let [r, g, b, a] = drawn.backdrop_dim();
        assert_eq!([r, g, b], pane_surface.to_unit());
        assert_eq!(a, 0.4);
        assert!(drawn.backdrop_dim_follow_theme);
        assert_eq!(global.resolved_backdrop_dim_color(), window_surface);
    }

    #[test]
    fn a_new_picture_is_bundled_and_unlike_the_taken() {
        let taken = [
            BackdropChoice::None,
            BackdropChoice::Builtin(0),
            BackdropChoice::Builtin(1),
        ];
        for r in [0.0, 0.5, 1.0] {
            let b = distinct_backdrop(&taken, r);
            assert!(matches!(b, BackdropChoice::Builtin(_)), "{b:?} bundled");
            assert!(!taken.contains(&b), "{b:?} repeats");
        }
        let all: Vec<BackdropChoice> = (0..crate::BUILTINS.len())
            .map(|i| BackdropChoice::Builtin(i as u16))
            .collect();
        assert!(distinct_backdrop(&all, 1.0).is_some());
    }
}
