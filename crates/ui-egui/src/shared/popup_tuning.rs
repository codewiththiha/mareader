//! Debug-only live tuning of popup motion and the dialog glide.
//!
//! Compiled out of release builds. In debug builds the `--debug-animation`
//! flag unlocks it, and the Debug settings tab edits these values live.

use egui::Context;
#[cfg(debug_assertions)]
use egui::Id;
use mareader_choreo::{Arrival, Curves, Ease, Exit, Fade, IntroSpec};

/// Which family of popups a tuning applies to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Group {
    /// Menus hanging off the title bar.
    TitleBar,
    /// Right-click context menus, as the page menu.
    Context,
    /// Every other popup: pickers, popovers, library menus.
    Other,
}

impl Group {
    /// Every family, in the order the tab shows them.
    #[cfg(debug_assertions)]
    pub const ALL: [Group; 3] = [Group::TitleBar, Group::Context, Group::Other];

    /// The tab's heading for this family.
    #[cfg(debug_assertions)]
    pub fn label(self) -> &'static str {
        match self {
            Group::TitleBar => "Title-bar menus",
            Group::Context => "Context menus",
            Group::Other => "Other popups",
        }
    }

    #[cfg(debug_assertions)]
    fn key(self) -> Id {
        match self {
            Group::TitleBar => Id::unique("popup-tuning-title-bar"),
            Group::Context => Id::unique("popup-tuning-context"),
            Group::Other => Id::unique("popup-tuning-other"),
        }
    }

    /// The shipped entrance this family blooms with.
    pub fn intro(self) -> IntroSpec {
        match self {
            Group::TitleBar => IntroSpec {
                duration: 0.540,
                stagger: 0.0,
                distance: 6.5,
                from_scale: 0.440,
                ease: Ease::Elastic { period: 1.63 },
                curves: Curves::INHERIT,
                fade_lead: 0.70,
                arrival: Arrival::Scale,
            },
            Group::Context => IntroSpec {
                duration: 0.455,
                stagger: 0.0,
                distance: 0.0,
                from_scale: 0.300,
                ease: Ease::Elastic { period: 1.56 },
                curves: Curves::INHERIT,
                fade_lead: 0.75,
                arrival: Arrival::Scale,
            },
            Group::Other => IntroSpec {
                duration: 0.470,
                stagger: 0.0,
                distance: 7.0,
                from_scale: 0.140,
                ease: Ease::Elastic { period: 1.36 },
                curves: Curves::INHERIT,
                fade_lead: 1.65,
                arrival: Arrival::Scale,
            },
        }
    }

    /// The shipped exit this family leaves with.
    pub fn exit(self) -> Exit {
        match self {
            Group::TitleBar => Exit::Fade(Fade {
                duration: 0.275,
                ease: Ease::Out,
            }),
            Group::Context => Exit::Fade(Fade {
                duration: 0.345,
                ease: Ease::Out,
            }),
            Group::Other => Exit::Fade(Fade {
                duration: 0.280,
                ease: Ease::Out,
            }),
        }
    }
}

/// A family's live entrance and exit settings.
#[cfg(debug_assertions)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tuning {
    /// How the popup arrives.
    pub intro: IntroSpec,
    /// How it leaves: fade, reverse, or vanish.
    pub exit: Exit,
}

#[cfg(debug_assertions)]
impl Tuning {
    /// The shipped preset a family starts from.
    pub fn preset(group: Group) -> Self {
        Tuning {
            intro: group.intro(),
            exit: group.exit(),
        }
    }
}

/// The shipped preset, so the temp store can drop an override.
#[cfg(debug_assertions)]
impl Default for Tuning {
    fn default() -> Self {
        Tuning::preset(Group::Other)
    }
}

#[cfg(debug_assertions)]
static UNLOCKED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Unlocks the Debug tab for this run; a no-op in release builds.
pub fn unlock() {
    #[cfg(debug_assertions)]
    UNLOCKED.store(true, std::sync::atomic::Ordering::Relaxed);
}

/// Whether the `--debug-animation` flag unlocked tuning this run.
#[cfg(debug_assertions)]
pub fn unlocked() -> bool {
    UNLOCKED.load(std::sync::atomic::Ordering::Relaxed)
}

/// The live override for a family, if one has been set.
#[cfg(debug_assertions)]
pub fn get(ctx: &Context, group: Group) -> Option<Tuning> {
    ctx.data(|d| d.get_temp::<Tuning>(group.key()))
}

