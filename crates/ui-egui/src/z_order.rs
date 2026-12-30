//! Semantic z-order tiers for floating UI surfaces.
//!
//! Surfaces declare [`Tier`]; [`enforce`] orders shared [`Order`] buckets
//! back to front each frame.

use std::collections::{HashMap, HashSet};

use egui::{Area, Context, Id, LayerId, Order, Painter};

/// Semantic stacking tier, ordered strictly back-to-front.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Tier {
    /// Base viewport (`CentralPanel`, docked `SidePanel`) and passive marks
    /// painted directly into the background layer after document pages.
    Canvas,
    /// Per-pane passive overlays above the canvas and below all chrome.
    PaneMark,
    /// Per-pane hover-revealed chrome (`page-bar`).
    PaneBar,
    /// Window-edge chrome (`titlebar`, `import-run`).
    WindowChrome,
    /// Status pill tucked behind a floating tool (`toast-island`).
    AttachedPill,
    /// Non-interactable drag guides above chrome and below floating tools.
    ChromeOverlay,
    /// Page-anchored hover cards, word/AI/note bubbles, selection toolbar, and
    /// page-AI menus: above page chrome, strictly below floating tools.
    PageCard,
    /// Modeless floating tools and parked handles (`dict-window`,
    /// `dict-edge-tab`, `park::reveal`, `read-aloud-*`, `find-bar`,
    /// `study-picking`, `lift-card`).
    FloatingTool,
    /// Floating overlay sidebar (`sidebar-float`), sliding over floating tools
    /// and staying below popovers and modals.
    Sidebar,
    /// Ephemeral anchored popovers, dropdowns and context menus outside modals.
    Popover,
    /// A popup nested above another popover, such as a colour chooser.
    NestedPopover,
    /// App-blocking modal dialogs and full-window lightbox.
    Modal,
    /// `egui::Popup` menus and dropdowns opened while a modal is active.
    ModalPopover,
    /// Non-blocking notification stack (`toasts`, `toasts-open`).
    Notification,
    /// Hover tooltips, edge-tab hover previews and active drag ghosts.
    Tooltip,
    /// Window traffic-light backings and stand-in dots (`lights`).
    WindowLights,
    /// Full-window cosmetic grain pass (`film-grain`).
    PostEffect,
    /// Full-window theme transition snapshot (`crossfade`).
    Transition,
}

impl Tier {
    /// Every tier in strict back-to-front order.
    pub const ALL: [Self; 18] = [
        Self::Canvas,
        Self::PaneMark,
        Self::PaneBar,
        Self::WindowChrome,
        Self::AttachedPill,
        Self::ChromeOverlay,
        Self::PageCard,
        Self::FloatingTool,
        Self::Sidebar,
        Self::Popover,
        Self::NestedPopover,
        Self::Modal,
        Self::ModalPopover,
        Self::Notification,
        Self::Tooltip,
        Self::WindowLights,
        Self::PostEffect,
        Self::Transition,
    ];

    /// Coarse egui [`Order`] bucket housing this tier.
    pub const fn order(self) -> Order {
        match self {
            Self::Canvas => Order::Background,
            Self::PaneMark
            | Self::PaneBar
            | Self::WindowChrome
            | Self::AttachedPill
            | Self::ChromeOverlay => Order::Middle,
            Self::PageCard
            | Self::FloatingTool
            | Self::Sidebar
            | Self::Popover
            | Self::NestedPopover
            | Self::Modal
            | Self::ModalPopover => Order::Foreground,
            Self::Notification | Self::Tooltip | Self::WindowLights | Self::PostEffect => {
                Order::Tooltip
            }
            Self::Transition => Order::Debug,
        }
    }

    /// Monotonic back-to-front rank across all buckets.
    pub const fn rank(self) -> u8 {
        self as u8
    }
}

/// The three `Order` buckets that host multiple tiers of floating areas.
const SHARED_BUCKETS: [Order; 3] = [Order::Middle, Order::Foreground, Order::Tooltip];

