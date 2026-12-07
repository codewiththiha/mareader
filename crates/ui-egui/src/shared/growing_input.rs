//! Minimalist thin-outlined growing text input with an inline `->` send glyph.
//!
//! Shared between page Notes and Reactive recall: no outer card wrapper, smooth
//! height animation as lines wrap or unwrap, and a frameless `->` overlay.

use egui::{
    Align, Color32, CornerRadius, CursorIcon, FontId, Frame, Id, Key, KeyboardShortcut, Layout,
    Margin, Modifiers, Pos2, Rect, Response, RichText, ScrollArea, Sense, Shadow, Shape, Stroke,
    StrokeKind, TextEdit, Ui, UiBuilder, Vec2, WidgetInfo, WidgetType, pos2, vec2,
};

use crate::shared::engine;
use crate::shared::{self, choreo};
use crate::theme::Tokens;

const CORNER: u8 = 12;
const MIN_H: f32 = 58.0;
const PAD_LEFT: f32 = 14.0;
const PAD_RIGHT: f32 = 36.0;
const PAD_Y: f32 = 13.0;
const SEND_HIT: f32 = 26.0;
const GROW_SECS: f32 = 0.14;
const FOCUS_SECS: f32 = 0.16;

/// Outcome of drawing a [`GrowingInput`].
pub struct GrowingOutput {
    pub response: Response,
    pub rect: Rect,
    pub submitted: bool,
}

/// Minimalist input with smooth height growth and inline `->` send icon.
pub struct GrowingInput<'a> {
    text: &'a mut String,
    id: Id,
    hint: &'a str,
    send_label: &'a str,
    send_shortcut: Option<&'a str>,
    send_enabled: bool,
    enter_sends: bool,
    busy: bool,
    max_height: f32,
    alpha: f32,
    inert: bool,
    rise: f32,
}

/// Starts a shared minimalist [`GrowingInput`].
pub fn growing_input<'a>(text: &'a mut String, id: Id) -> GrowingInput<'a> {
    GrowingInput {
        text,
        id,
        hint: "",
        send_label: "Send",
        send_shortcut: None,
        send_enabled: true,
        enter_sends: false,
        busy: false,
        max_height: 220.0,
        alpha: 1.0,
        inert: false,
        rise: 0.0,
    }
}

impl<'a> GrowingInput<'a> {
    pub fn hint(mut self, hint: &'a str) -> Self {
        self.hint = hint;
        self
    }

    pub fn send_label(mut self, label: &'a str) -> Self {
        self.send_label = label;
        self
    }

    pub fn send_shortcut(mut self, shortcut: Option<&'a str>) -> Self {
        self.send_shortcut = shortcut;
        self
    }

    pub fn send_enabled(mut self, enabled: bool) -> Self {
        self.send_enabled = enabled;
        self
    }

    /// `Enter` submits (`Shift+Enter` newline); else `Cmd/Ctrl+Enter` submits.
    pub fn enter_sends(mut self, enter_sends: bool) -> Self {
        self.enter_sends = enter_sends;
        self
    }

    /// Shows a quiet spinner in place of `->` while awaiting a reply.
    pub fn busy(mut self, busy: bool) -> Self {
        self.busy = busy;
        self
    }

    pub fn max_height(mut self, max_height: f32) -> Self {
        self.max_height = max_height.max(MIN_H);
        self
    }

    /// How solid the input paints, `0..=1`.
    pub fn alpha(mut self, alpha: f32) -> Self {
        self.alpha = alpha.clamp(0.0, 1.0);
        self
    }

    /// Takes no answer and asks for no focus.
    pub fn inert(mut self, inert: bool) -> Self {
        self.inert = inert;
        self
    }

    /// Paints `rise` points below the layout slot, so an entrance bounces up.
    pub fn rise(mut self, rise: f32) -> Self {
        self.rise = rise;
        self
    }

