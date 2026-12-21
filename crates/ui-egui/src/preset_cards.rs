//! Shared preset delete badges and the inline save form.

use std::sync::Arc;

use egui::{
    Button, Color32, CornerRadius, CursorIcon, FontId, Galley, Key, Rect, Response, RichText,
    Sense, Stroke, Ui, Vec2, WidgetInfo,
};
use mareader_appearance::{Appearance, Preset, section_names};
use mareader_engine::command::Command;

use crate::icons::Icon;
use crate::shared;
use crate::theme::Tokens;
use crate::ui_command::{Commands, Sent};

/// A preset being named; it lives in egui's memory while the form shows.
#[derive(Clone, Default)]
pub(crate) struct Draft {
    pub open: bool,
    pub name: String,
    pub group: String,
    pub focus: bool,
}

/// Visual styling for the inline preset save form.
pub(crate) struct DraftStyle {
    pub fill: Option<Color32>,
    pub radius: u8,
    pub margin: f32,
    pub button_height: f32,
    pub muted_when_empty: bool,
}

/// Visual styling for a user preset's corner delete badge.
pub(crate) struct DeleteStyle {
    pub id_salt: &'static str,
    pub offset: Vec2,
    pub size: f32,
    pub icon_size: f32,
    pub use_paper_fill: bool,
    pub hover_cursor: bool,
    pub tooltip: bool,
}

/// Lays out a single-line elided label fitting within `width`.
pub(crate) fn elided(ui: &Ui, text: &str, font: FontId, color: Color32, width: f32) -> Arc<Galley> {
    shared::elided(ui, text, font, color, width)
}

/// Paints and interacts with a user preset's corner delete badge.
pub(crate) fn delete_badge(
    ui: &mut Ui,
    page: Rect,
    preset: &Preset,
    visible: bool,
    style: &DeleteStyle,
    t: &Tokens,
) -> Response {
    let center = page.right_top() + style.offset;
    let rect = Rect::from_center_size(center, Vec2::splat(style.size));
    let id = ui.scope_id().with((style.id_salt, &preset.id));
    let resp = ui.interact(rect, id, Sense::click());
    if style.hover_cursor && resp.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    if visible || resp.hovered() || resp.has_focus() {
        let fill = if style.use_paper_fill {
            t.paper
        } else {
            t.surface
        };
        ui.painter()
            .circle(center, style.size * 0.5, fill, Stroke::new(1.0, t.line));
        let fg = if resp.hovered() { t.ink } else { t.muted };
        let icon_rect = Rect::from_center_size(center, Vec2::splat(style.icon_size));
        Icon::Close
            .image(ui, style.icon_size)
            .tint(fg)
            .paint_at(ui, icon_rect);
    }
    let label = format!("Delete {}", preset.name);
    resp.widget_info(|| WidgetInfo::labeled(egui::Role::Button, true, &label));
    if style.tooltip {
        shared::tip(&resp, &label, None);
    }
    resp
}

/// Renders the inline preset save form and emits save commands.
pub(crate) fn draft_form(
    ui: &mut Ui,
    user: &[Preset],
    look: &Appearance,
    draft: &mut Draft,
    out: &mut Commands,
    style: &DraftStyle,
    t: &Tokens,
) {
    let mut frame = egui::Frame::new()
        .stroke(Stroke::new(1.0, t.line))
        .corner_radius(CornerRadius::same(style.radius))
        .inner_margin(style.margin);
    if let Some(fill) = style.fill {
        frame = frame.fill(fill);
    }
    frame.show(ui, |ui| {
        ui.spacing_mut().item_spacing.y = 6.0;
        let name = shared::input(&mut draft.name)
            .hint("Preset name")
            .label("Preset name")
            .compact()
            .show(ui)
            .response;
        if std::mem::take(&mut draft.focus) {
            name.request_focus();
        }
        let group = shared::input(&mut draft.group)
            .hint("Section (optional)")
            .label("Section")
            .compact()
            .show(ui)
            .response;
        let sections = section_names(user);
        if !sections.is_empty() {
            ui.horizontal_wrapped(|ui| {
                for s in sections {
                    if ui.selectable_label(draft.group.trim() == s, s).clicked() {
                        draft.group = s.to_owned();
                    }
                }
            });
        }
        let named = !draft.name.trim().is_empty();
        let left = name.lost_focus() || group.lost_focus();
        let enter = left && ui.input(|i| i.key_pressed(Key::Enter));
        let escape = ui.input(|i| i.key_pressed(Key::Escape));
        let (mut save, mut cancel) = (false, false);
        ui.columns(2, |cols| {
            if let [l, r] = cols {
                let h = style.button_height;
                let wide = l.available_width();
                save = if named || !style.muted_when_empty {
                    l.add_sized(
                        [wide, h],
                        shared::primary_button(l, None, "Save", t.accent, t).enabled(named),
                    )
                    .clicked()
                } else {
                    l.add_enabled_ui(named, |ui| {
                        ui.add_sized(
                            [wide, h],
                            Button::new(RichText::new("Save").color(t.ink))
                                .fill(t.surface)
                                .stroke(Stroke::new(1.0, t.line))
                                .corner_radius(t.radius),
                        )
                    })
                    .inner
                    .clicked()
                };
                let size = [r.available_width(), h];
                cancel = r.add_sized(size, Button::new("Cancel")).clicked();
            }
        });
        if named && (save || enter) {
            out.push(Sent::Engine(Command::SavePreset {
                name: draft.name.trim().to_owned(),
                group: draft.group.trim().to_owned(),
                look: *look,
            }));
            *draft = Draft::default();
        } else if cancel || escape {
            *draft = Draft::default();
        }
    });
}
