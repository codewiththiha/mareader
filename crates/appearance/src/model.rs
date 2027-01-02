//! Field names and defaults match mareader, so its saved presets load.

use serde::{Deserialize, Serialize};

use crate::Rgb;

/// The strength at which the tint is whole; more adds nothing.
pub const FULL_TINT: u8 = 50;

/// The structural half of a look: the filter family and blend direction.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum BaseMode {
    /// Page untouched, textures multiply.
    #[default]
    Light,
    /// Page inverted, textures screen.
    Dark,
    /// Page dimmed but not inverted: figures keep their real colours.
    Dim,
    /// Pitch black paper: pages inverted fully, their paper crushed to black.
    Black,
}

impl BaseMode {
    pub const ALL: [Self; 4] = [Self::Light, Self::Dark, Self::Dim, Self::Black];

    pub fn label(self) -> &'static str {
        match self {
            Self::Light => "Light",
            Self::Dark => "Dark",
            Self::Dim => "Dim",
            Self::Black => "Black",
        }
    }

    /// Dim reads the dark UI palette even though its page is not inverted.
    pub fn is_dark(self) -> bool {
        matches!(self, Self::Dark | Self::Dim | Self::Black)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum OverlayMode {
    #[default]
    None,
    #[serde(alias = "paper", alias = "real paper", alias = "real_paper")]
    Paper1,
    Paper2,
    Lined,
    Grid,
    Dotted,
}

impl OverlayMode {
    pub const ALL: [Self; 6] = [
        Self::None,
        Self::Paper1,
        Self::Paper2,
        Self::Lined,
        Self::Grid,
        Self::Dotted,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::None => "None",
            Self::Paper1 => "Paper 1",
            Self::Paper2 => "Paper 2",
            Self::Lined => "Lined",
            Self::Grid => "Grid",
            Self::Dotted => "Dotted",
        }
    }
}

/// Film grain: off, still, or crawling in eight steps.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum NoiseMode {
    #[default]
    Off,
    Static,
    Animated,
}

/// The backdrop picture behind a pane's pages: none, bundled, or the user's.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BackdropChoice {
    #[default]
    None,
    /// An index into [`crate::backdrop::BUILTINS`].
    Builtin(u16),
    /// A picture imported into the state folder's `backdrops` (see ui-egui).
    Custom(u32),
}

impl BackdropChoice {
    pub fn is_some(self) -> bool {
        !matches!(self, Self::None)
    }

    /// The bundled picture's slug, for options and shot harnesses.
    pub fn slug(self) -> Option<&'static str> {
        match self {
            Self::Builtin(i) => crate::backdrop::BUILTINS
                .get(usize::from(i))
                .map(|b| b.slug),
            _ => None,
        }
    }

    /// The bundled picture named `slug`, as a choice.
    pub fn builtin_by_slug(slug: &str) -> Option<Self> {
        crate::backdrop::BUILTINS
            .iter()
            .position(|b| b.slug == slug)
            .map(|i| Self::Builtin(i as u16))
    }
}

/// A complete look: what a preset stores.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Appearance {
    pub base: BaseMode,
    /// Degrees on the sRGB hue circle, 0..360.
    pub tint_hue: u16,
    /// 0..=100; 0 short-circuits every tint path.
    pub tint_strength: u8,
    #[serde(alias = "texture")]
    pub overlay: OverlayMode,
    /// 0..=100.
    #[serde(alias = "texture_opacity")]
    pub overlay_opacity: u8,
    /// Percent of the natural pitch, 25..=400.
    #[serde(alias = "texture_scale")]
    pub overlay_scale: u16,
    /// The picture behind the pages; overlays still draw over it.
    #[serde(default)]
    pub backdrop: BackdropChoice,
    /// The chosen picture also sits behind the interface's own surfaces.
    #[serde(default)]
    pub backdrop_ui: bool,
    /// How glyphs stay readable over a backdrop picture.
    #[serde(default)]
    pub backdrop_readability: BackdropReadability,
    /// The shadow's shade under glyphs, `#rrggbb`.
    #[serde(default)]
    pub backdrop_shadow_color: Rgb,
    /// The stroke's shade around glyphs, `#rrggbb`.
    #[serde(default)]
    pub backdrop_stroke_color: Rgb,
    /// The stroke's width over the picture, in pixels.
    #[serde(default = "default_stroke_size")]
    pub backdrop_stroke_size: u8,
    /// The tint laid over backdrop pictures, `#rrggbb`.
    #[serde(default)]
    pub backdrop_dim_color: Rgb,
    /// Whether the dim colour follows this look's current theme surface.
    /// Older saves have no marker and therefore keep their fixed RGB colour.
    #[serde(default)]
    pub backdrop_dim_follow_theme: bool,
    /// 0..=100; 0 leaves backdrop pictures undimmed.
    #[serde(default)]
    pub backdrop_dim_strength: u8,
    /// Whether PDF pictures also cut out in Mode 2; glyphs always do.
    #[serde(default)]
    pub cut_pdf_images: bool,
    /// Whether book pictures knock out over the backdrop picture.
    #[serde(default = "default_true")]
    pub knock_pictures: bool,
    /// Whether comics knock out over the backdrop picture.
    #[serde(default = "default_true")]
    pub knock_comics: bool,
    pub noise: NoiseMode,
    /// 0..=100.
    pub noise_intensity: u8,
}