    pub fn show(self, ui: &mut Ui) -> GrowingOutput {
        let t = Tokens::get(ui.ctx());
        let ctx = ui.ctx().clone();
        let width = ui.available_width().max(120.0);
        let text_w = (width - PAD_LEFT - PAD_RIGHT).max(40.0);
        let font = FontId::proportional(t.text);

        let focused_before = ui.memory(|m| m.has_focus(self.id));
        let key_sent =
            !self.busy && !self.inert && consume_submit_key(ui, focused_before, self.enter_sends);

        let target_h = measure_box_height(ui, self.text, self.hint, &font, text_w, self.max_height);
        let anim_h = choreo::grow(&ctx, self.id.with("grow-h"), target_h, GROW_SECS);
        // Reserve the slot; paint and hit `rise` points below it.
        let (slot, _) = ui.allocate_exact_size(vec2(width, anim_h), Sense::hover());
        let rect = slot.translate(vec2(0.0, self.rise));
        let shell = ui.interact(rect, self.id.with("shell"), Sense::click());

        let focused = ui.memory(|m| m.has_focus(self.id));
        let hovered = shell.hovered() || ui.rect_contains_pointer(rect);
        let lit = focus_factor(&ctx, self.id, focused);
        paint_minimal_box(ui, rect, (lit, hovered && !focused), &t, self.alpha);

        let inner = Rect::from_min_max(
            pos2(rect.left() + PAD_LEFT, rect.top() + PAD_Y),
            pos2(rect.right() - PAD_RIGHT, rect.bottom() - PAD_Y),
        );
        let flags = (self.enter_sends, self.busy, self.inert);
        let response = show_editor(
            ui, self.id, self.text, self.hint, &font, inner, flags, &t, self.alpha,
        );
        if shell.clicked() && !response.has_focus() && !self.inert {
            response.request_focus();
        }
        let clicked = paint_send_overlay(
            ui,
            rect,
            self.id,
            (self.send_label, self.send_shortcut),
            (self.send_enabled && !self.busy, self.busy),
            &t,
            self.alpha,
        );
        let submitted = (key_sent || clicked) && self.send_enabled && !self.busy;
        GrowingOutput {
            response,
            rect,
            submitted,
        }
    }
}

/// Thin-outlined frameless card matching [`GrowingInput`] for read states.
pub fn minimal_surface<R>(
    ui: &mut Ui,
    id: Id,
    t: &Tokens,
    add: impl FnOnce(&mut Ui) -> R,
) -> (Rect, R) {
    let shadow_slot = ui.painter().add(Shape::Noop);
    let edge = if t.dark {
        t.line.lerp_to_gamma(t.muted, 0.35)
    } else {
        t.line
    };
    let shown = Frame::new()
        .fill(t.paper)
        .stroke(Stroke::new(1.0, edge))
        .corner_radius(CornerRadius::same(CORNER))
        .inner_margin(Margin::symmetric(14, 11))
        .show(ui, |ui| {
            ui.set_width(ui.available_width().max(80.0));
            add(ui)
        });
    let rect = shown.response.rect;
    let _ = id;
    let shade = Shadow {
        offset: [0, 5],
        blur: 16,
        spread: 0,
        color: t.shadow.gamma_multiply(0.72),
    };
    ui.painter().set(
        shadow_slot,
        shade.as_shape(rect, CornerRadius::same(CORNER)),
    );
    (rect, shown.inner)
}

fn consume_submit_key(ui: &mut Ui, focused: bool, enter_sends: bool) -> bool {
    if enter_sends {
        focused && ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Enter))
    } else {
        ui.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::Enter))
    }
}

fn measure_box_height(
    ui: &Ui,
    text: &str,
    hint: &str,
    font: &FontId,
    wrap_width: f32,
    max_height: f32,
) -> f32 {
    let sample = if text.is_empty() {
        hint.to_owned()
    } else if text.ends_with('\n') {
        format!("{text}\u{200b}")
    } else {
        text.to_owned()
    };
    let galley = ui
        .painter()
        .layout(sample, font.clone(), Color32::PLACEHOLDER, wrap_width);
    (galley.size().y.ceil() + PAD_Y * 2.0).clamp(MIN_H, max_height)
}

fn focus_factor(ctx: &egui::Context, id: Id, focused: bool) -> f32 {
    let secs = crate::motion::secs(ctx, FOCUS_SECS);
    let raw = engine::follow_bool(ctx, id.with("focus-lit"), focused, secs);
    crate::motion::ease_out(raw)
}

