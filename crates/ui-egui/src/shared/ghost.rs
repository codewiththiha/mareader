//! Replayed paint: what a floating surface leaves behind when it stops.
//!
//! This keeps the shapes a floating layer last painted and fades them, with
//! no clock in the surface; [`skip`] opts a layer out that plays its own.

use std::collections::{HashMap, HashSet};

use egui::epaint::ClippedShape;
use egui::layers::PaintList;
use egui::{Context, Id, LayerId, Rect, Shape};

use crate::shared::motion;
use crate::z_order::{self, Tier};

/// Seconds a swept surface takes to fade where it stood.
const FADE: f32 = 0.12;

/// Shapes past this are not kept: a capture that big is not a floating card.
const MAX_SHAPES: usize = 4096;

/// A last frame smaller than this is a sliver, not a surface.
const MIN_AREA: f32 = 400.0;

/// Tiers whose layers are replayed when they stop painting.
///
/// The page, the chrome and the cursor-bound cards are left alone: only what
/// floats over the app arrives and leaves as a whole.
const COVERED: [Tier; 6] = [
    Tier::FloatingTool,
    Tier::Popover,
    Tier::NestedPopover,
    Tier::Modal,
    Tier::ModalPopover,
    Tier::Notification,
];

/// Where the sweep keeps its captures and the layers it must not touch.
const STORE: &str = "ghost-sweep-store";

/// A layer's last paint, and whether it has started to leave.
#[derive(Clone)]
struct Entry {
    shapes: PaintList,
    tier: Tier,
    rect: Rect,
    /// When the layer stopped painting; none while it still paints.
    closed_at: Option<f64>,
}

/// The sweep's state: what to replay, and what not to look at.
#[derive(Clone, Default)]
struct Store {
    entries: HashMap<LayerId, Entry>,
    /// Layers that play their own exit and must not be replayed too.
    skipped: HashSet<LayerId>,
}

fn store_id() -> Id {
    Id::unique(STORE)
}

/// The layer a replayed capture is painted on: no widgets, so no input.
fn replay_layer(layer: LayerId, tier: Tier) -> LayerId {
    z_order::layer(tier, layer.id.with("sweep-ghost"))
}

/// A copy of a layer's paint, leaving the layer as it was.
pub fn copy(ctx: &Context, layer: LayerId) -> Option<PaintList> {
    ctx.graphics(|g| g.get(layer).cloned())
}

/// A copy of a layer's paint, only if it is small enough to be worth keeping.
///
/// The count is taken before the clone, so a full-window surface never pays for
/// a capture it would be refused anyway.
pub(crate) fn copy_capped(ctx: &Context, layer: LayerId) -> Option<PaintList> {
    let count = ctx.graphics(|g| g.get(layer).map(|list| list.all_entries().count()))?;
    if count > MAX_SHAPES {
        return None;
    }
    copy(ctx, layer)
}

/// Shape count and covered rect of a paint list, for change checks.
pub(crate) fn stats_of(shapes: &PaintList) -> (usize, Rect) {
    (shapes.all_entries().count(), bounds(shapes))
}

/// The same for a layer's live paint, without copying it.
pub(crate) fn layer_stats(ctx: &Context, layer: LayerId) -> Option<(usize, Rect)> {
    ctx.graphics(|g| g.get(layer).map(stats_of))
}

/// Takes a layer's paint and empties it: the shapes move to the motion layer.
pub fn take(ctx: &Context, layer: LayerId) -> Option<PaintList> {
    let shapes = copy(ctx, layer)?;
    clear(ctx, layer);
    Some(shapes)
}

/// Empties a layer, so a finished or evicted replay leaves nothing behind.
pub fn clear(ctx: &Context, layer: LayerId) {
    ctx.graphics_mut(|g| {
        if let Some(list) = g.get_mut(layer) {
            *list = PaintList::default();
        }
    });
}