/// Per-context layer registry, stored in egui temporary memory.
#[derive(Clone, Default)]
struct Registry {
    pass: u64,
    /// Layers drawn in the current pass with their declared tier.
    this_pass: HashMap<LayerId, Tier>,
    /// Last declared tier for every registered layer, across passes.
    known: HashMap<LayerId, Tier>,
    /// Tier assigned to each open `egui::Popup` when it first appeared.
    popup_tiers: HashMap<Id, Tier>,
    /// The pass in which a modal was last drawn.
    modal_pass: Option<u64>,
}

fn registry_id() -> Id {
    Id::unique("mareader-z-order-registry")
}

/// Every layer registered in the pass being drawn, with its declared tier.
///
/// The ghost sweep reads it to know what painted now and what has stopped.
pub fn this_pass(ctx: &Context) -> Vec<(LayerId, Tier)> {
    ctx.data(|d| {
        d.get_temp::<Registry>(registry_id())
            .map(|reg| reg.this_pass.into_iter().collect())
            .unwrap_or_default()
    })
}

/// Layer id for `id` at `tier`.
pub fn layer(tier: Tier, id: Id) -> LayerId {
    LayerId::new(tier.order(), id)
}

/// Records `layer` at `tier` for the current frame.
pub fn register(ctx: &Context, tier: Tier, layer: LayerId) {
    let pass = ctx.cumulative_pass_nr();
    ctx.data_mut(|d| {
        let reg = d.get_temp_mut_or_default::<Registry>(registry_id());
        if reg.pass != pass {
            reg.pass = pass;
            reg.this_pass.clear();
        }
        reg.this_pass.insert(layer, tier);
        reg.known.insert(layer, tier);
        if tier == Tier::Modal {
            reg.modal_pass = Some(pass);
        }
    });
}

/// Records a popup layer as [`Tier::ModalPopover`] when a modal is active,
/// or [`Tier::Popover`] otherwise.
pub fn register_popup(ctx: &Context, layer: LayerId) {
    register_popup_with(ctx, layer, None);
}

/// Records a chooser nested above an ordinary popover. Inside a modal it stays
/// above that modal instead, so the same control works in both host surfaces.
pub fn register_nested_popup(ctx: &Context, layer: LayerId) {
    register_popup_with(ctx, layer, Some(Tier::NestedPopover));
}

fn register_popup_with(ctx: &Context, layer: LayerId, nested: Option<Tier>) {
    let pass = ctx.cumulative_pass_nr();
    ctx.data_mut(|d| {
        let reg = d.get_temp_mut_or_default::<Registry>(registry_id());
        if reg.pass != pass {
            reg.pass = pass;
            reg.this_pass.clear();
        }
        let modal_open = reg.this_pass.values().any(|t| *t == Tier::Modal);
        let tier = match (nested, modal_open) {
            (Some(Tier::NestedPopover), false) => Tier::NestedPopover,
            (_, true) => Tier::ModalPopover,
            _ => *reg.popup_tiers.entry(layer.id).or_insert(Tier::Popover),
        };
        reg.popup_tiers.insert(layer.id, tier);
        reg.this_pass.insert(layer, tier);
        reg.known.insert(layer, tier);
        if modal_open {
            reg.modal_pass = Some(pass);
        }
    });
}

/// Whether a modal was drawn this pass or the one before it.
///
/// Toasts draw before windows, so they read last pass's stamp.
pub fn modal_open(ctx: &Context) -> bool {
    let pass = ctx.cumulative_pass_nr();
    ctx.data(|d| {
        d.get_temp::<Registry>(registry_id())
            .and_then(|reg| reg.modal_pass)
            .is_some_and(|at| at + 1 >= pass)
    })
}

/// Creates a floating [`Area`] at `tier` and registers it for enforcement.
pub fn area(ctx: &Context, tier: Tier, id: impl Into<Id>) -> Area {
    let id = id.into();
    let layer_id = layer(tier, id);
    register(ctx, tier, layer_id);
    Area::new(id).order(tier.order())
}

