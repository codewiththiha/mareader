//! Settings › About: the app, its project links, and support.

use std::sync::Arc;

use egui::{
    Button, Color32, FontId, Frame, Margin, Rect, Response, RichText, Sense, Shape, Stroke, Ui,
    WidgetInfo, pos2, vec2,
};
use mareader_engine::updates::State;
use mareader_settings::UpdateSettings;

use crate::shared;
use crate::shared::drag_gate::DragGate;
use crate::theme::{self, Tokens};
use crate::ui_command::Commands;

use super::search;
use super::{divider, section};

const REPO_URL: &str = "https://github.com/codewiththiha/mareader";
const ISSUES_URL: &str = "https://github.com/codewiththiha/mareader/issues";
const SUPPORT_URL: &str = "https://mareader.vercel.app/#/support";
const TAGLINE: &str = "Read what you love. Grow your English.";
const INTRO: &str = "Mareader helps you learn English through ebooks. Look up unfamiliar words, save notes, and listen along as you read.";
const SUPPORT_QUOTE: &str = concat!(
    "I come from a middle-class family in a developing country, and making Mareader takes time and resources. ",
    "If you’re able to give, even a small donation helps me keep working on it and sharing it freely."
);
const SUPPORT_NOTE: &str = "Mareader is designed, built, and maintained by one person. Your support helps with development, testing, and the time it takes to keep improving the reader.";
const APP_ICON: &[u8] = include_bytes!("../../../../apps/mareader/icons/128x128@2x.png");

const CARD_INSET: f32 = 14.0;
const ROW_PAD_X: f32 = CARD_INSET;
const ROW_PAD_Y: f32 = 11.0;
const ROW_TEXT_GAP: f32 = 3.0;
const LINK_ICON: f32 = 14.0;
const LINK_ICON_GAP: f32 = 10.0;
const SUPPORT_BUTTON_W: f32 = 88.0;
const SUPPORT_BUTTON_H: f32 = 28.0;

/// Draws the About page: the app, its links, then the update card.
pub(super) fn tab(ui: &mut Ui, s: &mut UpdateSettings, updates: &State, out: &mut Commands) {
    hero(ui, updates.current_version());
    project_support(ui);
    // The web app has no installer to drive, so it shows no update card.
    #[cfg(not(target_arch = "wasm32"))]
    super::updates::sections(ui, s, updates, out);
    #[cfg(target_arch = "wasm32")]
    let _ = (s, out);
    maker_note(ui);
}

fn hero(ui: &mut Ui, version: &str) {
    let t = Tokens::get(ui.ctx());
    ui.add_space(10.0);
    ui.horizontal(|ui| {
        ui.add(app_icon(ui));
        ui.add_space(14.0);
        ui.vertical(|ui| {
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new("Mareader")
                        .font(theme::semibold(t.text + 8.0))
                        .color(t.ink),
                );
                ui.add_space(8.0);
                version_badge(ui, version);
            });
            ui.add_space(4.0);
            ui.label(
                RichText::new(TAGLINE)
                    .font(theme::medium(t.text))
                    .color(t.muted),
            );
        });
    });
    ui.add_space(10.0);
    text_block(ui, INTRO, FontId::proportional(t.text), t.muted, 460.0);
}

fn app_icon(ui: &Ui) -> egui::Image<'static> {
    let ctx = ui.ctx();
    let key = egui::Id::unique("mareader-about-app-icon");
    let texture = if let Some(texture) = ctx.data(|data| data.get_temp::<egui::TextureHandle>(key))
    {
        texture
    } else {
        let rgba = match image::load_from_memory(APP_ICON) {
            Ok(image) => image.to_rgba8(),
            Err(_) => image::RgbaImage::new(1, 1),
        };
        let size = [rgba.width() as usize, rgba.height() as usize];
        let image = egui::ColorImage::from_rgba_unmultiplied(size, rgba.as_raw());
        let texture = ctx.load_texture(
            "mareader-about-app-icon",
            image,
            egui::TextureOptions::LINEAR,
        );
        ctx.data_mut(|data| data.insert_temp(key, texture.clone()));
        texture
    };
    egui::Image::from_texture(egui::load::SizedTexture::new(
        texture.id(),
        vec2(46.0, 46.0),
    ))
    .fit_to_exact_size(vec2(46.0, 46.0))
}

fn version_badge(ui: &mut Ui, version: &str) {
    let t = Tokens::get(ui.ctx());
    let badge = Frame::new()
        .fill(t.hover.gamma_multiply(0.55))
        .stroke(Stroke::new(1.0, t.line))
        .corner_radius(99.0)
        .inner_margin(Margin::symmetric(7, 2))
        .show(ui, |ui| {
            ui.label(
                RichText::new(format!("v{version}"))
                    .font(theme::medium(t.text_small))
                    .color(t.muted),
            );
        });
    search::touch(ui, "Version", &badge.response, false);
    search::cue(ui, "Version", badge.response.rect);
}