/// How glyphs stay readable over a backdrop picture.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum BackdropReadability {
    /// Ink as-is; the picture may fight it.
    None,
    /// Ink recoloured per pixel to pass on the picture.
    #[default]
    Repaint,
    /// Themed ink over a soft shadow.
    Shadow,
    /// Themed ink inside a coloured outline.
    Stroke,
}

impl BackdropReadability {
    /// Every mode, in chooser order.
    pub const ALL: [Self; 4] = [Self::None, Self::Repaint, Self::Shadow, Self::Stroke];

    /// The knock sentinel band: repaint 0, shadow 1, stroke 2, none 3.
    pub fn band(self) -> f32 {
        match self {
            Self::Repaint => 0.0,
            Self::Shadow => 1.0,
            Self::Stroke => 2.0,
            Self::None => 3.0,
        }
    }

    /// The chooser's name for this mode.
    pub fn label(self) -> &'static str {
        match self {
            Self::None => "None",
            Self::Repaint => "Repaint",
            Self::Shadow => "Shadow",
            Self::Stroke => "Stroke",
        }
    }

    /// The chooser name; Repaint is presented as Adaptive ink.
    pub fn label_for(self, _picture: bool) -> &'static str {
        match self {
            Self::Repaint => "Adaptive ink",
            _ => self.label(),
        }
    }
}

/// The smallest saved backdrop stroke width, in pixels.
pub const BACKDROP_STROKE_SIZE_MIN: u8 = 1;
/// The largest saved backdrop stroke width, in pixels.
pub const BACKDROP_STROKE_SIZE_MAX: u8 = 16;

fn default_stroke_size() -> u8 {
    2
}

fn default_true() -> bool {
    true
}

impl Default for Appearance {
    fn default() -> Self {
        Self {
            base: BaseMode::Light,
            tint_hue: 34,
            tint_strength: 0,
            overlay: OverlayMode::None,
            overlay_opacity: 90,
            overlay_scale: 100,
            backdrop: BackdropChoice::None,
            backdrop_ui: false,
            backdrop_readability: BackdropReadability::Repaint,
            backdrop_shadow_color: Rgb(0, 0, 0),
            backdrop_stroke_color: Rgb(0, 0, 0),
            backdrop_stroke_size: 2,
            backdrop_dim_color: Rgb(0, 0, 0),
            backdrop_dim_follow_theme: false,
            backdrop_dim_strength: 0,
            cut_pdf_images: false,
            knock_pictures: true,
            knock_comics: true,
            noise: NoiseMode::Off,
            noise_intensity: 25,
        }
    }
}

impl Appearance {
    /// Clamps every dial into range; call after deserialising user data.
    pub fn sanitize(&mut self) {
        self.tint_hue %= 360;
        self.tint_strength = self.tint_strength.min(100);
        self.overlay_opacity = self.overlay_opacity.min(100);
        self.overlay_scale = self.overlay_scale.clamp(25, 400);
        self.backdrop_stroke_size = self
            .backdrop_stroke_size
            .clamp(BACKDROP_STROKE_SIZE_MIN, BACKDROP_STROKE_SIZE_MAX);
        if self.backdrop_dim_follow_theme {
            // Persist the current surface while Theme is linked.
            self.backdrop_dim_color = self.resolved_backdrop_dim_color();
        }
        self.backdrop_dim_strength = self.backdrop_dim_strength.min(100);
        self.noise_intensity = self.noise_intensity.min(100);
        if let BackdropChoice::Builtin(i) = self.backdrop
            && usize::from(i) >= crate::backdrop::BUILTINS.len()
        {
            self.backdrop = BackdropChoice::None;
        }
    }

