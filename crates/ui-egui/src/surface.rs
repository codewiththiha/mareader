//! Modal and popup-menu surface policy.
//!
//! Scrollbar switches stay independent of scrolling input.
//! Frosted glass blurs card backgrounds behind translucent fills.

use eframe::egui::PaintCallbackInfo;
use eframe::egui_wgpu::{self, CallbackResources, wgpu};
use std::hash::{Hash as _, Hasher as _};

use egui::{Color32, Context, Frame, Id, Painter, Rect, Shape, Ui, UiKind, layers::ShapeIdx};
use mareader_appearance::Appearance;
use mareader_settings::LayoutSettings;

use crate::theme::{self, Tokens};

/// The surface families which own a scrollbar and card-background policy.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SurfaceKind {
    Modal,
    Menu,
    /// Floating UI with menu scrollbar policy, but no modal/menu card frost.
    MenuScroll,
    /// Full-window modal UI with modal scrollbar policy, but no card frost.
    ModalScroll,
    /// A help card, tooltip, or other ordinary UI: no modal/menu policy.
    #[default]
    Plain,
}

#[derive(Clone, Copy, Debug)]
struct Policy {
    frosted_glass: bool,
    scrollbars_ui: bool,
    scrollbars_modals: bool,
    scrollbars_menus: bool,
}

impl Default for Policy {
    fn default() -> Self {
        Self {
            frosted_glass: false,
            scrollbars_ui: true,
            scrollbars_modals: true,
            scrollbars_menus: true,
        }
    }
}

fn policy_id() -> Id {
    Id::unique("mareader-surface-policy")
}

fn active_id() -> Id {
    Id::unique("mareader-active-surface")
}

fn base_scroll_id() -> Id {
    Id::unique("mareader-base-scroll-style")
}

fn scroll_activity_id() -> Id {
    Id::unique("mareader-surface-scroll-activity")
}

fn placeholders_id() -> Id {
    Id::unique("mareader-surface-glass-placeholders")
}

fn next_capture_id() -> Id {
    Id::unique("mareader-next-surface-capture")
}

fn card_rect_id(id: Id) -> Id {
    Id::unique("mareader-surface-card-rect").with(id)
}

/// Installs the frame's settings without changing ordinary surface tokens.
///
/// The picture is deliberately not an input to the frost decision. An image
/// can supply something to blur, but it is not required for the card policy.
pub fn install(ctx: &Context, layout: &LayoutSettings, _look: &Appearance) {
    let policy = Policy {
        frosted_glass: layout.frosted_glass,
        scrollbars_ui: layout.scrollbars.ui,
        scrollbars_modals: layout.scrollbars.modals,
        scrollbars_menus: layout.scrollbars.menus,
    };
    ctx.data_mut(|data| data.insert_temp(policy_id(), policy));
    // Reset placeholders without resetting capture serials across frames.
    ctx.data_mut(|data| {
        data.insert_temp(placeholders_id(), Vec::<GlassPlaceholder>::new());
    });

    // Preserve the theme's unmodified scroll style.
    let base = ctx
        .data(|data| data.get_temp::<egui::style::ScrollStyle>(base_scroll_id()))
        .unwrap_or_else(|| ctx.global_style().spacing.scroll);
    ctx.data_mut(|data| data.insert_temp(base_scroll_id(), base));
    let mut style = (*ctx.global_style()).clone();
    style.spacing.scroll = scroll_style(base, policy.scrollbars_ui);
    ctx.set_global_style(style);
}

/// Remembers the unmodified scroll style whenever the theme is applied.
pub(crate) fn remember_base_scroll(ctx: &Context, scroll: egui::style::ScrollStyle) {
    ctx.data_mut(|data| data.insert_temp(base_scroll_id(), scroll));
}

fn policy(ctx: &Context) -> Policy {
    ctx.data(|data| data.get_temp::<Policy>(policy_id()))
        .unwrap_or_default()
}

