//! Preset gallery and inline save form for the Dial deck popover.

use egui::{
    Align, Align2, Context, CornerRadius, CursorIcon, Id, Layout, Rect, Response, RichText, Sense,
    Stroke, StrokeKind, Ui, Vec2, WidgetInfo, WidgetType, pos2, vec2,
};
use mareader_appearance::{Appearance, BaseMode, NoiseMode, Preset, group_presets};

use super::dials::blend;
use crate::appearance_menu::MenuContext;
use crate::icons::Icon;
use crate::preset_cards::{self, DeleteStyle, Draft, DraftStyle};
use crate::preset_pills;
use crate::shared;
use crate::theme::{self, Tokens};
use crate::ui_command::Commands;

const DRAFT_ID: &str = "dial-deck-preset-draft";
const GALLERY_MAX_H: f32 = 224.0;

const PILL: preset_pills::PillStyle = preset_pills::PillStyle {
    font: 10.5,
    pad_x: 7.0,
    height: 23.0,
    radius: 12,
    delete: DELETE,
    delete_always: true,
    justify: false,
};

const DELETE: DeleteStyle = DeleteStyle {
    id_salt: "dial-deck-delete-preset",
    offset: Vec2::new(-5.0, 5.0),
    size: 15.0,
    icon_size: 8.5,
    use_paper_fill: true,
    hover_cursor: true,
    tooltip: true,
};

/// Drops any half-typed preset draft once the popover closes.
pub fn forget_draft(ctx: &Context) {
    ctx.data_mut(|d| d.remove::<Draft>(Id::new(DRAFT_ID)));
}

pub(super) fn presets_tab(
    ui: &mut Ui,
    cx: &MenuContext<'_>,
    a: &mut Appearance,
    out: &mut Commands,
) {
    let t = Tokens::get(ui.ctx());
    let id = Id::new(DRAFT_ID);
    let mut draft = ui.data(|d| d.get_temp::<Draft>(id)).unwrap_or_default();

    header_row(ui, cx.presets, a, &mut draft, &t);
    if draft.open {
        ui.add_space(8.0);
        draft_card(ui, cx.user, a, &mut draft, out, &t);
    }
    ui.data_mut(|d| d.insert_temp(id, draft));

    ui.add_space(8.0);
    egui::ScrollArea::vertical()
        .id_salt("dial-deck-presets-scroll")
        .max_height(GALLERY_MAX_H)
        .auto_shrink([false, true])
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            let groups = group_presets(cx.presets);
            let show_headings = groups.len() > 1;
            for (idx, group) in groups.iter().enumerate() {
                if idx > 0 {
                    ui.add_space(8.0);
                }
                if show_headings {
                    let heading = RichText::new(group.name)
                        .font(theme::medium(11.5))
                        .color(t.muted);
                    ui.label(heading);
                    ui.add_space(4.0);
                }
                let style = preset_pills::PillStyle {
                    justify: preset_pills::fixed_group(cx.user, &group.presets),
                    ..PILL
                };
                preset_pills::rows(ui, &group.presets, cx.user, a, out, &t, &style);
            }
        });
}

fn header_row(ui: &mut Ui, presets: &[Preset], a: &Appearance, draft: &mut Draft, t: &Tokens) {
    let matched = presets.iter().find(|p| p.appearance == *a);
    ui.horizontal(|ui| {
        ui.set_min_height(26.0);
        match matched {
            Some(p) => {
                ui.label(RichText::new("Active:").size(11.5).color(t.muted));
                ui.label(
                    RichText::new(&p.name)
                        .font(theme::medium(12.0))
                        .color(t.accent),
                );
            }
            None => {
                let text = format!("{} presets", presets.len());
                ui.label(RichText::new(text).size(11.5).color(t.muted));
            }
        }
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if save_trigger(ui, draft.open, t).clicked() {
                draft.open = !draft.open;
                draft.focus = draft.open;
            }
        });
    });
}

fn save_trigger(ui: &mut Ui, open: bool, t: &Tokens) -> Response {
    let label = "Save look";
    let font = theme::medium(11.5);
    let galley = ui.painter().layout_no_wrap(label.to_owned(), font, t.ink);
    let size = vec2(galley.size().x + 28.0, 25.0);
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
    let hot = resp.hovered();
    if hot {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    let fill = if open {
        t.accent_soft
    } else if hot {
        t.hover
    } else {
        blend(t.paper, t.ink, if t.dark { 0.07 } else { 0.04 })
    };
    let stroke = if open {
        Stroke::new(1.0, t.accent)
    } else {
        Stroke::new(1.0, t.line)
    };
    let fg = if open { t.accent } else { t.ink };
    ui.painter().rect(
        rect,
        CornerRadius::same(7),
        fill,
        stroke,
        StrokeKind::Inside,
    );
    let icon_rect =
        Rect::from_center_size(pos2(rect.left() + 11.0, rect.center().y), Vec2::splat(11.0));
    Icon::Plus.image(ui, 11.0).tint(fg).paint_at(ui, icon_rect);
    ui.painter().text(
        pos2(rect.left() + 20.0, rect.center().y),
        Align2::LEFT_CENTER,
        label,
        theme::medium(11.5),
        fg,
    );
    resp.widget_info(|| {
        WidgetInfo::selected(
            WidgetType::Button,
            true,
            open,
            "Save current look as preset",
        )
    });
    shared::tip(&resp, "Save current look as preset", None);
    resp
}

fn draft_card(
    ui: &mut Ui,
    user: &[Preset],
    look: &Appearance,
    d: &mut Draft,
    out: &mut Commands,
    t: &Tokens,
) {
    let recess = blend(t.paper, t.surface, if t.dark { 0.45 } else { 0.55 });
    let style = DraftStyle {
        fill: Some(recess),
        radius: 10,
        margin: 10.0,
        button_height: 26.0,
        muted_when_empty: true,
    };
    preset_cards::draft_form(ui, user, look, d, out, &style, t);
}

pub(crate) fn noise_label(n: NoiseMode) -> &'static str {
    match n {
        NoiseMode::Off => "Off",
        NoiseMode::Static => "Static",
        NoiseMode::Animated => "Animated",
    }
}

pub(crate) fn mode_icon(b: BaseMode) -> Icon {
    match b {
        BaseMode::Light => Icon::Light,
        BaseMode::Dark => Icon::Dark,
        BaseMode::Dim => Icon::Dim,
        BaseMode::Black => Icon::Black,
    }
}
