//! Shared egui window captions, bar hairlines, and empty-panel placeholders.

use egui::{Color32, CornerRadius, Rect, Response, RichText, Sense, Stroke, Ui, Vec2, pos2, vec2};

use crate::icons::Icon;
use crate::theme::Tokens;
use crate::ui_command::WindowCommand;

const CAPTIONS: [WindowCommand; 3] = [
    WindowCommand::Minimize,
    WindowCommand::ToggleMaximize,
    WindowCommand::Close,
];

/// A hairline `length` tall between a bar's groups.
pub fn vrule(ui: &mut Ui, length: f32) {
    let t = Tokens::get(ui.ctx());
    let (rect, _) = ui.allocate_exact_size(vec2(9.0, length), Sense::hover());
    let x = rect.center().x.round() + 0.5;
    ui.painter()
        .vline(x, rect.y_range(), Stroke::new(1.0, t.line));
}

/// A sidebar panel with nothing to list: icon, title and hint, centred.
pub fn panel_empty(ui: &mut Ui, icon: Option<Icon>, title: &str, hint: &str) {
    let t = Tokens::get(ui.ctx());
    let max = ui.max_rect();
    let area = Rect::from_min_max(pos2(max.left(), ui.cursor().top()), max.max);
    let area = area.shrink2(vec2(28.0, 0.0));
    let builder = egui::UiBuilder::new()
        .max_rect(area)
        .layout(egui::Layout::top_down(egui::Align::Center));
    ui.scope_builder(builder, |ui| {
        ui.add_space((area.height() * 0.3).clamp(16.0, 200.0));
        if let Some(icon) = icon {
            let (r, _) = ui.allocate_exact_size(Vec2::splat(22.0), Sense::hover());
            icon.paint(ui, r, t.muted);
            ui.add_space(6.0);
        }
        ui.label(
            RichText::new(title)
                .font(crate::theme::medium(14.0))
                .color(t.ink),
        );
        ui.add(egui::Label::new(RichText::new(hint).size(t.text_small).color(t.muted)).wrap());
    });
}

/// One window-caption button family per desktop convention.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CaptionStyle {
    /// Full-height squares, flush right; close turns red.
    Windows,
    /// Small translucent circles (GNOME/libadwaita).
    Gnome,
}

/// Lays the three captions out left to right and returns the one clicked.
pub fn captions(ui: &mut Ui, style: CaptionStyle, maximized: bool) -> Option<WindowCommand> {
    let t = Tokens::get(ui.ctx());
    let mut clicked = None;
    for which in CAPTIONS {
        let size = match style {
            CaptionStyle::Windows => vec2(46.0, ui.available_height()),
            CaptionStyle::Gnome => Vec2::splat(24.0),
        };
        let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
        let (icon, label) = caption_face(which, maximized);
        resp.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, label));
        let close = which == WindowCommand::Close;
        let (fill, ink) = caption_colours(style, close, &resp, &t);
        if style == CaptionStyle::Windows {
            ui.painter().rect_filled(rect, CornerRadius::ZERO, fill);
        } else {
            ui.painter().circle_filled(rect.center(), 12.0, fill);
        }
        let glyph = match style {
            CaptionStyle::Windows => 14.0,
            CaptionStyle::Gnome => 12.0,
        };
        let mark = Rect::from_center_size(rect.center(), Vec2::splat(glyph));
        icon.paint(ui, mark, ink);
        if resp.clicked() {
            clicked = Some(which);
        }
    }
    clicked
}

fn caption_face(which: WindowCommand, maximized: bool) -> (Icon, &'static str) {
    match which {
        WindowCommand::Minimize => (Icon::WindowMinimize, "Minimize"),
        WindowCommand::ToggleMaximize if maximized => (Icon::WindowRestore, "Restore"),
        WindowCommand::ToggleMaximize => (Icon::WindowMaximize, "Maximize"),
        WindowCommand::Close | WindowCommand::StartDrag | WindowCommand::ToggleFullscreen => {
            (Icon::Close, "Close")
        }
    }
}

fn caption_colours(
    style: CaptionStyle,
    close: bool,
    resp: &Response,
    t: &Tokens,
) -> (Color32, Color32) {
    let down = resp.is_pointer_button_down_on() && resp.ctx.input(|i| i.pointer.primary_down());
    let hot = resp.hovered() || down;
    match (style, close) {
        (CaptionStyle::Windows, true) if hot => {
            let red = if down { 0xc5_0f_1f } else { 0xe8_11_23 };
            (rgb(red), Color32::WHITE)
        }
        (CaptionStyle::Windows, _) if hot => (t.line, t.ink),
        (CaptionStyle::Windows, _) => (Color32::TRANSPARENT, t.ink),
        (CaptionStyle::Gnome, true) if hot => {
            let red = if down { 0xc5_3a_37 } else { 0xe0_52_4f };
            (rgb(red), Color32::WHITE)
        }
        (CaptionStyle::Gnome, _) => {
            let alpha = if down {
                0.34
            } else if hot {
                0.24
            } else {
                0.12
            };
            (t.ink.gamma_multiply(alpha), t.ink)
        }
    }
}

fn rgb(hex: u32) -> Color32 {
    let [_, r, g, b] = hex.to_be_bytes();
    Color32::from_rgb(r, g, b)
}