pub(crate) fn active_kind(ctx: &Context) -> Option<SurfaceKind> {
    ctx.data(|data| data.get_temp::<SurfaceKind>(active_id()))
}

/// Runs `f` with one surface family active, including nested plain surfaces.
pub fn with<R>(ctx: &Context, kind: SurfaceKind, f: impl FnOnce() -> R) -> R {
    let previous = active_kind(ctx);
    let mark = placeholder_mark(ctx);
    ctx.data_mut(|data| data.insert_temp(active_id(), kind));
    let out = f();
    finalize_placeholders(ctx, mark);
    if let Some(previous) = previous {
        ctx.data_mut(|data| {
            data.insert_temp(active_id(), previous);
        });
    } else {
        ctx.data_mut(|data| {
            data.remove_temp::<SurfaceKind>(active_id());
        });
    }
    out
}

fn frost_color(color: Color32) -> Color32 {
    // Veil opaque fills once; preserve existing picture transparency.
    if color.a() == u8::MAX {
        theme::veil(color)
    } else {
        color
    }
}

fn frost_fill(color: Color32) -> Color32 {
    if color.a() == theme::GLASS_ALPHA {
        theme::veil(color)
    } else {
        frost_color(color)
    }
}

fn frost_frame_fill(ctx: &Context, color: Color32) -> Color32 {
    if policy(ctx).frosted_glass {
        frost_fill(color)
    } else {
        color
    }
}

fn frosted_tokens(mut t: Tokens) -> Tokens {
    t.surface = frost_color(t.surface);
    t.paper = frost_color(t.paper);
    t.glass = frost_fill(t.glass);
    t.frost = frost_color(t.frost);
    t
}

/// Applies the card opacity treatment for an explicit family.
///
/// This is not the frost effect itself: the GPU callback installed by `root`
/// supplies the blur. With frost off this function is an identity operation.
pub fn tokens(ctx: &Context, kind: SurfaceKind, t: Tokens) -> Tokens {
    if !matches!(kind, SurfaceKind::Modal | SurfaceKind::Menu) || !policy(ctx).frosted_glass {
        t
    } else {
        frosted_tokens(t)
    }
}

/// Applies the currently active family to a token read.
pub(crate) fn current_tokens(ctx: &Context, t: Tokens) -> Tokens {
    tokens(ctx, active_kind(ctx).unwrap_or(SurfaceKind::Plain), t)
}

fn base_scroll(ctx: &Context, current: egui::style::ScrollStyle) -> egui::style::ScrollStyle {
    if current != ctx.global_style().spacing.scroll {
        current
    } else {
        ctx.data(|data| data.get_temp::<egui::style::ScrollStyle>(base_scroll_id()))
            .unwrap_or(current)
    }
}

fn float_preserving_allocation(scroll: &mut egui::style::ScrollStyle) {
    let allocated = scroll.allocated_width();
    if !scroll.floating {
        scroll.floating = true;
        scroll.floating_allocated_width = allocated;
        scroll.floating_width = scroll.bar_width;
    }
}

/// Hides only scrollbar paint. Input and scrolling remain enabled.
fn scroll_style(mut scroll: egui::style::ScrollStyle, visible: bool) -> egui::style::ScrollStyle {
    if visible {
        return scroll;
    }
    float_preserving_allocation(&mut scroll);
    scroll.dormant_background_opacity = 0.0;
    scroll.active_background_opacity = 0.0;
    scroll.interact_background_opacity = 0.0;
    scroll.dormant_handle_opacity = 0.0;
    scroll.active_handle_opacity = 0.0;
    scroll.interact_handle_opacity = 0.0;
    scroll
}