/// Paints kept shapes on `layer` at `opacity`, letting `each` move them.
///
/// A popup passes its bloom or its opening box; a swept surface moves nothing.
pub fn paint_with(
    ctx: &Context,
    layer: LayerId,
    shapes: &PaintList,
    opacity: f32,
    mut each: impl FnMut(&mut ClippedShape),
) {
    let mut painter = z_order::painter_on(ctx, layer);
    let opacity = if opacity.is_finite() {
        opacity.clamp(0.0, 1.0)
    } else {
        1.0
    };
    painter.set_opacity(opacity);
    for clipped in shapes.all_entries() {
        let mut clipped = clipped.clone();
        each(&mut clipped);
        fade_backdrops(&mut clipped.shape, opacity);
        painter.set_clip_rect(clipped.clip_rect);
        painter.add(clipped.shape);
    }
}

/// Applies replay opacity to GPU backdrop callbacks, including callbacks
/// nested in a paint-list vector. Ordinary egui colours cannot affect these.
fn fade_backdrops(shape: &mut Shape, opacity: f32) {
    match shape {
        Shape::Callback(callback) => {
            if let Some(callback) = callback
                .callback
                .downcast_ref::<eframe::egui_wgpu::Callback>()
            {
                callback.set_backdrop_replay_opacity(opacity);
            }
        }
        Shape::Vec(shapes) => {
            for shape in shapes {
                fade_backdrops(shape, opacity);
            }
        }
        _ => {}
    }
}

/// Says this layer plays its own exit: the sweep leaves it alone this pass.
///
/// Popups call it for the layer they bloom; a surface with an engine life calls
/// it for the area it poses. Re-declared every frame, so it never goes stale.
pub fn skip(ctx: &Context, layer: LayerId) {
    ctx.data_mut(|d| {
        d.get_temp_mut_or_default::<Store>(store_id())
            .skipped
            .insert(layer);
    });
}

/// How many layers the sweep is holding, painting or fading.
pub fn kept(ctx: &Context) -> usize {
    ctx.data(|d| {
        d.get_temp::<Store>(store_id())
            .map(|store| store.entries.len())
            .unwrap_or(0)
    })
}

/// How a kept layer is fading now: its opacity and how many shapes replay.
pub fn fading(ctx: &Context, layer: LayerId) -> Option<(f32, usize)> {
    let now = ctx.input(|i| i.time);
    let store = ctx.data(|d| d.get_temp::<Store>(store_id()))?;
    let entry = store.entries.get(&layer)?;
    let opacity = fade_of(entry, now)?;
    Some((opacity, entry.shapes.all_entries().count()))
}

/// How many captures are fading right now; none while their surface paints.
pub fn playing(ctx: &Context) -> usize {
    ctx.data(|d| {
        d.get_temp::<Store>(store_id())
            .map(|store| {
                store
                    .entries
                    .values()
                    .filter(|e| e.closed_at.is_some())
                    .count()
            })
            .unwrap_or(0)
    })
}