/// A wrapped, non-interactive label with an accessible name.
fn text_block(ui: &mut Ui, text: &str, font: FontId, color: Color32, max_width: f32) -> Response {
    let width = max_width.min(ui.available_width()).max(1.0);
    let galley = ui.painter().layout(text.to_owned(), font, color, width);
    let (rect, response) = ui.allocate_exact_size(galley.size(), Sense::hover());
    response.widget_info(|| WidgetInfo::labeled(egui::Role::Label, true, text));
    ui.painter().galley(rect.min, galley, color);
    response
}

fn project_support(ui: &mut Ui) {
    section(ui, "Project & support");
    let t = Tokens::get(ui.ctx());
    shared::card_frame(&t, t.radius_lg, Margin::symmetric(0, 0)).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.spacing_mut().item_spacing.y = 0.0;
        link_row(
            ui,
            "Star on GitHub",
            "Follow the project and show your support on GitHub",
            REPO_URL,
            true,
            false,
        );
        divider(ui);
        link_row(
            ui,
            "Issues & feedback",
            "Report a bug or suggest a feature on GitHub",
            ISSUES_URL,
            false,
            false,
        );
        divider(ui);
        support_row(ui);
    });
}

fn row_galleys(
    ui: &Ui,
    title: &str,
    detail: &str,
    width: f32,
    t: &Tokens,
) -> (Arc<egui::Galley>, Arc<egui::Galley>) {
    let title = ui
        .painter()
        .layout(title.to_owned(), theme::medium(t.text), t.ink, width);
    let detail = ui.painter().layout(
        detail.to_owned(),
        FontId::proportional(t.text_small),
        t.muted,
        width,
    );
    (title, detail)
}

fn row_text_height(title: &egui::Galley, detail: &egui::Galley) -> f32 {
    title.size().y + ROW_TEXT_GAP + detail.size().y
}

fn paint_row_text(
    ui: &mut Ui,
    at: egui::Pos2,
    title: Arc<egui::Galley>,
    detail: Arc<egui::Galley>,
    t: &Tokens,
) {
    let detail_at = pos2(at.x, at.y + title.size().y + ROW_TEXT_GAP);
    ui.painter().galley(at, title, t.ink);
    ui.painter().galley(detail_at, detail, t.muted);
}

fn link_row(
    ui: &mut Ui,
    title: &'static str,
    detail: &'static str,
    url: &'static str,
    first: bool,
    last: bool,
) {
    let t = Tokens::get(ui.ctx());
    let content_width = (ui.available_width() - 2.0 * ROW_PAD_X).max(1.0);
    let text_width = (content_width - LINK_ICON - LINK_ICON_GAP).max(1.0);
    let (title_text, detail_text) = row_galleys(ui, title, detail, text_width, &t);
    let height = row_text_height(&title_text, &detail_text) + 2.0 * ROW_PAD_Y;
    let (rect, response) =
        ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::click());

    let hot = response.hovered() || response.has_focus();
    if hot || response.pointer_down_primary() {
        let fill = if response.pointer_down_primary() {
            t.pressed
        } else {
            t.hover
        };
        let radius = (t.radius_lg - 1.0).round().clamp(0.0, 255.0) as u8;
        let corners = match (first, last) {
            (true, true) => egui::CornerRadius::same(radius),
            (true, false) => egui::CornerRadius {
                nw: radius,
                ne: radius,
                sw: 0,
                se: 0,
            },
            (false, true) => egui::CornerRadius {
                nw: 0,
                ne: 0,
                sw: radius,
                se: radius,
            },
            (false, false) => egui::CornerRadius::ZERO,
        };
        ui.painter().rect_filled(rect, corners, fill);
    }
    if response.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }

    let text_at = rect.min + vec2(ROW_PAD_X, ROW_PAD_Y);
    let title_center_y = text_at.y + title_text.size().y * 0.5;
    paint_row_text(ui, text_at, title_text, detail_text, &t);
    let icon_color = if hot { t.ink } else { t.muted };
    // The icon follows the title rather than the wrapped detail block.
    let icon_center = pos2(rect.right() - ROW_PAD_X - LINK_ICON * 0.5, title_center_y);
    let icon_rect = Rect::from_center_size(icon_center, vec2(LINK_ICON, LINK_ICON));
    paint_external_link(ui, icon_rect, icon_color);

    response.widget_info(|| WidgetInfo::labeled(egui::Role::Link, true, title));
    search::touch(ui, title, &response, false);
    search::cue(ui, title, rect);
    if response.clicked() {
        ui.ctx().open_url(egui::OpenUrl::new_tab(url));
    }
}

