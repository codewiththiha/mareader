//! The Dictionary's own parts: its search field, pickers, keys and cards.

use super::super::Voice;
use crate::icons::Icon;
use crate::read_aloud::{SAY, STOP_SAYING};
use crate::shared;
use crate::shared::engine;
use crate::theme::{self, Tokens};
use crate::ui_command::{Commands, Sent};
use egui::text::{LayoutJob, TextWrapping};
use egui::{CursorIcon, Id, Rect, Response, Sense, Ui, Vec2, WidgetInfo, WidgetType, vec2};
use mareader_engine::{command::Command, read_aloud::state::Offer};

pub use super::sense::{Said, sense};
pub use crate::shared::feedback::{accent_chip as chip, keycap_legend as keys, muted_chip as tag};
pub use crate::shared::pickers::{
    OPTION_H, picker_box as picker, picker_branch as branch, picker_option as option,
};

/// A search field: a pill whose ring lights while it has the keys.
pub struct Field<'a> {
    pub text: &'a mut String,
    pub id: Id,
    pub hint: &'a str,
    pub height: f32,
    /// The typed text's size.
    pub size: f32,
}

/// The field drawn, and whether its clear button was pressed.
pub struct Typed {
    pub field: Response,
    pub cleared: bool,
}

pub fn field(ui: &mut Ui, f: Field<'_>) -> Typed {
    let res = shared::input(f.text)
        .id(f.id)
        .icon(Icon::Search)
        .hint(f.hint)
        .clearable(true)
        .pill()
        .height(f.height)
        .text_size(f.size)
        .return_key(None)
        .show(ui);
    Typed {
        field: res.response,
        cleared: res.cleared,
    }
}

/// A round button that says `word`, in `language`, aloud: soft, or lit
/// while it speaks.
pub fn say(
    ui: &mut Ui,
    (word, language): (&str, &str),
    voice: &Voice,
    size: f32,
    out: &mut Commands,
) {
    let t = Tokens::get(ui.ctx());
    let saying = voice.saying.as_deref() == Some(word);
    let (rect, r) = ui.allocate_exact_size(Vec2::splat(size), Sense::click());
    let how = engine::follow_bool(ui.ctx(), r.id, saying, 0.15);
    let hover = r.hovered() as u8 as f32;
    let soft = t.accent_soft.lerp_to_gamma(t.accent, 0.12 * hover);
    let fill = soft.lerp_to_gamma(t.accent, how);
    let press = if r.is_pointer_button_down_on() && r.ctx.input(|i| i.pointer.primary_down()) {
        0.92
    } else {
        1.0
    };
    ui.painter()
        .circle_filled(rect.center(), size / 2.0 * press, fill);
    let ink = t.accent.lerp_to_gamma(theme::ink_on(t.accent), how);
    let glyph = (size * 0.5).round();
    let spot = Rect::from_center_size(rect.center(), Vec2::splat(glyph));
    Icon::Speak.image(ui, glyph).tint(ink).paint_at(ui, spot);
    if r.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    let label = if saying { STOP_SAYING } else { SAY };
    r.widget_info(|| WidgetInfo::labeled(WidgetType::Button, true, label));
    let r = r.on_hover_text(if saying { "Stop" } else { "Say it aloud" });
    if !r.clicked() {
        return;
    }
    let speaker = voice.speaker(language).and_then(|s| s.voice.as_deref());
    out.push(match saying {
        true => Sent::Engine(Command::StopSaying),
        false => crate::read_aloud::say(word, speaker),
    });
}

/// "Get a French voice to hear these": a soft row opening the voice in
/// Settings.
pub fn offer(ui: &mut Ui, offer: Offer, out: &mut Commands) {
    let t = Tokens::get(ui.ctx());
    let name = crate::settings_window::accent(offer.tag);
    let a = if name.starts_with(['A', 'E', 'I', 'O', 'U']) {
        "an"
    } else {
        "a"
    };
    let text = format!("Get {a} {name} voice to hear these");
    let size = vec2(ui.available_width(), 34.0);
    let (rect, r) = ui.allocate_exact_size(size, Sense::click());
    let hover = engine::follow_bool(ui.ctx(), r.id, r.hovered(), 0.12);
    let fill = t.accent_soft.lerp_to_gamma(t.accent, 0.10 * hover);
    let painter = ui.painter();
    painter.rect_filled(rect, t.radius_lg, fill.gamma_multiply(0.7));
    let glyph = Rect::from_center_size(rect.left_center() + vec2(18.0, 0.0), Vec2::splat(15.0));
    Icon::Download
        .image(ui, 15.0)
        .tint(t.accent)
        .paint_at(ui, glyph);
    let font = egui::FontId::proportional(t.text_small);
    let room = rect.width() - 64.0;
    let mut job = LayoutJob::simple_singleline(text.clone(), font, t.accent);
    job.wrap = TextWrapping::truncate_at_width(room.max(10.0));
    let galley = ui.fonts_mut(|f| f.layout_job(job));
    let at = egui::pos2(rect.left() + 34.0, rect.center().y - galley.size().y / 2.0);
    painter.galley(at, galley, t.accent);
    let nudge = 2.0 * hover;
    let chevron = rect.right_center() + vec2(-16.0 + nudge, 0.0);
    let chevron = Rect::from_center_size(chevron, Vec2::splat(14.0));
    Icon::ChevronRight
        .image(ui, 14.0)
        .tint(t.accent)
        .paint_at(ui, chevron);
    if r.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    r.widget_info(|| WidgetInfo::labeled(WidgetType::Button, true, &text));
    let tip = format!(
        "{} has {name} voices. Opens Settings at them.",
        offer.model.name
    );
    if r.on_hover_text(tip).clicked() {
        out.push(Sent::Engine(Command::RevealVoice(offer.model, offer.tag)));
    }
}

/// A quiet icon button exactly `size`, so rows can count on its width.
pub fn icon(ui: &mut Ui, icon: Icon, label: &str, size: Vec2) -> Response {
    let t = Tokens::get(ui.ctx());
    let (rect, r) = ui.allocate_exact_size(size, Sense::click());
    let lit = engine::follow_bool(ui.ctx(), r.id, r.hovered(), 0.1);
    if lit > 0.0 {
        let spot = Rect::from_center_size(rect.center(), Vec2::splat(size.min_elem()));
        ui.painter()
            .rect_filled(spot, t.radius, t.hover.gamma_multiply(lit));
    }
    if r.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    let ink = t.muted.lerp_to_gamma(t.ink, lit);
    let spot = Rect::from_center_size(rect.center(), Vec2::splat(15.0));
    icon.image(ui, 15.0).tint(ink).paint_at(ui, spot);
    r.widget_info(|| WidgetInfo::labeled(WidgetType::Button, true, label));
    r.on_hover_text(label)
}

/// An icon in a soft disc of the accent, as empty states lead.
pub fn disc(ui: &mut Ui, icon: Icon, size: f32, t: &Tokens) {
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(size), Sense::hover());
    ui.painter()
        .circle_filled(rect.center(), size / 2.0, t.accent_soft);
    let glyph = (size * 0.46).round();
    let spot = Rect::from_center_size(rect.center(), Vec2::splat(glyph));
    icon.image(ui, glyph).tint(t.accent).paint_at(ui, spot);
}