/// Stores a live override for a family.
#[cfg(debug_assertions)]
pub fn set(ctx: &Context, group: Group, tuning: Tuning) {
    ctx.data_mut(|d| d.insert_temp(group.key(), tuning));
}

/// Drops a family's override, back to its preset.
#[cfg(debug_assertions)]
pub fn clear(ctx: &Context, group: Group) {
    ctx.data_mut(|d| d.remove_temp::<Tuning>(group.key()));
}

/// How the dialog height glide travels: its span and its curve.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Grow {
    /// Seconds the glide takes.
    pub secs: f32,
    /// The curve it travels on.
    pub ease: Ease,
}

impl Grow {
    /// The shipped glide: a calm span on a smooth curve.
    pub const SHIPPED: Self = Self {
        secs: 0.21,
        ease: Ease::Smooth,
    };
}

/// The shipped glide, so the temp store can drop an override.
impl Default for Grow {
    fn default() -> Self {
        Self::SHIPPED
    }
}

/// Where the glide override lives in the temp store.
#[cfg(debug_assertions)]
fn grow_key() -> Id {
    Id::unique("popup-tuning-dialog-grow")
}

/// The live glide override, if one has been set.
#[cfg(debug_assertions)]
pub fn get_grow(ctx: &Context) -> Option<Grow> {
    ctx.data(|d| d.get_temp::<Grow>(grow_key()))
}

/// Stores a live glide override.
#[cfg(debug_assertions)]
pub fn set_grow(ctx: &Context, grow: Grow) {
    ctx.data_mut(|d| d.insert_temp(grow_key(), grow));
}

/// Drops the glide override, back to the shipped glide.
#[cfg(debug_assertions)]
pub fn clear_grow(ctx: &Context) {
    ctx.data_mut(|d| d.remove_temp::<Grow>(grow_key()));
}

/// The dialog glide in force: its override when unlocked, else shipped.
pub fn grow(ctx: &Context, shipped: Grow) -> Grow {
    #[cfg(debug_assertions)]
    if unlocked()
        && let Some(g) = get_grow(ctx)
    {
        return g;
    }
    #[cfg(not(debug_assertions))]
    let _ = ctx;
    shipped
}

/// The glide's values as Rust preset code, to paste back into a preset.
#[cfg(debug_assertions)]
pub fn export_grow(grow: Grow) -> String {
    format!(
        "Grow {{ secs: {:.3}, ease: Ease::{:?} }}\n",
        grow.secs, grow.ease
    )
}

/// The entrance a family uses: its override when unlocked, else the preset.
pub fn intro(ctx: &Context, group: Group, default: IntroSpec) -> IntroSpec {
    #[cfg(debug_assertions)]
    if unlocked()
        && let Some(t) = get(ctx, group)
    {
        return t.intro;
    }
    #[cfg(not(debug_assertions))]
    let _ = (ctx, group);
    default
}

/// The exit a family uses: its override when unlocked, else the preset.
pub fn exit(ctx: &Context, group: Group, default: Exit) -> Exit {
    #[cfg(debug_assertions)]
    if unlocked()
        && let Some(t) = get(ctx, group)
    {
        return t.exit;
    }
    #[cfg(not(debug_assertions))]
    let _ = (ctx, group);
    default
}