/// Shows modal and menu scrollbars while scrolling, then fades them away.
///
/// `engagement` is the motion level: plain hovering never raises it.
fn interaction_scroll_style(
    scroll: egui::style::ScrollStyle,
    visible: bool,
    engagement: f32,
) -> egui::style::ScrollStyle {
    let mut scroll = scroll_style(scroll, visible);
    if visible {
        float_preserving_allocation(&mut scroll);
        scroll.dormant_background_opacity = 0.0;
        scroll.dormant_handle_opacity = 0.0;
        scroll.active_background_opacity *= engagement;
        scroll.active_handle_opacity *= engagement;
        scroll.interact_background_opacity *= engagement;
        scroll.interact_handle_opacity *= engagement;
    }
    scroll
}

/// Seconds the bars stay fully drawn after the last scroll motion.
const SCROLL_DWELL: f32 = 0.9;

/// Seconds spent easing out once that dwell is over.
const SCROLL_FADE: f32 = 0.4;

/// Seconds spent easing in as the scrolling starts.
const SCROLL_RISE: f32 = 0.08;

/// One frame of the motion level: quick in, held, then eased out.
fn next_engagement(level: f32, held: bool, dt: f32, snap: bool) -> f32 {
    let target = if held { 1.0 } else { 0.0 };
    if snap {
        return target;
    }
    if dt <= 0.0 {
        return level;
    }
    let span = if held { SCROLL_RISE } else { SCROLL_FADE };
    let step = dt / span;
    if target > level {
        (level + step).min(target)
    } else {
        (level - step).max(target)
    }
}

/// True while the wheel or trackpad is moving content, kinetic tail included.
fn is_wheel_scrolling(ctx: &Context) -> bool {
    ctx.input(|i| i.smooth_scroll_delta() != egui::Vec2::ZERO)
}

/// True while a bar at the surface's trailing edge is being dragged.
///
/// The edge strip keeps sliders and text selection from counting as scrolling.
fn is_bar_drag(ctx: &Context, rect: Rect, strip: f32) -> bool {
    let dragged = ctx.dragged_id().is_some();
    let pointer = ctx.input(|i| i.pointer.latest_pos()).filter(|_| dragged);
    let Some(pointer) = pointer.filter(|p| rect.contains(*p)) else {
        return false;
    };
    rect.max.x - pointer.x <= strip || rect.max.y - pointer.y <= strip
}

/// One frame's motion level, with the time of its last scroll.
#[derive(Clone, Copy, Debug)]
struct Activity {
    level: f32,
    last_motion: f32,
    frame: u64,
}

/// The frame's motion level for modal and menu bars, in `0..=1`.
///
/// Only scroll motion raises it: hovering the content or a bar never does.
fn scroll_engagement(ctx: &Context, rect: Rect, strip: f32) -> f32 {
    let frame = ctx.cumulative_frame_nr();
    let previous = ctx.data(|data| data.get_temp::<Activity>(scroll_activity_id()));
    if let Some(kept) = previous.filter(|kept| kept.frame == frame) {
        return kept.level;
    }
    let (now, dt) = ctx.input(|i| (i.time as f32, i.stable_dt));
    let scrolling = is_wheel_scrolling(ctx) || is_bar_drag(ctx, rect, strip);
    let level = previous.map_or(0.0, |past| past.level);
    let none = f32::NEG_INFINITY;
    let last_motion = previous.map_or(none, |past| past.last_motion);
    let last_motion = if scrolling { now } else { last_motion };
    let held = scrolling || now - last_motion <= SCROLL_DWELL;
    let snap = !crate::shared::motion::enabled(ctx);
    let level = next_engagement(level, held, dt, snap);
    let activity = Activity {
        level,
        last_motion,
        frame,
    };
    ctx.data_mut(|data| data.insert_temp(scroll_activity_id(), activity));
    if level > 0.0 || held {
        crate::shared::motion::frame_after(ctx);
    }
    level
}

/// Applies the UI category to the application's root style.
pub fn ui_root(ui: &mut Ui) {
    let ctx = ui.ctx().clone();
    let base = base_scroll(&ctx, ui.spacing().scroll);
    let visible = policy(&ctx).scrollbars_ui;
    ui.style_mut().spacing.scroll = scroll_style(base, visible);
}

