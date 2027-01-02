//! The one modal: a centred card over a dimmed window, and its parts.

use egui::{
    Align, Align2, Button, Color32, Context, Frame, Id, Key, Label, Layout, Margin, Modal,
    ModalResponse, Rect, RichText, Stroke, Ui, Vec2, pos2, vec2,
};

use eframe::egui::PaintCallbackInfo;
use eframe::egui_wgpu::{self, CallbackResources, wgpu};

use crate::icons::Icon;
use crate::shared;
use crate::theme::{self, Tokens};

/// Room for the switch beside a switch card's words.
const SWITCH_ROOM: f32 = 48.0;
const GLASS_BACKDROP: &str = "modal-glass-backdrop";

fn glass_backdrop_id() -> Id {
    Id::unique(GLASS_BACKDROP)
}

/// Enables a renderer-level capture for the current frame's standard dialogs.
pub(crate) fn set_glass_backdrop(ctx: &Context, enabled: bool) {
    ctx.data_mut(|data| data.insert_temp(glass_backdrop_id(), enabled));
}

struct ModalBackdrop;

impl egui_wgpu::CallbackTrait for ModalBackdrop {
    fn requests_backdrop_capture(&self) -> bool {
        true
    }

    fn paint(
        &self,
        _info: PaintCallbackInfo,
        pass: &mut wgpu::RenderPass<'static>,
        resources: &CallbackResources,
    ) {
        let Some(image) = resources.get::<egui_wgpu::BackdropImage>() else {
            return;
        };
        pass.set_pipeline(image.pipeline.as_ref());
        pass.set_bind_group(0, image.bind_group.as_ref(), &[]);
        pass.draw(0..3, 0..1);
    }
}

/// Window edge a modal keeps clear on every side.
const EDGE: Vec2 = vec2(32.0, 28.0);
/// The room a modal may fill in a window of `screen` points.
pub fn room_for(screen: Vec2) -> Vec2 {
    (screen - 2.0 * EDGE).max(vec2(120.0, 90.0))
}

/// The room a modal may fill in `ctx`'s window.
pub fn room(ctx: &Context) -> Vec2 {
    room_for(ctx.content_rect().size())
}

/// The measured room left for a sheet body in `ui`, after whatever is
/// already drawn, less `reserve` for a footer still to come; min 160pt.
pub fn measured_body(ui: &Ui, reserve: f32) -> f32 {
    (ui.available_height() - reserve).max(160.0)
}

/// A modal card, always in the middle of the window.
///
/// Width is limited by [`Dialog::width`]; the height hugs the
/// content, scrolling when the room runs out.
pub struct Dialog {
    id: Id,
    margin: i8,
    width: Option<f32>,
    instant: bool,
    top: bool,
}

impl Dialog {
    pub fn new(id: impl egui::AsIdSalt) -> Self {
        Self {
            id: Id::unique(id),
            margin: 16,
            width: None,
            instant: false,
            top: false,
        }
    }

    /// The card's inner margin; panels that draw to their edges pass 0.
    pub fn margin(mut self, margin: i8) -> Self {
        self.margin = margin;
        self
    }

    /// Limits the card's inner width; the height fits the content.
    pub fn width(mut self, width: f32) -> Self {
        self.width = Some(width);
        self
    }

    /// Shows at the fitted height at once, with no grow morph.
    pub fn instant(mut self) -> Self {
        self.instant = true;
        self
    }

    /// Anchors the card in the upper third instead of centring it.
    pub fn anchored_top(mut self) -> Self {
        self.top = true;
        self
    }

    /// Draws the card; a click outside or Escape asks it to close.
    pub fn show<R>(self, ctx: &Context, add: impl FnOnce(&mut Ui) -> R) -> ModalResponse<R> {
        crate::surface::with(ctx, crate::surface::SurfaceKind::Modal, || {
            self.show_scoped(ctx, add)
        })
    }