/// Lets area `id` come up under its tier's open layers; call before showing it.
pub fn keep_under(ctx: &Context, tier: Tier, id: Id) {
    let below = layer(tier, id);
    let key = Id::unique(("z-order-keep-under", id));
    let fresh = !ctx.memory(|m| m.areas().is_visible(&below));
    // egui raises a new area as its pass ends; the rest rise next pass.
    let due = ctx.data_mut(|d| {
        let was = d.get_temp_mut_or_default::<bool>(key);
        std::mem::replace(was, fresh)
    });
    if fresh {
        ctx.request_repaint();
    }
    if !due {
        return;
    }
    let shown: Vec<LayerId> = ctx.memory(|m| {
        let up = |l: &LayerId| *l != below && m.areas().is_visible(l);
        m.layer_ids().filter(up).collect()
    });
    for open in shown {
        if tier_of(ctx, open) == Some(tier) {
            ctx.move_to_top(open);
        }
    }
}

/// Painter for a non-interactable overlay at `tier`.
pub fn painter(ctx: &Context, tier: Tier, id: impl Into<Id>) -> Painter {
    ctx.layer_painter(layer(tier, id.into()))
}

/// Painter for an existing `layer`, such as a menu's own motion layer.
pub fn painter_on(ctx: &Context, layer: LayerId) -> Painter {
    ctx.layer_painter(layer)
}

/// Painter appending directly onto the document canvas layer after pages.
pub fn canvas_painter(ctx: &Context) -> Painter {
    ctx.layer_painter(LayerId::background())
}

/// True if `layer` belongs to the base document canvas bucket.
pub const fn is_canvas(layer: LayerId) -> bool {
    matches!(layer.order, Order::Background)
}

/// True if `layer` sits in the bucket that hosts `egui::Popup` menus.
pub const fn is_popup_order(layer: LayerId) -> bool {
    matches!(layer.order, Order::Foreground)
}

/// Declared or inferred tier for `layer`.
pub fn tier_of(ctx: &Context, layer: LayerId) -> Option<Tier> {
    let known = ctx.data(|d| {
        let reg = d.get_temp::<Registry>(registry_id())?;
        reg.known
            .get(&layer)
            .copied()
            .or_else(|| reg.popup_tiers.get(&layer.id).copied())
    });
    if known.is_some() {
        return known;
    }
    if layer.order == Order::Foreground && egui::Popup::is_id_open(ctx, layer.id) {
        return Some(Tier::Popover);
    }
    match layer.order {
        Order::Background => Some(Tier::Canvas),
        Order::Tooltip => Some(Tier::Tooltip),
        Order::Debug => Some(Tier::Transition),
        Order::Middle | Order::Foreground => None,
    }
}

/// True if `layer` is a popover, modal, notification or higher surface.
pub fn is_popover_or_above(ctx: &Context, layer: LayerId) -> bool {
    tier_of(ctx, layer).is_some_and(|t| t >= Tier::Popover)
}

/// True if `layer` sits at a tier strictly above `ceiling`.
pub fn is_above_tier(ctx: &Context, layer: LayerId, ceiling: Tier) -> bool {
    tier_of(ctx, layer).map_or_else(|| layer.order > ceiling.order(), |t| t > ceiling)
}

/// True if `upper` currently stacks strictly above `lower`.
pub fn is_above(ctx: &Context, upper: LayerId, lower: LayerId) -> bool {
    if upper.order != lower.order {
        return upper.order > lower.order;
    }
    ctx.memory(|m| {
        let mut lo_pos = None;
        let mut hi_pos = None;
        for (i, id) in m.layer_ids().enumerate() {
            if id == lower {
                lo_pos = Some(i);
            }
            if id == upper {
                hi_pos = Some(i);
            }
        }
        matches!((lo_pos, hi_pos), (Some(lo), Some(hi)) if hi > lo)
    })
}