/// Applies the active modal/menu family to a floating root `Ui`.
pub fn root(ui: &mut Ui) {
    let Some(kind) = active_kind(ui.ctx()) else {
        return;
    };
    let ctx = ui.ctx().clone();
    let base = base_scroll(&ctx, ui.spacing().scroll);
    let policy = policy(&ctx);
    let visible = match kind {
        SurfaceKind::Modal | SurfaceKind::ModalScroll => policy.scrollbars_modals,
        SurfaceKind::Menu | SurfaceKind::MenuScroll => policy.scrollbars_menus,
        SurfaceKind::Plain => return,
    };
    let engagement = scroll_engagement(&ctx, ui.max_rect(), base.allocated_width() + 8.0);
    let style = ui.style_mut();
    style.spacing.scroll = interaction_scroll_style(base, visible, engagement);
    if policy.frosted_glass && matches!(kind, SurfaceKind::Modal | SurfaceKind::Menu) {
        let t = Tokens::get(&ctx);
        style.visuals.window_fill = t.paper;
        style.visuals.panel_fill = t.surface;
        style.visuals.extreme_bg_color = t.surface;
        style.visuals.faint_bg_color = t.surface;
        register_glass(ui);
    }
}

/// Records a card rectangle produced by a concrete modal/popup wrapper.
///
/// The pass number prevents a closed or replaced surface from reusing an old
/// rectangle on a later frame.
pub(crate) fn set_card_rect(ctx: &Context, id: Id, rect: Rect) {
    let pass = ctx.cumulative_pass_nr();
    ctx.data_mut(|data| {
        data.insert_temp(card_rect_id(id), (pass, rect));
    });
}

#[derive(Clone)]
struct GlassPlaceholder {
    painter: Painter,
    shape: ShapeIdx,
    id: Id,
    capture_id: u64,
    /// A frame's reserved background slot, when `root` is inside a `Frame`.
    frame: Option<Frame>,
}

fn capture_id(layer: egui::LayerId, serial: u64) -> u64 {
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    layer.hash(&mut hasher);
    serial.hash(&mut hasher);
    // Zero is reserved for the original modal-dim capture resource.
    hasher.finish().max(1)
}

fn next_capture_serial(ctx: &Context) -> u64 {
    ctx.data_mut(|data| {
        let next = data.get_temp_mut_or_insert_with(next_capture_id(), || 0u64);
        let serial = *next;
        *next = next.wrapping_add(1);
        serial
    })
}

fn placeholder_mark(ctx: &Context) -> usize {
    ctx.data(|data| {
        data.get_temp::<Vec<GlassPlaceholder>>(placeholders_id())
            .map_or(0, |placeholders| placeholders.len())
    })
}

fn register_glass(ui: &mut Ui) {
    let ctx = ui.ctx().clone();
    if !policy(&ctx).frosted_glass {
        return;
    }
    let painter = ui.painter().clone();
    // Use the frame's reserved slot, or a custom area's slot.
    let (shape, frame) = if ui.stack().kind() == Some(UiKind::Frame) {
        match last_noop(&painter) {
            Some(shape) => (shape, Some(*ui.stack().frame())),
            None => (painter.add(Shape::Noop), None),
        }
    } else {
        (painter.add(Shape::Noop), None)
    };
    let placeholder = GlassPlaceholder {
        painter,
        shape,
        id: ui.layer_id().id,
        capture_id: capture_id(ui.layer_id(), next_capture_serial(&ctx)),
        frame,
    };
    ctx.data_mut(|data| {
        data.get_temp_mut_or_default::<Vec<GlassPlaceholder>>(placeholders_id())
            .push(placeholder);
    });
}

fn last_noop(painter: &Painter) -> Option<ShapeIdx> {
    let mut found = None;
    let mut index = 0usize;
    painter.for_each_shape(|clipped| {
        if matches!(&clipped.shape, Shape::Noop) {
            found = Some(ShapeIdx(index));
        }
        index += 1;
    });
    found
}