    fn show_scoped<R>(self, ctx: &Context, add: impl FnOnce(&mut Ui) -> R) -> ModalResponse<R> {
        let t = Tokens::get(ctx);
        let frame = Frame::new()
            .fill(t.surface)
            .stroke(Stroke::new(1.0, t.line.lerp_to_gamma(t.surface, 0.5)))
            .corner_radius(t.radius_lg)
            .inner_margin(Margin::same(self.margin))
            .shadow(ctx.global_style().visuals.window_shadow);
        // egui's own area: centred, keyed by the dialog, so focus stays in.
        let layer = crate::z_order::layer(crate::z_order::Tier::Modal, self.id);
        crate::z_order::register(ctx, crate::z_order::Tier::Modal, layer);
        let blur = ctx
            .data(|data| data.get_temp::<bool>(glass_backdrop_id()))
            .unwrap_or(false);
        if blur {
            let screen = ctx.content_rect();
            let callback = egui_wgpu::Callback::new_paint_callback(screen, ModalBackdrop);
            crate::z_order::painter_on(ctx, layer).add(egui::Shape::Callback(callback));
        }
        // Claiming the inner size makes the card fill (or fit) the room.
        let room = room(ctx);
        let walls = Vec2::splat(2.0 * f32::from(self.margin));
        let inner_w = (room.x - walls.x)
            .min(self.width.unwrap_or(room.x))
            .max(0.0);
        let size = vec2(inner_w + walls.x, room.y);
        let mut area = Modal::default_area(self.id).default_size(size);
        if self.top {
            // Launchers sit in the upper third, where the eye lands.
            let drop = (ctx.content_rect().height() * 0.13).clamp(24.0, 128.0);
            area = area.anchor(Align2::CENTER_TOP, vec2(0.0, drop));
        } else {
            area = area.constrain(true);
        }
        let response = Modal::new(self.id)
            .area(area)
            .frame(frame)
            .backdrop_color(backdrop(&t))
            .show(ctx, |ui| {
                crate::surface::root(ui);
                ui.set_width(inner_w);
                // Room height every frame so a taller view can regrow.
                let room_h = (room.y - walls.y).max(0.0);
                ui.set_max_size(vec2(inner_w, room_h));
                let mut shown: f32 = ui.data_mut(|data| {
                    *data.get_temp_mut_or_insert_with(self.id.with("shown-h"), || -1.0f32)
                });
                let (cap, min_h) = if self.instant {
                    (room_h, 0.0)
                } else {
                    let cap = if shown < 0.0 {
                        room_h
                    } else {
                        (shown + 24.0).min(room_h)
                    };
                    let min_h = if shown >= 0.0 { shown.min(room_h) } else { 0.0 };
                    (cap, min_h)
                };
                if min_h > 0.0 {
                    ui.set_min_height(min_h);
                }
                // The room is the goal while content overflows; +24 measures.
                let inner =
                    ui.allocate_ui_with_layout(vec2(inner_w, cap), *ui.layout(), |ui| add(ui));
                let natural = inner.response.rect.height();
                let target = if self.instant {
                    natural.min(room_h)
                } else if natural < cap - 0.5 {
                    natural
                } else {
                    room_h
                };
                shown = if self.instant {
                    target
                } else {
                    let glide =
                        shared::popup_tuning::grow(ui.ctx(), shared::popup_tuning::Grow::SHIPPED);
                    shared::choreo::grow_with(
                        ui.ctx(),
                        self.id.with("h"),
                        target,
                        glide.secs,
                        glide.ease,
                    )
                };
                ui.data_mut(|data| data.insert_temp(self.id.with("shown-h"), shown));
                inner.inner
            });
        crate::surface::set_card_rect(ctx, self.id, response.response.rect);
        ctx.input_mut(|i| i.smooth_scroll_delta = egui::Vec2::ZERO);
        response
    }
}

/// Shared confirmation alert builder over [`Dialog`].
pub struct ConfirmAlert<'a> {
    id: Id,
    width: f32,
    mark: Option<(Icon, Color32)>,
    title: &'a str,
    message: Option<&'a str>,
    confirm_label: &'a str,
    cancel_label: &'a str,
    destructive: bool,
    enter_confirms: bool,
}

impl<'a> ConfirmAlert<'a> {
    pub fn new(id: impl egui::AsIdSalt, title: &'a str, confirm_label: &'a str) -> Self {
        Self {
            id: Id::unique(id),
            width: 390.0,
            mark: None,
            title,
            message: None,
            confirm_label,
            cancel_label: "Cancel",
            destructive: false,
            enter_confirms: false,
        }
    }

    pub fn width(mut self, width: f32) -> Self {
        self.width = width;
        self
    }

    pub fn mark(mut self, icon: Icon, tint: Color32) -> Self {
        self.mark = Some((icon, tint));
        self
    }

    pub fn message(mut self, message: &'a str) -> Self {
        self.message = Some(message);
        self
    }

    pub fn cancel_label(mut self, label: &'a str) -> Self {
        self.cancel_label = label;
        self
    }

    pub fn destructive(mut self, destructive: bool) -> Self {
        self.destructive = destructive;
        self
    }

    pub fn enter_confirms(mut self, enter_confirms: bool) -> Self {
        self.enter_confirms = enter_confirms;
        self
    }

    /// Shows the alert; `Some(true)` confirms and `Some(false)` cancels.
    pub fn show(self, ctx: &Context) -> Option<bool> {
        self.show_with(ctx, |_, _| {})
    }