fn paint_minimal_box(ui: &Ui, rect: Rect, (lit, hov): (f32, bool), t: &Tokens, alpha: f32) {
    let painter = ui.painter();
    let radius = CornerRadius::same(CORNER);
    let shade = Shadow {
        offset: [0, 5],
        blur: 16,
        spread: 0,
        color: t.shadow.gamma_multiply(0.72 * alpha),
    };
    painter.add(shade.as_shape(rect, radius));
    if lit > 0.01 {
        let halo_r = CornerRadius::same(CORNER.saturating_add(3));
        painter.rect_filled(
            rect.expand(2.5),
            halo_r,
            t.accent.gamma_multiply(0.11 * lit * alpha),
        );
    }
    let hover_edge = t.line.lerp_to_gamma(t.muted, if hov { 0.4 } else { 0.0 });
    let border = hover_edge.lerp_to_gamma(t.accent, 0.72 * lit);
    painter.rect(
        rect,
        radius,
        t.paper.gamma_multiply(alpha),
        Stroke::new(1.0, border.gamma_multiply(alpha)),
        StrokeKind::Inside,
    );
}

#[allow(clippy::too_many_arguments)]
fn show_editor(
    ui: &mut Ui,
    id: Id,
    text: &mut String,
    hint: &str,
    font: &FontId,
    inner: Rect,
    (enter_sends, busy, inert): (bool, bool, bool),
    t: &Tokens,
    alpha: f32,
) -> Response {
    let mut child = ui.new_child(
        UiBuilder::new()
            .max_rect(inner)
            .layout(Layout::top_down(Align::Min)),
    );
    ScrollArea::vertical()
        .id_salt(id.with("scroll"))
        .max_height(inner.height().max(18.0))
        .auto_shrink([false, false])
        .show(&mut child, |ui| {
            let hint_text = RichText::new(hint).color(t.muted.gamma_multiply(0.72 * alpha));
            let mut edit = TextEdit::multiline(text)
                .id(id)
                .hint_text(hint_text)
                .font(font.clone())
                .text_color(t.ink.gamma_multiply(alpha))
                .desired_rows(1)
                .desired_width(inner.width())
                .lock_focus(true)
                .frame(Frame::NONE)
                .margin(Margin::ZERO);
            if enter_sends {
                edit = edit.return_key(Some(KeyboardShortcut::new(Modifiers::SHIFT, Key::Enter)));
            }
            ui.add_enabled(!busy && !inert, edit)
        })
        .inner
}

/// Paints the inline `->` arrow (or spinner while `busy`) inside `rect`.
fn paint_send_overlay(
    ui: &mut Ui,
    rect: Rect,
    id: Id,
    (label, shortcut): (&str, Option<&str>),
    (enabled, busy): (bool, bool),
    t: &Tokens,
    alpha: f32,
) -> bool {
    let centre = pos2(rect.right() - 19.0, rect.bottom() - 19.0);
    let spot = Rect::from_center_size(centre, Vec2::splat(SEND_HIT));
    if busy {
        let mut child = ui.new_child(
            UiBuilder::new()
                .max_rect(spot)
                .layout(Layout::centered_and_justified(egui::Direction::LeftToRight)),
        );
        child.add(
            egui::Spinner::new()
                .size(13.0)
                .color(t.accent.gamma_multiply(alpha)),
        );
        return false;
    }
    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let resp = ui.interact(spot, id.with("send-arrow"), sense);
    let hot = enabled && resp.hovered();
    let nudge = engine::follow_bool(
        ui.ctx(),
        id.with("send-nudge"),
        hot,
        crate::motion::secs(ui.ctx(), 0.12),
    );
    let color = if !enabled {
        t.muted.gamma_multiply(0.38)
    } else if hot {
        t.accent
    } else {
        t.ink.gamma_multiply(0.74)
    }
    .gamma_multiply(alpha);
    paint_arrow_right(ui.painter(), centre + vec2(1.5 * nudge, 0.0), 14.0, color);
    if hot {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    resp.widget_info(|| WidgetInfo::labeled(WidgetType::Button, enabled, label));
    if enabled {
        shared::tip(&resp, label, shortcut);
    }
    enabled && resp.clicked()
}

/// Crisp vector `->` arrow with no button chrome behind it.
fn paint_arrow_right(painter: &egui::Painter, centre: Pos2, span: f32, color: Color32) {
    let half = span * 0.5;
    let left = pos2(centre.x - half, centre.y);
    let tip = pos2(centre.x + half, centre.y);
    let wing = span * 0.34;
    let stroke = Stroke::new(1.75, color);
    painter.line_segment([left, tip], stroke);
    painter.line_segment([pos2(tip.x - wing, tip.y - wing), tip], stroke);
    painter.line_segment([pos2(tip.x - wing, tip.y + wing), tip], stroke);
}