fn support_row(ui: &mut Ui) {
    let t = Tokens::get(ui.ctx());
    let title = "Support Mareader";
    let detail = "Help fund Mareader’s development and future releases";
    let content_width = (ui.available_width() - 2.0 * ROW_PAD_X).max(1.0);
    let wide = content_width >= 360.0;
    let text_width = if wide {
        (content_width - SUPPORT_BUTTON_W - 16.0).max(1.0)
    } else {
        content_width
    };
    let (title_text, detail_text) = row_galleys(ui, title, detail, text_width, &t);
    let text_height = row_text_height(&title_text, &detail_text);
    let height = if wide {
        text_height.max(SUPPORT_BUTTON_H) + 2.0 * ROW_PAD_Y
    } else {
        text_height + 10.0 + SUPPORT_BUTTON_H + 2.0 * ROW_PAD_Y
    };
    let (rect, response) =
        ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::hover());
    let text_at = rect.min + vec2(ROW_PAD_X, ROW_PAD_Y);
    paint_row_text(ui, text_at, title_text, detail_text, &t);

    let button_rect = if wide {
        Rect::from_min_size(
            pos2(
                rect.right() - ROW_PAD_X - SUPPORT_BUTTON_W,
                rect.center().y - SUPPORT_BUTTON_H * 0.5,
            ),
            vec2(SUPPORT_BUTTON_W, SUPPORT_BUTTON_H),
        )
    } else {
        Rect::from_min_size(
            pos2(rect.left() + ROW_PAD_X, text_at.y + text_height + 10.0),
            vec2(content_width, SUPPORT_BUTTON_H),
        )
    };
    let button = Button::new(RichText::new("Support").color(t.accent))
        .fill(t.accent_soft)
        .corner_radius(t.radius)
        .min_size(button_rect.size());
    let button_response = ui.place(button_rect, button);
    if button_response.clicked() {
        ui.ctx().open_url(egui::OpenUrl::new_tab(SUPPORT_URL));
    }

    response.widget_info(|| WidgetInfo::labeled(egui::Role::Label, true, title));
    search::touch(ui, title, &response, false);
    search::cue(ui, title, rect);
}

/// A quiet external-link mark, drawn to stay consistent with the theme ink.
fn paint_external_link(ui: &Ui, rect: Rect, color: Color32) {
    let painter = ui.painter();
    let stroke = Stroke::new(1.25, color);
    let at = |x: f32, y: f32| rect.min + vec2(x * rect.width() / 24.0, y * rect.height() / 24.0);
    let outline = vec![
        at(18.0, 13.0),
        at(18.0, 18.0),
        at(17.0, 20.0),
        at(16.0, 21.0),
        at(5.0, 21.0),
        at(3.0, 19.0),
        at(3.0, 8.0),
        at(4.0, 7.0),
        at(5.0, 6.0),
        at(11.0, 6.0),
    ];
    painter.add(Shape::line(outline, stroke));
    painter.line_segment([at(10.0, 14.0), at(21.0, 3.0)], stroke);
    painter.line_segment([at(15.0, 3.0), at(21.0, 3.0)], stroke);
    painter.line_segment([at(21.0, 3.0), at(21.0, 9.0)], stroke);
}

fn maker_note(ui: &mut Ui) {
    let t = Tokens::get(ui.ctx());
    ui.add_space(10.0);
    Frame::new()
        .fill(theme::inset(&t))
        .stroke(Stroke::new(1.0, t.line.lerp_to_gamma(t.surface, 0.4)))
        .corner_radius(t.radius_lg)
        .inner_margin(Margin::same(14))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.spacing_mut().item_spacing.y = 4.0;
            ui.label(
                RichText::new("Note from the maker")
                    .font(theme::medium(t.text_small))
                    .color(t.muted),
            );
            ui.label(
                RichText::new(SUPPORT_QUOTE)
                    .font(FontId::proportional(t.text))
                    .color(t.ink),
            );
            ui.label(
                RichText::new(SUPPORT_NOTE)
                    .font(FontId::proportional(t.text_small))
                    .color(t.muted),
            );
        });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn about_constants_are_non_empty_and_valid() {
        assert!(REPO_URL.starts_with("https://"));
        assert!(ISSUES_URL.starts_with("https://"));
        assert!(SUPPORT_URL.starts_with("https://"));
        assert!(!TAGLINE.is_empty());
        assert!(!INTRO.is_empty());
        assert!(!SUPPORT_QUOTE.is_empty());
        assert!(!SUPPORT_NOTE.is_empty());
    }

    #[test]
    fn row_padding_matches_standard_card_inset() {
        assert_eq!(ROW_PAD_X, CARD_INSET);
        const { assert!(CARD_INSET > 0.0) };
    }
}