    /// Shows the alert with extra body content and a mutable confirm label.
    pub fn show_with(self, ctx: &Context, body: impl FnOnce(&mut Ui, &mut String)) -> Option<bool> {
        let t = crate::surface::tokens(ctx, crate::surface::SurfaceKind::Modal, Tokens::get(ctx));
        let mut choice = None;
        let mut label = self.confirm_label.to_owned();
        let shown = Dialog::new(self.id).width(self.width).show(ctx, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = 10.0;
            heading(ui, self.mark, self.title, self.message, &t);
            body(ui, &mut label);
            ui.add_space(2.0);
            let fill = if self.destructive { t.danger } else { t.accent };
            let enter = self.enter_confirms
                && ui.ctx().memory(|m| m.focused().is_none())
                && ui.input(|i| i.key_pressed(Key::Enter));
            buttons(ui, |ui| {
                if primary(ui, &label, fill, &t).clicked() || enter {
                    choice = Some(true);
                }
                if quiet(ui, self.cancel_label, &t).clicked() {
                    choice = Some(false);
                }
            });
        });
        if choice.is_none() && shown.should_close() {
            choice = Some(false);
        }
        choice
    }
}

/// Modal header with optional icon, strong title, trailing UI, and Close.
pub fn header_bar(
    ui: &mut Ui,
    icon: Option<Icon>,
    title_text: &str,
    close_label: &str,
    trailing: impl FnOnce(&mut Ui),
) -> bool {
    let t = Tokens::get(ui.ctx());
    ui.horizontal(|ui| {
        if let Some(icon) = icon {
            ui.add(icon.image(ui, 18.0).tint(t.ink));
        }
        let head = RichText::new(title_text).size(t.text + 2.5);
        ui.label(head.color(t.ink).strong());
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let shut = shared::small_icon_button(ui, Icon::Close, close_label).clicked();
            trailing(ui);
            shut
        })
        .inner
    })
    .inner
}

/// Dim enough to set the card apart, light enough to keep the place.
fn backdrop(t: &Tokens) -> Color32 {
    crate::theme::dim(t)
}

/// A card's heading alone.
pub fn title(ui: &mut Ui, text: &str, t: &Tokens) {
    heading(ui, None, text, None, t);
}

/// The modal's header: title optically centered, a close at its corner.
pub fn title_bar(ui: &mut Ui, text: &str, t: &Tokens) -> egui::Response {
    let room = vec2(ui.available_width(), 34.0);
    let (rect, _) = ui.allocate_exact_size(room, egui::Sense::hover());
    let strong = RichText::new(text).font(theme::medium(17.0)).color(t.ink);
    let slot = egui::Rect::from_center_size(rect.center(), room);
    ui.put(slot, Label::new(strong));
    let close =
        egui::Rect::from_center_size(pos2(rect.right() - 16.0, rect.center().y), vec2(30.0, 30.0));
    let response = ui.interact(
        close,
        ui.scope_id().with(("sheet-close", text)),
        egui::Sense::click(),
    );
    let hovering = response.hovered() || ui.rect_contains_pointer(close);
    if hovering {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    ui.painter().circle_filled(
        close.center(),
        15.0,
        t.ink.gamma_multiply(if hovering { 0.10 } else { 0.05 }),
    );
    let glyph = egui::Rect::from_center_size(close.center(), vec2(16.0, 16.0));
    Icon::Close
        .image(ui, 16.0)
        .tint(t.muted)
        .paint_at(ui, glyph);
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, "Close sheet"));
    response
}

/// An optional mark, the question, and a quieter line under it.
pub fn heading(
    ui: &mut Ui,
    mark: Option<(Icon, Color32)>,
    title: &str,
    message: Option<&str>,
    t: &Tokens,
) {
    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = 10.0;
        if let Some((icon, tint)) = mark {
            ui.add(icon.image(ui, 18.0).tint(tint));
        }
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 4.0;
            let text = RichText::new(title).font(theme::medium(15.0)).color(t.ink);
            ui.add(Label::new(text).wrap());
            if let Some(message) = message {
                ui.add(Label::new(RichText::new(message).color(t.muted)).wrap());
            }
        });
    });
}

/// A right-aligned row: the first button added sits rightmost.
pub fn buttons(ui: &mut Ui, add: impl FnOnce(&mut Ui)) {
    // Only as tall as a row: a filled row holds the card at its tallest.
    let room = vec2(ui.available_width(), ui.spacing().interact_size.y);
    ui.allocate_ui_with_layout(room, Layout::right_to_left(Align::Center), add);
}

/// The filled button that does the thing.
pub fn primary(ui: &mut Ui, label: &str, fill: Color32, t: &Tokens) -> egui::Response {
    let button = shared::primary_button(ui, None, label, fill, t).min_size(vec2(84.0, 30.0));
    ui.add(button)
}