fn finalize_placeholders(ctx: &Context, mark: usize) {
    let placeholders = ctx.data_mut(|data| {
        let all = data.get_temp_mut_or_default::<Vec<GlassPlaceholder>>(placeholders_id());
        if mark > all.len() {
            return Vec::new();
        }
        all.split_off(mark)
    });
    for placeholder in placeholders {
        finalize_placeholder(ctx, placeholder);
    }
}

fn finalize_placeholder(ctx: &Context, placeholder: GlassPlaceholder) {
    let Some(rect) = card_rect(ctx, placeholder.id) else {
        // Wait for a real card rectangle; never guess full window.
        ctx.request_repaint();
        return;
    };
    if let Some(frame) = placeholder.frame {
        // Recover content bounds before painting the translucent frame.
        let content = rect - frame.total_margin();
        let card = frame.widget_rect(content);
        if !card.is_finite() || !card.is_positive() {
            ctx.request_repaint();
            return;
        }
        // Popup frames can predate the surface scope; frost the reserved paint.
        let mut frame = frame;
        frame.fill = frost_frame_fill(ctx, frame.fill);
        let shape = Shape::Vec(vec![
            card_callback(placeholder.capture_id, card, placeholder.painter.opacity()),
            frame.paint(content),
        ]);
        placeholder.painter.set(placeholder.shape, shape);
    } else {
        if !rect.is_finite() || !rect.is_positive() {
            ctx.request_repaint();
            return;
        }
        placeholder.painter.set(
            placeholder.shape,
            card_callback(placeholder.capture_id, rect, placeholder.painter.opacity()),
        );
    }
}

fn card_rect(ctx: &Context, id: Id) -> Option<Rect> {
    let pass = ctx.cumulative_pass_nr();
    let saved = ctx
        .data(|data| data.get_temp::<(u64, Rect)>(card_rect_id(id)))
        .filter(|(at, _)| *at == pass)
        .map(|(_, rect)| rect);
    saved
        .or_else(|| ctx.memory(|memory| memory.area_rect(id)))
        .or_else(|| ctx.read_response(id).map(|response| response.rect))
        .filter(|rect| rect.is_finite() && rect.is_positive())
}

fn card_callback(capture_id: u64, rect: Rect, opacity: f32) -> Shape {
    let callback = egui_wgpu::Callback::new_paint_callback(rect, CardBackdrop { capture_id });
    if let Some(callback) = callback.callback.downcast_ref::<egui_wgpu::Callback>() {
        callback.set_backdrop_opacity(opacity);
    }
    Shape::Callback(callback)
}

/// Draws one captured blurred UI image only inside a card's rectangle.
struct CardBackdrop {
    capture_id: u64,
}

impl egui_wgpu::CallbackTrait for CardBackdrop {
    fn requests_backdrop_capture(&self) -> bool {
        true
    }

    fn backdrop_capture_id(&self) -> u64 {
        self.capture_id
    }