    /// The selected fixed colour, or this look's theme surface while linked.
    pub fn resolved_backdrop_dim_color(&self) -> Rgb {
        if self.backdrop_dim_follow_theme {
            self.ui_tokens().surface
        } else {
            self.backdrop_dim_color
        }
    }

    /// Selects a fixed dim colour, breaking any Theme link.
    pub fn select_backdrop_dim_color(&mut self, color: Rgb) {
        self.backdrop_dim_color = color;
        self.backdrop_dim_follow_theme = false;
    }

    /// Selects the Theme dim colour and keeps it linked to later surface edits.
    pub fn select_theme_backdrop_dim(&mut self, surface: Rgb) {
        self.backdrop_dim_color = surface;
        self.backdrop_dim_follow_theme = true;
    }

    /// The dim as the shader reads it: shade 0..1 plus strength 0..1.
    pub fn backdrop_dim(&self) -> [f32; 4] {
        let [r, g, b] = self.resolved_backdrop_dim_color().to_unit();
        [r, g, b, f32::from(self.backdrop_dim_strength) / 100.0]
    }

    /// Whether the Text ink dial reaches the page: Repaint overrides it.
    pub fn ink_enabled(&self, pdf_mode2: bool) -> bool {
        !(self.backdrop_readability == BackdropReadability::Repaint
            && (self.backdrop.is_some() || pdf_mode2))
    }

    pub fn has_tint(&self) -> bool {
        self.tint_strength > 0
    }

    /// The tint's effect, 0..=1. Full effect lands at FULL_TINT.
    pub fn tint_amount(&self) -> f64 {
        (f64::from(self.tint_strength) / f64::from(FULL_TINT)).min(1.0)
    }

    /// Whether going to `to` is a jump worth easing, not a dial's step.
    pub fn leaps_to(&self, to: &Self) -> bool {
        let hue = self.tint_hue.abs_diff(to.tint_hue) % 360;
        let tinted = self.has_tint() && to.has_tint();
        self.base != to.base
            || self.overlay != to.overlay
            || self.backdrop != to.backdrop
            || self.noise != to.noise
            || self.tint_strength.abs_diff(to.tint_strength) >= LEAP_STRENGTH
            || (tinted && hue.min(360 - hue) >= LEAP_HUE)
    }
}