/// A family's values as Rust preset code, to paste back into a preset.
#[cfg(debug_assertions)]
pub fn export(group: Group, t: Tuning) -> String {
    let i = t.intro;
    let exit = match t.exit {
        Exit::Fade(f) => format!(
            "Exit::Fade(Fade {{ duration: {:.3}, ease: Ease::{:?} }})",
            f.duration, f.ease
        ),
        Exit::Reverse(r) => match r.duration {
            Some(d) => format!(
                "Exit::Reverse(Reverse {{ duration: Some({d:.3}), ease: Ease::{:?} }})",
                r.ease
            ),
            None => format!(
                "Exit::Reverse(Reverse {{ duration: None, ease: Ease::{:?} }})",
                r.ease
            ),
        },
        Exit::Instant => "Exit::Instant".to_string(),
    };
    format!(
        "// {}\nIntroSpec {{\n    duration: {:.3},\n    stagger: {:.3},\n    distance: {:.2},\n    from_scale: {:.3},\n    ease: Ease::{:?},\n    curves: Curves::INHERIT,\n    fade_lead: {:.2},\n    arrival: Arrival::{:?},\n}}\n{}\n",
        group.label(),
        i.duration,
        i.stagger,
        i.distance,
        i.from_scale,
        i.ease,
        i.fade_lead,
        i.arrival,
        exit,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn presets_start_from_the_shipped_family_values() {
        for group in Group::ALL {
            let t = Tuning::preset(group);
            assert_eq!(t.intro, group.intro(), "{group:?} intro");
            assert_eq!(t.exit, group.exit(), "{group:?} exit");
        }
        assert_eq!(Group::TitleBar.intro().duration, 0.540);
        assert_eq!(Group::Other.intro().from_scale, 0.140);
        assert_eq!(Group::Context.intro().distance, 0.0);
        assert_eq!(
            Group::TitleBar.exit(),
            Exit::Fade(Fade {
                duration: 0.275,
                ease: Ease::Out
            })
        );
        assert_eq!(
            Group::Context.exit(),
            Exit::Fade(Fade {
                duration: 0.345,
                ease: Ease::Out
            })
        );
        assert_eq!(
            Group::Other.exit(),
            Exit::Fade(Fade {
                duration: 0.280,
                ease: Ease::Out
            })
        );
    }

    #[test]
    fn every_family_has_its_own_name() {
        assert_eq!(Group::ALL.len(), 3, "title-bar, context, other");
        let labels: Vec<_> = Group::ALL.iter().map(|g| g.label()).collect();
        assert_eq!(labels[0], "Title-bar menus");
        assert_eq!(labels[1], "Context menus");
        assert_eq!(labels[2], "Other popups");
    }

    #[test]
    fn an_override_round_trips_and_clears() {
        let ctx = Context::default();
        let group = Group::TitleBar;
        assert!(get(&ctx, group).is_none(), "nothing set yet");
        let mut t = Tuning::preset(group);
        t.intro.duration = 0.4;
        set(&ctx, group, t);
        assert_eq!(get(&ctx, group), Some(t), "the override is kept");
        assert!(get(&ctx, Group::Context).is_none(), "families are separate");
        assert!(get(&ctx, Group::Other).is_none(), "families are separate");
        clear(&ctx, group);
        assert!(get(&ctx, group).is_none(), "clear drops it");
    }

    #[test]
    fn export_reads_back_as_preset_code() {
        let t = Tuning::preset(Group::Context);
        let text = export(Group::Context, t);
        assert!(text.contains("Context menus"), "it names the family");
        assert!(
            text.contains("ease: Ease::Elastic { period: 1.56 }"),
            "the curve is Rust code"
        );
        assert!(text.contains("arrival: Arrival::Scale"), "the mode too");
        assert!(text.contains("from_scale: 0.300"), "numbers are shown");
        assert!(
            text.contains("Exit::Fade(Fade { duration: 0.345, ease: Ease::Out })"),
            "the family exit is pasteable code"
        );
    }

    #[test]
    fn export_renders_each_exit_variant() {
        let mut t = Tuning::preset(Group::Other);
        t.exit = Exit::Reverse(mareader_choreo::Reverse::new().eased(mareader_choreo::Ease::In));
        let text = export(Group::Other, t);
        assert!(
            text.contains("Exit::Reverse(Reverse { duration: None, ease: Ease::In })"),
            "a reverse with no set length: {text}"
        );
        t.exit = Exit::Instant;
        assert!(export(Group::Other, t).contains("Exit::Instant"), "instant");
    }

    #[test]
    fn grow_starts_from_the_shipped_glide() {
        assert_eq!(Grow::SHIPPED.secs, 0.21);
        assert_eq!(Grow::SHIPPED.ease, Ease::Smooth);
    }

    #[test]
    fn grow_override_round_trips_and_clears() {
        let ctx = Context::default();
        let custom = Grow {
            secs: 0.3,
            ease: Ease::OutPower(2.0),
        };
        assert_eq!(grow(&ctx, Grow::SHIPPED), Grow::SHIPPED);
        set_grow(&ctx, custom);
        assert_eq!(get_grow(&ctx), Some(custom));
        clear_grow(&ctx);
        assert_eq!(get_grow(&ctx), None);
        assert_eq!(grow(&ctx, Grow::SHIPPED), Grow::SHIPPED);
    }
}