/// A quiet button held in its own outline, so it reads as a target.
pub fn secondary(ui: &mut Ui, label: &str, t: &Tokens) -> egui::Response {
    let button = Button::new(RichText::new(label).color(t.ink))
        .fill(t.paper)
        .stroke(Stroke::new(1.0, t.line))
        .corner_radius(t.radius)
        .min_size(vec2(84.0, 30.0));
    ui.add(button)
        .on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// A quiet button beside it.
pub fn quiet(ui: &mut Ui, label: &str, t: &Tokens) -> egui::Response {
    let button = Button::new(RichText::new(label).color(t.ink))
        .corner_radius(t.radius)
        .min_size(vec2(72.0, 30.0));
    ui.add(button)
        .on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// A switch with its meaning; `warn` tints the card while it's on.
pub fn switch_card(
    ui: &mut Ui,
    on: &mut bool,
    label: &str,
    note: &str,
    warn: Option<Color32>,
    t: &Tokens,
) {
    let hot = warn.filter(|_| *on);
    let fill = hot.map_or(Color32::TRANSPARENT, |c| c.gamma_multiply(0.1));
    let line = hot.map_or(t.line, |c| c.gamma_multiply(0.5));
    Frame::new()
        .fill(fill)
        .stroke(Stroke::new(1.0, line))
        .corner_radius(t.radius)
        .inner_margin(Margin::symmetric(12, 10))
        .show(ui, |ui| {
            // Words in the flow beside the switch; a row would centre them low.
            ui.set_width(ui.available_width());
            let room = (ui.available_width() - SWITCH_ROOM).max(0.0);
            let layout = Layout::top_down(Align::Min);
            let words = ui.allocate_ui_with_layout(vec2(room, 0.0), layout, |ui| {
                ui.set_width(room);
                ui.spacing_mut().item_spacing.y = 2.0;
                let ink = hot.unwrap_or(t.ink);
                ui.add(Label::new(RichText::new(label).color(ink)).wrap());
                let small = RichText::new(note).size(t.text_small).color(t.muted);
                ui.add(Label::new(small).wrap());
            });
            let mid = pos2(ui.max_rect().right() - 18.0, words.response.rect.center().y);
            let at = Rect::from_center_size(mid, vec2(36.0, 20.0));
            ui.put(at, |ui: &mut Ui| shared::switch(ui, on, label));
        });
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    /// Rust files under `dir`, with their text.
    fn sources(dir: &Path, out: &mut Vec<(String, String)>) {
        let Ok(entries) = std::fs::read_dir(dir) else {
            return;
        };
        for path in entries.flatten().map(|e| e.path()) {
            if path.is_dir() {
                sources(&path, out);
            } else if path.extension().is_some_and(|e| e == "rs") {
                let text = std::fs::read_to_string(&path).unwrap_or_default();
                out.push((path.display().to_string(), text));
            }
        }
    }

    #[test]
    fn every_modal_goes_through_the_dialog() {
        let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let mut files = Vec::new();
        sources(&src, &mut files);
        assert!(files.len() > 10, "found the sources");
        let own = |p: &str| p.ends_with("modal.rs");
        let needle = ["Modal", "::new("].concat();
        let stray: Vec<&str> = (files.iter())
            .filter(|(p, text)| !own(p) && text.contains(&needle))
            .map(|(p, _)| p.as_str())
            .collect();
        assert!(stray.is_empty(), "use modal::Dialog in {stray:?}");
    }

    #[test]
    fn instant_dialog_adapts_height_without_stale_lag() {
        let ctx = egui::Context::default();
        let input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(800.0, 600.0))),
            ..Default::default()
        };
        // Frame 1: tall content
        let mut out1 = ctx.run_ui(input.clone(), |ui| {
            let _ = super::Dialog::new("test-instant")
                .instant()
                .show(ui.ctx(), |ui| {
                    ui.allocate_exact_size(vec2(200.0, 400.0), egui::Sense::hover());
                });
        });
        out1.textures_delta.clear();
        let shown1: f32 = ctx
            .data(|d| d.get_temp(egui::Id::unique("test-instant").with("shown-h")))
            .unwrap();
        assert!((shown1 - 400.0).abs() < 1.0);

        // Frame 2: short content immediately adapts
        let mut out2 = ctx.run_ui(input, |ui| {
            let _ = super::Dialog::new("test-instant")
                .instant()
                .show(ui.ctx(), |ui| {
                    ui.allocate_exact_size(vec2(200.0, 100.0), egui::Sense::hover());
                });
        });
        out2.textures_delta.clear();
        let shown2: f32 = ctx
            .data(|d| d.get_temp(egui::Id::unique("test-instant").with("shown-h")))
            .unwrap();
        assert!((shown2 - 100.0).abs() < 1.0);
    }
}