/// Smaller moves than these are a dial's steps.
const LEAP_STRENGTH: u8 = 15;
const LEAP_HUE: u16 = 30;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn picks_leap_and_dial_steps_do_not() {
        let a = Appearance {
            tint_strength: 30,
            ..Appearance::default()
        };
        let step = Appearance {
            tint_hue: a.tint_hue + 5,
            tint_strength: 32,
            overlay_scale: 150,
            ..a
        };
        assert!(!a.leaps_to(&step), "a slider's step");
        let dark = Appearance {
            base: BaseMode::Dark,
            ..a
        };
        let swatch = Appearance { tint_hue: 200, ..a };
        let grid = Appearance {
            overlay: OverlayMode::Grid,
            ..a
        };
        for to in [dark, swatch, grid] {
            assert!(a.leaps_to(&to), "{to:?}");
        }
        let across_zero = Appearance { tint_hue: 350, ..a };
        let near = Appearance { tint_hue: 5, ..a };
        assert!(!across_zero.leaps_to(&near), "15 degrees round the circle");
    }

    #[test]
    fn sanitize_clamps_every_range() {
        let mut a = Appearance {
            tint_hue: 725,
            tint_strength: 200,
            overlay_opacity: 240,
            overlay_scale: 5000,
            noise_intensity: 199,
            backdrop_stroke_size: 200,
            ..Default::default()
        };
        a.sanitize();
        assert_eq!(
            (a.tint_hue, a.tint_strength, a.overlay_opacity),
            (5, 100, 100)
        );
        assert_eq!((a.overlay_scale, a.noise_intensity), (400, 100));
        assert_eq!(a.backdrop_stroke_size, BACKDROP_STROKE_SIZE_MAX);
        let mut small = Appearance {
            overlay_scale: 1,
            backdrop_stroke_size: 0,
            ..Default::default()
        };
        small.sanitize();
        assert_eq!(small.overlay_scale, 25);
        assert_eq!(small.backdrop_stroke_size, BACKDROP_STROKE_SIZE_MIN);
    }

    #[test]
    fn mareader_json_reads_unchanged() {
        let json = r#"{"base":"dim","tint_hue":220,"tint_strength":15,"noise":"animated"}"#;
        let a: Appearance = serde_json::from_str(json).unwrap();
        assert_eq!(a.base, BaseMode::Dim);
        assert_eq!(a.noise, NoiseMode::Animated);
        assert_eq!(a.overlay_opacity, 90, "missing fields default");
        let black: Appearance = serde_json::from_str(r#"{"base":"black"}"#).unwrap();
        assert_eq!(black.base, BaseMode::Black);
        assert!(black.base.is_dark());
    }

    #[test]
    fn backdrop_choices_round_trip_and_sanitize() {
        for (choice, json) in [
            (BackdropChoice::None, "\"none\""),
            (BackdropChoice::Builtin(2), "{\"builtin\":2}"),
            (BackdropChoice::Custom(7), "{\"custom\":7}"),
        ] {
            let a = Appearance {
                backdrop: choice,
                ..Appearance::default()
            };
            let text = serde_json::to_string(&a).unwrap();
            assert!(text.contains(&format!("\"backdrop\":{json}")), "{text}");
            let back: Appearance = serde_json::from_str(&text).unwrap();
            assert_eq!(back.backdrop, choice);
            assert!(!Appearance::default().backdrop_ui);
        }
        let mut stale = Appearance {
            backdrop: BackdropChoice::Builtin(999),
            ..Appearance::default()
        };
        stale.sanitize();
        assert_eq!(stale.backdrop, BackdropChoice::None);
        assert_eq!(
            BackdropChoice::builtin_by_slug("quiet-pier"),
            Some(BackdropChoice::Builtin(2))
        );
        assert_eq!(BackdropChoice::Builtin(2).slug(), Some("quiet-pier"));
        assert_eq!(BackdropChoice::Custom(1).slug(), None);
        // Looks saved before backdrops existed load with none chosen.
        let old: Appearance = serde_json::from_str(r#"{"base":"dark"}"#).unwrap();
        assert_eq!(old.backdrop, BackdropChoice::None);
    }

    #[test]
    fn theme_dim_tracks_later_surface_changes_but_fixed_dim_does_not() {
        let light = Appearance {
            backdrop_dim_strength: 40,
            ..Appearance::default()
        };
        let light_surface = light.ui_tokens().surface;
        let mut linked = light;
        linked.select_theme_backdrop_dim(light_surface);
        assert!(linked.backdrop_dim_follow_theme);
        assert_eq!(linked.resolved_backdrop_dim_color(), light_surface);

        let mut dark = Appearance {
            base: BaseMode::Dark,
            ..linked
        };
        let dark_surface = dark.ui_tokens().surface;
        assert_ne!(dark_surface, light_surface);
        assert_eq!(dark.resolved_backdrop_dim_color(), dark_surface);
        let [r, g, b, a] = dark.backdrop_dim();
        assert_eq!([r, g, b], dark_surface.to_unit());
        assert_eq!(a, 0.4);
        dark.sanitize();
        assert_eq!(dark.backdrop_dim_color, dark_surface);

        let tinted = Appearance {
            tint_hue: 200,
            tint_strength: 80,
            ..dark
        };
        let tinted_surface = tinted.ui_tokens().surface;
        assert_ne!(tinted_surface, dark_surface);
        assert_eq!(tinted.resolved_backdrop_dim_color(), tinted_surface);

        let surfaces = BaseMode::ALL.map(|base| {
            let themed = Appearance { base, ..linked };
            assert_eq!(
                themed.resolved_backdrop_dim_color(),
                themed.ui_tokens().surface
            );
            themed.ui_tokens().surface
        });
        assert_ne!(surfaces[1], surfaces[2]);
        assert_ne!(surfaces[1], surfaces[3]);
        assert_ne!(surfaces[2], surfaces[3]);

        let mut fixed = dark;
        fixed.select_backdrop_dim_color(crate::Rgb(1, 2, 3));
        let changed = Appearance {
            base: BaseMode::Dim,
            ..fixed
        };
        assert!(!changed.backdrop_dim_follow_theme);
        assert_eq!(changed.resolved_backdrop_dim_color(), crate::Rgb(1, 2, 3));
    }

    #[test]
    fn dim_theme_link_round_trips_and_legacy_rgb_stays_fixed() {
        let legacy: Appearance =
            serde_json::from_str(r##"{"backdrop_dim_color":"#010203"}"##).unwrap();
        assert!(!legacy.backdrop_dim_follow_theme);
        assert_eq!(legacy.resolved_backdrop_dim_color(), crate::Rgb(1, 2, 3));

        let surface = legacy.ui_tokens().surface;
        let mut linked = legacy;
        linked.select_theme_backdrop_dim(surface);
        let text = serde_json::to_string(&linked).unwrap();
        assert!(
            text.contains("\"backdrop_dim_follow_theme\":true"),
            "{text}"
        );
        let back: Appearance = serde_json::from_str(&text).unwrap();
        assert!(back.backdrop_dim_follow_theme);
        assert_eq!(back.resolved_backdrop_dim_color(), back.ui_tokens().surface);
        let changed = Appearance {
            base: BaseMode::Dark,
            ..back
        };
        assert_eq!(
            changed.resolved_backdrop_dim_color(),
            changed.ui_tokens().surface
        );
    }

    #[test]
    fn the_dial_saturates_half_way() {
        let at = |s| {
            Appearance {
                tint_strength: s,
                ..Default::default()
            }
            .tint_amount()
        };
        assert_eq!(at(0), 0.0);
        assert_eq!(at(50), 1.0);
        assert_eq!(at(100), 1.0);
    }

    #[test]
    fn repaint_disables_the_ink_dial_only_where_it_repaints() {
        use BackdropReadability::*;
        let pic = Appearance {
            backdrop: BackdropChoice::Builtin(0),
            ..Default::default()
        };
        assert!(Appearance::default().ink_enabled(false));
        assert!(!pic.ink_enabled(false));
        assert!(!Appearance::default().ink_enabled(true));
        assert!(!pic.ink_enabled(true));
        let shadow = Appearance {
            backdrop: BackdropChoice::Builtin(0),
            backdrop_readability: Shadow,
            ..Default::default()
        };
        assert!(shadow.ink_enabled(false));
        assert!(shadow.ink_enabled(true));
        let plain = Appearance {
            backdrop_readability: None,
            ..Default::default()
        };
        assert!(plain.ink_enabled(true));
    }

    #[test]
    fn repaint_reads_adaptive_ink_in_both_choosers() {
        use BackdropReadability::*;
        assert_eq!(Repaint.label_for(true), "Adaptive ink");
        assert_eq!(Repaint.label_for(false), "Adaptive ink");
        assert_eq!(Shadow.label_for(false), "Shadow");
        assert_eq!(Stroke.label_for(false), "Stroke");
        assert_eq!(None.label_for(false), "None");
    }

    #[test]
    fn overlay_modes_round_trip_and_support_legacy_aliases() {
        for (mode, text) in [
            (OverlayMode::None, "\"none\""),
            (OverlayMode::Paper1, "\"paper1\""),
            (OverlayMode::Paper2, "\"paper2\""),
            (OverlayMode::Lined, "\"lined\""),
            (OverlayMode::Grid, "\"grid\""),
            (OverlayMode::Dotted, "\"dotted\""),
        ] {
            assert_eq!(serde_json::to_string(&mode).unwrap(), text);
            assert_eq!(serde_json::from_str::<OverlayMode>(text).unwrap(), mode);
        }
        for alias in ["\"paper\"", "\"real paper\"", "\"real_paper\""] {
            assert_eq!(
                serde_json::from_str::<OverlayMode>(alias).unwrap(),
                OverlayMode::Paper1
            );
        }
    }
}