/// Reconciles active layers sharing an [`Order`] bucket to strict tier order.
pub fn enforce(ctx: &Context) {
    let pass = ctx.cumulative_pass_nr();
    let (all_layers, visible) = ctx.memory(|m| {
        let all: Vec<LayerId> = m.layer_ids().collect();
        let vis: HashSet<LayerId> = all
            .iter()
            .copied()
            .filter(|l| m.areas().is_visible(l))
            .collect();
        (all, vis)
    });

    let open_popups: Vec<LayerId> = all_layers
        .iter()
        .copied()
        .filter(|l| {
            l.order == Order::Foreground
                && visible.contains(l)
                && egui::Popup::is_id_open(ctx, l.id)
        })
        .collect();

    let active_tiers = sync_registry(ctx, pass, &open_popups);
    let mut promote = Vec::new();
    let mut needs_repaint = false;

    for bucket in SHARED_BUCKETS {
        let active: Vec<(LayerId, u8)> = all_layers
            .iter()
            .copied()
            .filter(|l| l.order == bucket)
            .filter_map(|l| active_tiers.get(&l).map(|t| (l, t.rank())))
            .collect();
        let (bucket_promote, inverted) = plan_bucket(&active);
        promote.extend(bucket_promote);
        needs_repaint |= inverted;
    }

    for layer in promote {
        ctx.move_to_top(layer);
    }
    if needs_repaint {
        ctx.request_repaint();
    }
}

/// Updates popup tiers for this pass and returns active `(layer, tier)` pairs.
fn sync_registry(ctx: &Context, pass: u64, open_popups: &[LayerId]) -> HashMap<LayerId, Tier> {
    ctx.data_mut(|d| {
        let reg = d.get_temp_mut_or_default::<Registry>(registry_id());
        if reg.pass != pass {
            reg.pass = pass;
            reg.this_pass.clear();
        }
        let open_ids: HashSet<Id> = open_popups
            .iter()
            .map(|l| l.id)
            .chain(reg.this_pass.keys().map(|l| l.id))
            .collect();
        reg.popup_tiers.retain(|id, _| open_ids.contains(id));

        let modal_open = reg.this_pass.values().any(|t| *t == Tier::Modal);
        let mut active = reg.this_pass.clone();

        for &popup in open_popups {
            if active.contains_key(&popup) {
                continue;
            }
            let tier = *reg.popup_tiers.entry(popup.id).or_insert_with(|| {
                if modal_open {
                    Tier::ModalPopover
                } else {
                    Tier::Popover
                }
            });
            active.insert(popup, tier);
        }
        active
    })
}

/// Computes which layers in one bucket need `move_to_top`, plus whether an
/// inversion was found in the current pass order.
fn plan_bucket(active: &[(LayerId, u8)]) -> (Vec<LayerId>, bool) {
    if active.len() < 2 {
        return (Vec::new(), false);
    }

    // Track the lowest rank sitting ahead of a strictly lower-ranked layer.
    let mut min_after = u8::MAX;
    let mut smallest_misplaced: Option<u8> = None;
    for &(_, rank) in active.iter().rev() {
        if rank > min_after {
            smallest_misplaced = Some(match smallest_misplaced {
                Some(prev) => prev.min(rank),
                None => rank,
            });
        } else {
            min_after = rank;
        }
    }

    let Some(cut) = smallest_misplaced else {
        // Monotonically ordered: shield higher tiers from lower-tier clicks.
        let min_rank = active.iter().map(|&(_, r)| r).min().unwrap_or(0);
        let max_rank = active.iter().map(|&(_, r)| r).max().unwrap_or(0);
        if min_rank == max_rank {
            return (Vec::new(), false);
        }
        let promote = active
            .iter()
            .filter(|&&(_, r)| r > min_rank)
            .map(|&(l, _)| l)
            .collect();
        return (promote, false);
    };

    // Promote `>= cut` at once if ordered; else `== cut` first, rest next pass.
    let tail_sorted = is_sorted_ranks(active.iter().filter(|&&(_, r)| r >= cut).map(|&(_, r)| r));
    let promote = active
        .iter()
        .filter(|&&(_, r)| if tail_sorted { r >= cut } else { r == cut })
        .map(|&(l, _)| l)
        .collect();
    (promote, true)
}

fn is_sorted_ranks(mut ranks: impl Iterator<Item = u8>) -> bool {
    let Some(mut prev) = ranks.next() else {
        return true;
    };
    for next in ranks {
        if next < prev {
            return false;
        }
        prev = next;
    }
    true
}