/// Replays every floating layer that stopped painting, once per pass.
///
/// A layer that painted last pass and not this one fades its last shapes;
/// one that comes back cancels it, and the page tier is never swept.
pub fn sweep(ctx: &Context) {
    let mut store = ctx
        .data_mut(|d| d.remove_temp::<Store>(store_id()))
        .unwrap_or_default();
    // Motion off: nothing is replayed, and anything kept is dropped.
    if !motion::enabled(ctx) {
        store.entries.clear();
        store.skipped.clear();
        ctx.data_mut(|d| d.insert_temp(store_id(), store));
        return;
    }
    let listed: Vec<(LayerId, Tier)> = z_order::this_pass(ctx)
        .into_iter()
        .filter(|(_, tier)| COVERED.contains(tier))
        .collect();
    let mut every: Vec<(LayerId, Tier)> = store.entries.iter().map(|(l, e)| (*l, e.tier)).collect();
    for (layer, tier) in listed {
        if !every.iter().any(|(known, _)| *known == layer) {
            every.push((layer, tier));
        }
    }
    let now = ctx.input(|i| i.time);
    let mut kept: HashMap<LayerId, Entry> = HashMap::new();
    let mut replaying = false;
    for (layer, tier) in every {
        if store.skipped.contains(&layer) {
            continue;
        }
        let mut known = store.entries.remove(&layer);
        let unchanged = known.as_ref().is_some_and(|entry| {
            layer_stats(ctx, layer)
                .filter(|(n, _)| *n > 0 && *n <= MAX_SHAPES)
                .is_some_and(|stats| stats_of(&entry.shapes) == stats)
        });
        if unchanged && let Some(mut entry) = known.take() {
            entry.tier = tier;
            entry.closed_at = None;
            kept.insert(layer, entry);
            continue;
        }
        // A layer still holding paint is here; an empty one has gone.
        if let Some(shapes) = copy_capped(ctx, layer).filter(|kept| !kept.is_empty()) {
            let rect = bounds(&shapes);
            let mut entry = match known {
                Some(entry) => entry,
                None => Entry {
                    shapes: PaintList::default(),
                    tier,
                    rect,
                    closed_at: None,
                },
            };
            entry.shapes = shapes;
            entry.tier = tier;
            entry.rect = rect;
            // It is back: whatever fade had begun is cancelled.
            entry.closed_at = None;
            kept.insert(layer, entry);
            continue;
        }
        let Some(mut entry) = known else {
            continue;
        };
        let target = replay_layer(layer, entry.tier);
        clear(ctx, target);
        entry.closed_at.get_or_insert(now);
        let Some(opacity) = fade_of(&entry, now) else {
            continue;
        };
        if entry.rect.area() < MIN_AREA {
            continue;
        }
        paint_with(ctx, target, &entry.shapes, opacity, |_| {});
        replaying = true;
        kept.insert(layer, entry);
    }
    store.entries = kept;
    store.skipped.clear();
    ctx.data_mut(|d| d.insert_temp(store_id(), store));
    if replaying {
        ctx.request_repaint();
    }
}

/// How far into its fade an entry is: one while it starts, none once it is out.
fn fade_of(entry: &Entry, now: f64) -> Option<f32> {
    let start = entry.closed_at?;
    let elapsed = (now - start).max(0.0) as f32;
    if elapsed >= FADE {
        return None;
    }
    Some(1.0 - motion::ease_out((elapsed / FADE).clamp(0.0, 1.0)))
}