    fn paint(
        &self,
        info: PaintCallbackInfo,
        pass: &mut wgpu::RenderPass<'static>,
        resources: &CallbackResources,
    ) {
        let Some(images) = resources.get::<egui_wgpu::BackdropImages>() else {
            return;
        };
        let Some(image) = images.get(self.capture_id) else {
            return;
        };
        let card = info.viewport_in_pixels();
        let clip = info.clip_rect_in_pixels();
        let left = card.left_px.max(clip.left_px);
        let top = card.top_px.max(clip.top_px);
        let right = (card.left_px + card.width_px).min(clip.left_px + clip.width_px);
        let bottom = (card.top_px + card.height_px).min(clip.top_px + clip.height_px);
        if right <= left || bottom <= top {
            return;
        }
        // `ViewportInPixels` clamps both rectangles to the screen.
        pass.set_scissor_rect(
            left as u32,
            top as u32,
            (right - left) as u32,
            (bottom - top) as u32,
        );
        // Full-window texture coordinates; clip to the card.
        pass.set_viewport(
            0.0,
            0.0,
            info.screen_size_px[0] as f32,
            info.screen_size_px[1] as f32,
            0.0,
            1.0,
        );
        pass.set_pipeline(image.pipeline.as_ref());
        pass.set_bind_group(0, image.bind_group.as_ref(), &[]);
        pass.draw(0..3, 0..1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui_wgpu::CallbackTrait as _;

    #[test]
    fn hidden_scrollbars_keep_their_allocation() {
        let mut base = egui::style::ScrollStyle::solid();
        base.bar_width = 7.0;
        let allocated = base.allocated_width();
        let hidden = scroll_style(base, false);
        assert!(hidden.floating);
        assert_eq!(hidden.allocated_width(), allocated);
        assert_eq!(hidden.floating_width, base.bar_width);
        assert_eq!(hidden.dormant_handle_opacity, 0.0);
        assert_eq!(hidden.active_handle_opacity, 0.0);
        assert_eq!(hidden.interact_handle_opacity, 0.0);
        assert_eq!(hidden.dormant_background_opacity, 0.0);
        assert_eq!(hidden.active_background_opacity, 0.0);
        assert_eq!(hidden.interact_background_opacity, 0.0);
    }

    #[test]
    fn modal_and_menu_bars_ignore_hover_and_follow_motion() {
        let mut base = egui::style::ScrollStyle::floating();
        base.dormant_handle_opacity = 0.3;
        base.dormant_background_opacity = 0.2;
        base.active_handle_opacity = 0.6;
        base.active_background_opacity = 0.4;
        base.interact_handle_opacity = 1.0;
        base.interact_background_opacity = 0.7;
        let idle = interaction_scroll_style(base, true, 0.0);
        for opacity in [
            idle.dormant_handle_opacity,
            idle.dormant_background_opacity,
            idle.active_handle_opacity,
            idle.active_background_opacity,
            idle.interact_handle_opacity,
            idle.interact_background_opacity,
        ] {
            assert_eq!(opacity, 0.0);
        }
        let moving = interaction_scroll_style(base, true, 1.0);
        assert_eq!(moving.dormant_handle_opacity, 0.0);
        assert_eq!(moving.dormant_background_opacity, 0.0);
        assert_eq!(moving.active_handle_opacity, 0.6);
        assert_eq!(moving.interact_handle_opacity, 1.0);
        assert_eq!(moving.interact_background_opacity, 0.7);
        let half = interaction_scroll_style(base, true, 0.5);
        assert_eq!(half.active_handle_opacity, 0.3);
        let ui_style = scroll_style(base, true);
        assert_eq!(ui_style.dormant_handle_opacity, 0.3);
        assert_eq!(ui_style.active_handle_opacity, 0.6);
    }

    #[test]
    fn bar_motion_rises_fast_then_eases_out() {
        let dt = 1.0 / 60.0;
        let frame = dt / SCROLL_RISE;
        assert!((next_engagement(0.0, true, dt, false) - frame).abs() < 1e-6);
        let mut level = 1.0;
        let mut frames = 0;
        while level > 0.0 {
            level = next_engagement(level, false, dt, false);
            frames += 1;
        }
        assert_eq!(level, 0.0);
        assert!((frames as f32 - SCROLL_FADE / dt).abs() <= 1.0);
        assert_eq!(next_engagement(0.0, true, dt, true), 1.0);
        assert_eq!(next_engagement(1.0, false, dt, true), 0.0);
    }

    #[test]
    fn bars_start_hidden_without_motion() {
        let ctx = Context::default();
        let card = Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(400.0, 300.0));
        assert!(!is_wheel_scrolling(&ctx));
        assert!(!is_bar_drag(&ctx, card, 20.0));
        assert_eq!(scroll_engagement(&ctx, card, 20.0), 0.0);
    }

    #[test]
    fn frost_off_is_identity_for_cards_and_plain_ui() {
        let ctx = Context::default();
        install(&ctx, &LayoutSettings::default(), &Appearance::default());
        let mut t = Tokens::new(&Appearance::default());
        t.surface = Color32::from_rgba_unmultiplied(10, 20, 30, 100);
        t.paper = Color32::from_rgba_unmultiplied(40, 50, 60, 120);
        for kind in [SurfaceKind::Plain, SurfaceKind::Modal, SurfaceKind::Menu] {
            assert_eq!(tokens(&ctx, kind, t), t);
        }
        for fill in [
            Color32::from_rgb(10, 20, 30),
            Color32::from_rgba_unmultiplied(70, 80, 90, theme::GLASS_ALPHA),
        ] {
            assert_eq!(frost_frame_fill(&ctx, fill), fill);
        }
    }

    #[test]
    fn frost_on_blurs_policy_without_requiring_a_picture() {
        let ctx = Context::default();
        let layout = LayoutSettings {
            frosted_glass: true,
            ..LayoutSettings::default()
        };
        // Default Appearance has no picture and Picture behind interface off.
        install(&ctx, &layout, &Appearance::default());
        let mut t = Tokens::new(&Appearance::default());
        t.surface = Color32::from_rgba_unmultiplied(10, 20, 30, 255);
        t.paper = Color32::from_rgba_unmultiplied(40, 50, 60, 255);
        t.glass = Color32::from_rgba_unmultiplied(70, 80, 90, theme::GLASS_ALPHA);
        t.frost = Color32::from_rgba_unmultiplied(70, 80, 90, 150);
        assert_eq!(tokens(&ctx, SurfaceKind::Plain, t), t);
        for kind in [SurfaceKind::Modal, SurfaceKind::Menu] {
            let frosted = tokens(&ctx, kind, t);
            assert_eq!(frosted.surface.a(), 158);
            assert_eq!(frosted.paper.a(), 158);
            assert_eq!(
                frosted.surface,
                Color32::from_rgba_unmultiplied(10, 20, 30, 158)
            );
            assert_eq!(
                frosted.paper,
                Color32::from_rgba_unmultiplied(40, 50, 60, 158)
            );
            assert_eq!(
                frosted.glass,
                Color32::from_rgba_unmultiplied(70, 80, 90, 151)
            );
            assert_eq!(frosted.frost, t.frost);
            assert_eq!(frost_fill(frosted.glass), frosted.glass);
        }
    }

    #[test]
    fn scroll_only_scopes_keep_ordinary_colors() {
        let ctx = Context::default();
        let layout = LayoutSettings {
            frosted_glass: true,
            ..LayoutSettings::default()
        };
        install(&ctx, &layout, &Appearance::default());
        let mut t = Tokens::new(&Appearance::default());
        t.surface = Color32::from_rgba_unmultiplied(10, 20, 30, 255);
        t.paper = Color32::from_rgba_unmultiplied(40, 50, 60, 255);
        for kind in [SurfaceKind::MenuScroll, SurfaceKind::ModalScroll] {
            assert_eq!(tokens(&ctx, kind, t), t);
        }
    }

    #[test]
    fn capture_ids_are_nonzero_layer_and_registration_specific() {
        let id = Id::unique("capture-test");
        let layer = egui::LayerId::new(egui::Order::Foreground, id);
        let first = capture_id(layer, 0);
        assert_ne!(first, 0);
        assert_ne!(first, capture_id(layer, 1));
        assert_ne!(
            first,
            capture_id(egui::LayerId::new(egui::Order::Background, id), 0)
        );
    }

    #[test]
    fn capture_serial_survives_install() {
        let ctx = Context::default();
        let layout = LayoutSettings::default();
        install(&ctx, &layout, &Appearance::default());
        let first = next_capture_serial(&ctx);
        install(&ctx, &layout, &Appearance::default());
        let second = next_capture_serial(&ctx);
        assert_ne!(first, second);
    }

    #[test]
    fn existing_picture_veil_is_not_applied_twice() {
        let ctx = Context::default();
        let layout = LayoutSettings {
            frosted_glass: true,
            ..LayoutSettings::default()
        };
        install(&ctx, &layout, &Appearance::default());
        let mut t = Tokens::new(&Appearance::default());
        t.surface = Color32::from_rgba_unmultiplied(10, 20, 30, 158);
        t.paper = Color32::from_rgba_unmultiplied(40, 50, 60, 158);
        let glass = t.glass;
        t.glass = Color32::from_rgba_unmultiplied(glass.r(), glass.g(), glass.b(), 151);
        let frosted = tokens(&ctx, SurfaceKind::Menu, t);
        assert_eq!(frosted, t);
    }

    #[test]
    fn frost_fill_preserves_existing_washes() {
        let glass = Color32::from_rgba_unmultiplied(70, 80, 90, theme::GLASS_ALPHA);
        let frosted = frost_fill(glass);
        assert_eq!(frosted.a(), 151);
        assert_eq!(frost_fill(frosted), frosted);
        let picture = Color32::from_rgba_unmultiplied(10, 20, 30, 158);
        assert_eq!(frost_fill(picture), picture);
        let frost = Color32::from_rgba_unmultiplied(70, 80, 90, 150);
        assert_eq!(frost_fill(frost), frost);
    }

    #[test]
    fn popup_frame_paint_is_frosted() {
        fn fills(shape: &Shape, out: &mut Vec<Color32>) {
            match shape {
                Shape::Rect(rect) => out.push(rect.fill),
                Shape::Vec(children) => {
                    for child in children {
                        fills(child, out);
                    }
                }
                _ => {}
            }
        }

        let ctx = Context::default();
        install(
            &ctx,
            &LayoutSettings {
                frosted_glass: true,
                ..LayoutSettings::default()
            },
            &Appearance::default(),
        );
        let rect = Rect::from_min_size(egui::pos2(10.0, 10.0), egui::vec2(100.0, 80.0));
        let mut painted = Vec::new();
        ctx.run_ui(egui::RawInput::default(), |ui| {
            let painter = ui.painter().clone();
            let shape = painter.add(Shape::Noop);
            let id = ui.layer_id().id;
            set_card_rect(ui.ctx(), id, rect);
            finalize_placeholder(
                ui.ctx(),
                GlassPlaceholder {
                    painter: painter.clone(),
                    shape,
                    id,
                    capture_id: 1,
                    frame: Some(
                        Frame::new().fill(Color32::from_rgba_unmultiplied(10, 20, 30, 255)),
                    ),
                },
            );
            painter.for_each_shape(|clipped| fills(&clipped.shape, &mut painted));
        })
        .drop_without_applying_deltas();
        assert!(
            painted.contains(&Color32::from_rgba_unmultiplied(10, 20, 30, 158)),
            "frame fill was not frosted: {painted:?}"
        );
    }

    #[test]
    fn surface_scopes_restore_the_previous_family() {
        let ctx = Context::default();
        assert_eq!(active_kind(&ctx), None);
        with(&ctx, SurfaceKind::Menu, || {
            assert_eq!(active_kind(&ctx), Some(SurfaceKind::Menu));
            with(&ctx, SurfaceKind::Modal, || {
                assert_eq!(active_kind(&ctx), Some(SurfaceKind::Modal));
            });
            assert_eq!(active_kind(&ctx), Some(SurfaceKind::Menu));
        });
        assert_eq!(active_kind(&ctx), None);
    }

    #[test]
    fn card_capture_has_a_stable_independent_id() {
        let callback = CardBackdrop { capture_id: 42 };
        assert!(callback.requests_backdrop_capture());
        assert_eq!(callback.backdrop_capture_id(), 42);
    }
}