#[cfg(test)]
mod tests {
    use egui::{Pos2, RawInput, Rect, Sense, pos2, vec2};

    use super::*;

    fn run_pass(ctx: &Context, input: RawInput, mut draw: impl FnMut(&Context)) {
        let mut out = ctx.run_ui(input, |ui| {
            let ctx = ui.ctx().clone();
            draw(&ctx);
            enforce(&ctx);
        });
        out.textures_delta.clear();
    }

    fn box_area(ctx: &Context, tier: Tier, id: &str, rect: Rect) -> LayerId {
        area(ctx, tier, Id::unique(id))
            .fixed_pos(rect.min)
            .constrain(false)
            .show(ctx, |ui| {
                ui.allocate_exact_size(rect.size(), Sense::click());
            })
            .response
            .layer_id
    }

    fn click_input(pos: Pos2, pressed: bool) -> RawInput {
        RawInput {
            screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(800.0, 600.0))),
            events: vec![
                egui::Event::PointerMoved(pos),
                egui::Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: egui::Modifiers::NONE,
                },
            ],
            ..RawInput::default()
        }
    }

    fn plain_input() -> RawInput {
        RawInput {
            screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(800.0, 600.0))),
            ..RawInput::default()
        }
    }

    #[test]
    fn clicking_lower_tier_never_raises_it_above_higher_tier_in_same_bucket() {
        let ctx = Context::default();
        let tool_rect = Rect::from_min_size(pos2(100.0, 100.0), vec2(300.0, 200.0));
        let pop_rect = Rect::from_min_size(pos2(200.0, 150.0), vec2(150.0, 120.0));
        let tool_layer = layer(Tier::FloatingTool, Id::unique("tool"));
        let pop_layer = layer(Tier::Popover, Id::unique("pop"));

        for _ in 0..3 {
            run_pass(&ctx, plain_input(), |ctx| {
                box_area(ctx, Tier::FloatingTool, "tool", tool_rect);
                box_area(ctx, Tier::Popover, "pop", pop_rect);
            });
        }
        assert!(is_above(&ctx, pop_layer, tool_layer));

        // Click the exposed floating tool so Area::begin asks for top.
        run_pass(&ctx, click_input(pos2(120.0, 120.0), true), |ctx| {
            box_area(ctx, Tier::FloatingTool, "tool", tool_rect);
            box_area(ctx, Tier::Popover, "pop", pop_rect);
        });
        run_pass(&ctx, click_input(pos2(120.0, 120.0), false), |ctx| {
            box_area(ctx, Tier::FloatingTool, "tool", tool_rect);
            box_area(ctx, Tier::Popover, "pop", pop_rect);
        });

        assert!(is_above(&ctx, pop_layer, tool_layer));
        assert_eq!(ctx.layer_id_at(pos2(220.0, 180.0)), Some(pop_layer));
    }

    #[test]
    fn repairs_inverted_three_tier_stack_in_same_bucket() {
        let ctx = Context::default();
        let rect = Rect::from_min_size(pos2(100.0, 100.0), vec2(200.0, 150.0));
        let tool = layer(Tier::FloatingTool, Id::unique("tool"));
        let pop = layer(Tier::Popover, Id::unique("pop"));
        let modal = layer(Tier::Modal, Id::unique("modal"));

        // Show Modal, then Popover, then FloatingTool (fully inverted).
        for _ in 0..2 {
            run_pass(&ctx, plain_input(), |ctx| {
                box_area(ctx, Tier::Modal, "modal", rect);
            });
        }
        for _ in 0..2 {
            run_pass(&ctx, plain_input(), |ctx| {
                box_area(ctx, Tier::Modal, "modal", rect);
                box_area(ctx, Tier::Popover, "pop", rect);
            });
        }
        for _ in 0..5 {
            run_pass(&ctx, plain_input(), |ctx| {
                box_area(ctx, Tier::Modal, "modal", rect);
                box_area(ctx, Tier::Popover, "pop", rect);
                box_area(ctx, Tier::FloatingTool, "tool", rect);
            });
        }

        assert!(is_above(&ctx, pop, tool));
        assert!(is_above(&ctx, modal, pop));
        assert_eq!(ctx.layer_id_at(rect.center()), Some(modal));
    }

    #[test]
    fn modal_open_reads_the_last_pass_stamp() {
        let ctx = Context::default();
        assert!(!modal_open(&ctx));
        run_pass(&ctx, plain_input(), |ctx| {
            register(ctx, Tier::Modal, layer(Tier::Modal, Id::unique("modal")));
            assert!(modal_open(ctx));
        });
        // Toasts draw before windows: last pass's stamp still reads true.
        run_pass(&ctx, plain_input(), |ctx| {
            assert!(modal_open(ctx));
        });
        run_pass(&ctx, plain_input(), |ctx| {
            assert!(!modal_open(ctx));
        });
    }

    #[test]
    fn sibling_floating_tools_still_raise_over_each_other_below_modal() {
        let ctx = Context::default();
        let a_rect = Rect::from_min_size(pos2(40.0, 40.0), vec2(200.0, 160.0));
        let b_rect = Rect::from_min_size(pos2(120.0, 80.0), vec2(200.0, 160.0));
        let m_rect = Rect::from_min_size(pos2(400.0, 40.0), vec2(200.0, 160.0));
        let a_layer = layer(Tier::FloatingTool, Id::unique("tool-a"));
        let b_layer = layer(Tier::FloatingTool, Id::unique("tool-b"));
        let m_layer = layer(Tier::Modal, Id::unique("modal"));

        for _ in 0..4 {
            run_pass(&ctx, plain_input(), |ctx| {
                box_area(ctx, Tier::FloatingTool, "tool-a", a_rect);
                box_area(ctx, Tier::FloatingTool, "tool-b", b_rect);
                box_area(ctx, Tier::Modal, "modal", m_rect);
            });
        }
        assert!(is_above(&ctx, b_layer, a_layer));
        assert!(is_above(&ctx, m_layer, b_layer));

        // Clicking exposed tool-a raises it over tool-b, still below modal.
        run_pass(&ctx, click_input(pos2(60.0, 60.0), true), |ctx| {
            box_area(ctx, Tier::FloatingTool, "tool-a", a_rect);
            box_area(ctx, Tier::FloatingTool, "tool-b", b_rect);
            box_area(ctx, Tier::Modal, "modal", m_rect);
        });
        assert!(is_above(&ctx, a_layer, b_layer));
        assert!(is_above(&ctx, m_layer, a_layer));
    }

    #[test]
    fn closing_higher_tier_layer_does_not_leave_ghost_blocker() {
        let ctx = Context::default();
        let rect = Rect::from_min_size(pos2(100.0, 100.0), vec2(200.0, 150.0));
        let tool = layer(Tier::FloatingTool, Id::unique("tool"));
        let modal = layer(Tier::Modal, Id::unique("modal"));

        for _ in 0..3 {
            run_pass(&ctx, plain_input(), |ctx| {
                box_area(ctx, Tier::FloatingTool, "tool", rect);
                box_area(ctx, Tier::Modal, "modal", rect);
            });
        }
        assert_eq!(ctx.layer_id_at(rect.center()), Some(modal));

        // Stop drawing modal: after one settle pass, hits land on tool again.
        for _ in 0..2 {
            run_pass(&ctx, plain_input(), |ctx| {
                box_area(ctx, Tier::FloatingTool, "tool", rect);
            });
        }
        assert_eq!(ctx.layer_id_at(rect.center()), Some(tool));
    }

    #[test]
    fn middle_bucket_chrome_stays_ordered_after_pane_bar_click() {
        let ctx = Context::default();
        let mark_rect = Rect::from_min_size(pos2(50.0, 50.0), vec2(300.0, 80.0));
        let bar_rect = Rect::from_min_size(pos2(50.0, 50.0), vec2(300.0, 80.0));
        let rail_rect = Rect::from_min_size(pos2(50.0, 50.0), vec2(150.0, 200.0));
        let mark = layer(Tier::PaneMark, Id::unique("mark"));
        let bar = layer(Tier::PaneBar, Id::unique("bar"));
        let rail = layer(Tier::WindowChrome, Id::unique("rail"));

        for _ in 0..4 {
            run_pass(&ctx, plain_input(), |ctx| {
                area(ctx, Tier::PaneMark, Id::unique("mark"))
                    .interactable(false)
                    .fixed_pos(mark_rect.min)
                    .show(ctx, |ui| {
                        ui.allocate_exact_size(mark_rect.size(), Sense::hover());
                    });
                box_area(ctx, Tier::PaneBar, "bar", bar_rect);
                box_area(ctx, Tier::WindowChrome, "rail", rail_rect);
            });
        }
        assert!(is_above(&ctx, bar, mark));
        assert!(is_above(&ctx, rail, bar));

        // Clicking bar outside rail cannot push bar above rail.
        run_pass(&ctx, click_input(pos2(250.0, 80.0), true), |ctx| {
            area(ctx, Tier::PaneMark, Id::unique("mark"))
                .interactable(false)
                .fixed_pos(mark_rect.min)
                .show(ctx, |ui| {
                    ui.allocate_exact_size(mark_rect.size(), Sense::hover());
                });
            box_area(ctx, Tier::PaneBar, "bar", bar_rect);
            box_area(ctx, Tier::WindowChrome, "rail", rail_rect);
        });
        assert!(is_above(&ctx, rail, bar));
        assert_eq!(ctx.layer_id_at(pos2(100.0, 80.0)), Some(rail));
    }

    #[test]
    fn modal_popup_stays_above_modal_while_pre_modal_popup_stays_below() {
        let ctx = Context::default();
        let rect = Rect::from_min_size(pos2(100.0, 100.0), vec2(260.0, 200.0));
        let pre_id = Id::unique("pre-modal-popup");
        let in_id = Id::unique("in-modal-popup");
        let modal_layer = layer(Tier::Modal, Id::unique("modal"));
        let pre_layer = layer(Tier::Popover, pre_id);
        let in_layer = layer(Tier::ModalPopover, in_id);

        // Open a popup before any modal exists, then bring up the modal.
        egui::Popup::open_id(&ctx, pre_id);
        for _ in 0..2 {
            run_pass(&ctx, plain_input(), |ctx| {
                egui::Popup::new(
                    pre_id,
                    ctx.clone(),
                    egui::PopupAnchor::Position(pos2(110.0, 110.0)),
                    LayerId::background(),
                )
                .open_memory(None)
                .close_behavior(egui::PopupCloseBehavior::IgnoreClicks)
                .show(|ui| {
                    ui.label("before modal");
                });
            });
        }
        for _ in 0..4 {
            run_pass(&ctx, plain_input(), |ctx| {
                egui::Popup::new(
                    pre_id,
                    ctx.clone(),
                    egui::PopupAnchor::Position(pos2(110.0, 110.0)),
                    LayerId::background(),
                )
                .open_memory(None)
                .close_behavior(egui::PopupCloseBehavior::IgnoreClicks)
                .show(|ui| {
                    ui.label("before modal");
                });
                box_area(ctx, Tier::Modal, "modal", rect);
            });
        }
        assert!(is_above(&ctx, modal_layer, pre_layer));

        // A popup opened during a modal stays above it even on modal clicks.
        egui::Popup::open_id(&ctx, in_id);
        for _ in 0..4 {
            run_pass(&ctx, plain_input(), |ctx| {
                box_area(ctx, Tier::Modal, "modal", rect);
                egui::Popup::new(
                    in_id,
                    ctx.clone(),
                    egui::PopupAnchor::Position(pos2(140.0, 140.0)),
                    modal_layer,
                )
                .open_memory(None)
                .close_behavior(egui::PopupCloseBehavior::IgnoreClicks)
                .show(|ui| {
                    ui.label("inside modal");
                });
            });
        }
        run_pass(&ctx, click_input(pos2(115.0, 115.0), true), |ctx| {
            box_area(ctx, Tier::Modal, "modal", rect);
            egui::Popup::new(
                in_id,
                ctx.clone(),
                egui::PopupAnchor::Position(pos2(140.0, 140.0)),
                modal_layer,
            )
            .open_memory(None)
            .close_behavior(egui::PopupCloseBehavior::IgnoreClicks)
            .show(|ui| {
                ui.label("inside modal");
            });
        });
        assert!(is_above(&ctx, in_layer, modal_layer));
    }

    #[test]
    fn page_card_stays_below_floating_tool_which_stays_below_sidebar_and_popover() {
        let ctx = Context::default();
        let card_rect = Rect::from_min_size(pos2(80.0, 80.0), vec2(260.0, 180.0));
        let tool_rect = Rect::from_min_size(pos2(120.0, 100.0), vec2(280.0, 200.0));
        let side_rect = Rect::from_min_size(pos2(0.0, 0.0), vec2(180.0, 400.0));
        let pop_rect = Rect::from_min_size(pos2(150.0, 140.0), vec2(140.0, 100.0));

        let card = layer(Tier::PageCard, Id::unique("hover-card"));
        let tool = layer(Tier::FloatingTool, Id::unique("dict-window"));
        let side = layer(Tier::Sidebar, Id::unique("sidebar-float"));
        let pop = layer(Tier::Popover, Id::unique("dropdown"));

        let draw = |ctx: &Context| {
            box_area(ctx, Tier::Popover, "dropdown", pop_rect);
            box_area(ctx, Tier::Sidebar, "sidebar-float", side_rect);
            box_area(ctx, Tier::FloatingTool, "dict-window", tool_rect);
            box_area(ctx, Tier::PageCard, "hover-card", card_rect);
        };

        for _ in 0..6 {
            run_pass(&ctx, plain_input(), draw);
        }
        assert!(is_above(&ctx, tool, card));
        assert!(is_above(&ctx, side, tool));
        assert!(is_above(&ctx, pop, side));

        // Clicking the page card or floating tool cannot invert the stack.
        run_pass(&ctx, click_input(pos2(95.0, 95.0), true), draw);
        run_pass(&ctx, click_input(pos2(340.0, 160.0), true), draw);

        assert!(is_above(&ctx, tool, card));
        assert!(is_above(&ctx, side, tool));
        assert!(is_above(&ctx, pop, side));
        assert_eq!(ctx.layer_id_at(pos2(160.0, 160.0)), Some(pop));
        assert_eq!(ctx.layer_id_at(pos2(140.0, 120.0)), Some(side));
        assert_eq!(ctx.layer_id_at(pos2(240.0, 120.0)), Some(tool));
    }

    #[test]
    fn tier_order_buckets_are_monotonically_non_decreasing() {
        for pair in Tier::ALL.windows(2) {
            let lo = pair[0];
            let hi = pair[1];
            assert!(lo < hi);
            assert!(lo.rank() < hi.rank());
            assert!(lo.order() <= hi.order());
        }
    }

    #[test]
    fn plan_bucket_shields_higher_tiers_and_repairs_inversions() {
        let tool = layer(Tier::FloatingTool, Id::unique("tool"));
        let pop = layer(Tier::Popover, Id::unique("pop"));
        let modal = layer(Tier::Modal, Id::unique("modal"));

        let settled = [
            (tool, Tier::FloatingTool.rank()),
            (pop, Tier::Popover.rank()),
            (modal, Tier::Modal.rank()),
        ];
        let (promote, inverted) = plan_bucket(&settled);
        assert!(!inverted);
        assert_eq!(promote, vec![pop, modal]);

        let flipped = [
            (modal, Tier::Modal.rank()),
            (tool, Tier::FloatingTool.rank()),
            (pop, Tier::Popover.rank()),
        ];
        let (promote, inverted) = plan_bucket(&flipped);
        assert!(inverted);
        assert_eq!(promote, vec![modal]);

        let same = [
            (tool, Tier::FloatingTool.rank()),
            (
                layer(Tier::FloatingTool, Id::unique("other")),
                Tier::FloatingTool.rank(),
            ),
        ];
        let (promote, inverted) = plan_bucket(&same);
        assert!(!inverted);
        assert!(promote.is_empty());
    }
}