/// The union of what the shapes cover, clipped by their own clip rects.
fn bounds(shapes: &PaintList) -> Rect {
    shapes
        .all_entries()
        .fold(Rect::NOTHING, |whole: Rect, clipped| {
            let extent = clipped.shape.visual_bounding_rect();
            // A painter without a real clip reports one; trust the shape then.
            let one = match clipped.clip_rect.is_positive() {
                true => extent.intersect(clipped.clip_rect),
                false => extent,
            };
            whole.union(one)
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{Color32, RawInput, pos2, vec2};

    struct TestBackdrop;

    impl eframe::egui_wgpu::CallbackTrait for TestBackdrop {
        fn paint(
            &self,
            _info: eframe::egui::PaintCallbackInfo,
            _pass: &mut eframe::egui_wgpu::wgpu::RenderPass<'static>,
            _resources: &eframe::egui_wgpu::CallbackResources,
        ) {
            let _ = (_info, _pass, _resources);
        }
    }

    /// One pass, sweeping at its end; reports the shapes that reached output.
    fn pass(ctx: &Context, time: f64, mut draw: impl FnMut(&Context)) -> usize {
        let input = RawInput {
            time: Some(time),
            screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(800.0, 600.0))),
            ..RawInput::default()
        };
        let mut out = ctx.run_ui(input, |ui| {
            let ctx = ui.ctx().clone();
            draw(&ctx);
            sweep(&ctx);
        });
        out.textures_delta.clear();
        out.shapes.len()
    }

    /// Paints a card on `layer`, the way an ad-hoc area would.
    fn paint(ctx: &Context, layer: LayerId) {
        z_order::register(ctx, Tier::FloatingTool, layer);
        let painter = ctx.layer_painter(layer);
        painter.rect_filled(
            Rect::from_min_size(pos2(40.0, 40.0), vec2(120.0, 60.0)),
            4.0,
            Color32::DARK_GRAY,
        );
    }

    #[test]
    fn replay_opacity_reaches_nested_backdrop_callbacks() {
        fn backdrop(shape: &Shape) -> &eframe::egui_wgpu::Callback {
            match shape {
                Shape::Callback(callback) => callback
                    .callback
                    .downcast_ref::<eframe::egui_wgpu::Callback>()
                    .expect("the test callback uses the wgpu wrapper"),
                Shape::Vec(shapes) => {
                    backdrop(shapes.first().expect("the nested test shape is present"))
                }
                _ => panic!("the test shape contains a backdrop callback"),
            }
        }

        let rect = Rect::from_min_size(pos2(0.0, 0.0), vec2(100.0, 100.0));
        let callback = eframe::egui_wgpu::Callback::new_paint_callback(rect, TestBackdrop);
        let mut shape = Shape::Vec(vec![Shape::Vec(vec![Shape::Callback(callback)])]);
        backdrop(&shape).set_backdrop_opacity(0.5);
        fade_backdrops(&mut shape, 0.25);
        assert_eq!(
            backdrop(&shape).backdrop_opacity(),
            0.125,
            "base and replay opacity multiply without compounding"
        );
    }

    #[test]
    fn a_layer_that_stops_painting_fades_where_it_stood() {
        let ctx = Context::default();
        let layer = z_order::layer(Tier::FloatingTool, Id::unique("ad-hoc-card"));
        let mut at = 1.0;
        let mut here = 0;
        for _ in 0..3 {
            here = pass(&ctx, at, |ctx| paint(ctx, layer));
            at += 1.0 / 60.0;
        }
        assert!(here > 0, "the card is painted");
        assert_eq!(kept(&ctx), 1, "its paint was kept for the close");
        assert_eq!(playing(&ctx), 0, "a surface that paints is not fading");
        // It stops being drawn, and nothing in its code says it is leaving.
        let mut opacities = Vec::new();
        let mut counts = Vec::new();
        for _ in 0..12 {
            counts.push(pass(&ctx, at, |_| {}));
            opacities.extend(fading(&ctx, layer).map(|(opacity, _)| opacity));
            at += 1.0 / 60.0;
        }
        assert!(!opacities.is_empty(), "its last paint is replayed");
        assert!(
            counts[0] > 0 && counts[0] >= *counts.last().unwrap(),
            "and drawn on the frame it stops: {counts:?}"
        );
        assert!(
            opacities.first() > opacities.last(),
            "fading down: {opacities:?}"
        );
        assert_eq!(fading(&ctx, layer), None, "and it ends on its own");
        assert_eq!(kept(&ctx), 0, "nothing is held afterwards");
    }

    #[test]
    fn a_surface_that_plays_its_own_exit_is_left_alone() {
        let ctx = Context::default();
        let layer = z_order::layer(Tier::FloatingTool, Id::unique("self-hosted"));
        let mut at = 1.0;
        pass(&ctx, at, |ctx| {
            paint(ctx, layer);
            skip(ctx, layer);
        });
        at += 1.0 / 60.0;
        pass(&ctx, at, |ctx| skip(ctx, layer));
        assert_eq!(kept(&ctx), 0, "nothing was captured for a fade");
        assert_eq!(fading(&ctx, layer), None, "so nothing replays");
    }
}
