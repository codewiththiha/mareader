//! Debug-only live tuning of popup motion, split by menu family.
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
    /// Callout boards: the hover board under a floating button.
    Callout,
}

impl Group {
    /// Every family, in the order the tab shows them.
    #[cfg(debug_assertions)]
    pub const ALL: [Group; 4] = [
        Group::TitleBar,
        Group::Context,
        Group::Other,
        Group::Callout,
    ];

    /// The tab's heading for this family.
    #[cfg(debug_assertions)]
    pub fn label(self) -> &'static str {
        match self {
            Group::TitleBar => "Title-bar menus",
            Group::Context => "Context menus",
            Group::Other => "Other popups",
            Group::Callout => "Callout boards",
        }
    }

    #[cfg(debug_assertions)]
    fn key(self) -> Id {
        match self {
            Group::TitleBar => Id::new("popup-tuning-title-bar"),
            Group::Context => Id::new("popup-tuning-context"),
            Group::Other => Id::new("popup-tuning-other"),
            Group::Callout => Id::new("popup-tuning-callout"),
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
            Group::Callout => crate::shared::callout::INTRO,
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
            Group::Callout => crate::shared::callout::EXIT,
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

/// The callout's own dials, beside its entrance.
#[cfg(debug_assertions)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Board {
    /// The circle the card opens from.
    pub dot: f32,
    /// The bead's radius at rest.
    pub bead: f32,
    /// Which end of the board its box opens out of.
    pub origin: crate::shared::callout::Origin,
    /// How solid the board's first frame is.
    pub solid: f32,
    /// Where in the card's entrance the bead starts.
    pub bead_at: f32,
    /// How long the bead takes to grow, in seconds.
    pub bead_time: f32,
    /// How the bead comes out of the board's edge.
    pub bead_move: crate::shared::callout::BeadMove,
    /// The curve the bead travels on.
    pub bead_ease: Ease,
}

#[cfg(debug_assertions)]
impl Default for Board {
    fn default() -> Self {
        Self {
            dot: crate::shared::callout::DOT,
            bead: crate::shared::callout::BEAD,
            origin: crate::shared::callout::Origin::Middle,
            solid: 0.0,
            bead_at: 1.0,
            bead_time: crate::shared::callout::BEAD_TIME,
            bead_move: crate::shared::callout::BeadMove::default(),
            bead_ease: Ease::Smooth,
        }
    }
}

/// Where the board's own dials live.
#[cfg(debug_assertions)]
fn board_key() -> Id {
    Id::new("popup-tuning-callout-sizes")
}

/// The board's live dials, once the tab has touched them.
#[cfg(debug_assertions)]
pub fn board(ctx: &Context) -> Board {
    ctx.data(|d| d.get_temp(board_key())).unwrap_or_default()
}

/// Stores the board's dials.
#[cfg(debug_assertions)]
pub fn set_board(ctx: &Context, board: Board) {
    ctx.data_mut(|d| d.insert_temp(board_key(), board));
}

/// Drops the board's dials, back to the shipped sizes.
#[cfg(debug_assertions)]
pub fn clear_board(ctx: &Context) {
    ctx.data_mut(|d| d.remove_temp::<Board>(board_key()));
}

/// The circle a card opens from: a debug build's dial, else the shipped size.
pub fn dot(ctx: &Context) -> f32 {
    #[cfg(debug_assertions)]
    if unlocked() {
        return board(ctx).dot;
    }
    #[cfg(not(debug_assertions))]
    let _ = ctx;
    crate::shared::callout::DOT
}

/// The bead's radius: a debug build's dial, else the shipped one.
pub fn bead(ctx: &Context) -> f32 {
    #[cfg(debug_assertions)]
    if unlocked() {
        return board(ctx).bead;
    }
    #[cfg(not(debug_assertions))]
    let _ = ctx;
    crate::shared::callout::BEAD
}

/// Where the card's box opens from: a debug build's dial, else the middle.
pub fn origin(ctx: &Context) -> crate::shared::callout::Origin {
    #[cfg(debug_assertions)]
    if unlocked() {
        return board(ctx).origin;
    }
    #[cfg(not(debug_assertions))]
    let _ = ctx;
    crate::shared::callout::Origin::Middle
}

/// The bead's own clock: a debug build's dial, else the shipped one.
pub fn bead_clock(ctx: &Context) -> crate::shared::callout::Bead {
    #[cfg(debug_assertions)]
    if unlocked() {
        let board = board(ctx);
        return crate::shared::callout::Bead {
            at: board.bead_at,
            time: board.bead_time,
            how: board.bead_move,
            ease: board.bead_ease,
        };
    }
    #[cfg(not(debug_assertions))]
    let _ = ctx;
    crate::shared::callout::Bead::default()
}

/// The board's first-frame opacity: a debug build's dial, else nothing yet.
pub fn solid(ctx: &Context) -> f32 {
    #[cfg(debug_assertions)]
    if unlocked() {
        return board(ctx).solid;
    }
    #[cfg(not(debug_assertions))]
    let _ = ctx;
    0.0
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
        assert_eq!(Group::ALL.len(), 4, "title-bar, context, other, callout");
        let labels: Vec<_> = Group::ALL.iter().map(|g| g.label()).collect();
        assert_eq!(labels[0], "Title-bar menus");
        assert_eq!(labels[1], "Context menus");
        assert_eq!(labels[2], "Other popups");
        assert_eq!(labels[3], "Callout boards");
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
}
