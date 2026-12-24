//! Shared egui icon buttons, primary action buttons, tooltips, and labels.

use egui::{
    Button, Color32, CornerRadius, CursorIcon, FontId, Frame, Margin, Rect, Response, RichText,
    Role, Sense, Shadow, Stroke, Ui, Vec2, Widget, WidgetInfo, pos2, vec2,
};

use crate::icons::Icon;
use crate::icons::anim::{self, Act};
use crate::theme::{self, Tokens};

pub use super::feedback::paint_keycap;

/// A borderless icon button; `selected` marks a toggle that is on.
pub fn icon_button(ui: &mut Ui, icon: Icon, label: &str, selected: bool) -> Response {
    icon_button_keyed(ui, icon, label, selected, None)
}

/// [`icon_button`] whose tooltip also names its shortcut.
pub fn icon_button_keyed(
    ui: &mut Ui,
    icon: Icon,
    label: &str,
    selected: bool,
    keys: Option<&str>,
) -> Response {
    icon_button_tagged(ui, icon, label, label, selected, keys)
}

/// A quiet icon button whose glyph carries a deliberate tint: a destructive
/// red, say, or a muted half-step while a lock stands open.
pub fn icon_tinted(ui: &mut Ui, icon: Icon, label: &str, tint: Color32, t: &Tokens) -> Response {
    icon_tinted_sized(ui, icon, label, tint, t.control, false, t)
}

/// [`icon_tinted`] at `size`, optionally framed, with a hand cursor on hover.
pub fn icon_tinted_sized(
    ui: &mut Ui,
    icon: Icon,
    label: &str,
    tint: Color32,
    size: f32,
    framed: bool,
    t: &Tokens,
) -> Response {
    let glyph_size = (size - 12.0).clamp(8.0, t.icon);
    let glyph = icon.image(ui, glyph_size).tint(tint);
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(size), egui::Sense::click());
    let radius = egui::CornerRadius::same(t.radius as u8);
    if framed {
        ui.painter().rect(
            rect,
            radius,
            Color32::TRANSPARENT,
            Stroke::new(1.0, t.line),
            egui::StrokeKind::Inside,
        );
    }
    if resp.hovered() || resp.contains_pointer() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
        ui.painter().rect_filled(
            rect.shrink(1.5),
            egui::CornerRadius::same((t.radius as u8).saturating_sub(2)),
            t.hover.gamma_multiply(0.55),
        );
    }
    glyph.paint_at(
        ui,
        egui::Rect::from_center_size(rect.center(), Vec2::splat(glyph_size)),
    );
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, label));
    tip(&resp, label, None);
    resp
}

/// A keyed icon button that can be disabled without eating bar drags.
pub fn icon_button_enabled(
    ui: &mut Ui,
    icon: Icon,
    label: &str,
    enabled: bool,
    keys: Option<&str>,
) -> Response {
    if enabled {
        return icon_button_keyed(ui, icon, label, false, keys);
    }
    let t = Tokens::get(ui.ctx());
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(t.control), egui::Sense::hover());
    let mark = egui::Rect::from_center_size(rect.center(), Vec2::splat(t.icon));
    icon.paint(ui, mark, t.muted.gamma_multiply(0.42));
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, false, label));
    resp
}

/// [`icon_button_enabled`] whose glyph waits for a press, not a hover.
///
/// A bar's tools turn as the pointer reaches them; a history arrow steps the
/// page, so its chevron swings when it is pressed.
pub fn icon_button_on_press(
    ui: &mut Ui,
    icon: Icon,
    label: &str,
    enabled: bool,
    keys: Option<&str>,
) -> Response {
    let _act = anim::announce(ui, Act::Click);
    icon_button_enabled(ui, icon, label, enabled, keys)
}

/// A keyed icon button whose animation survives label changes.
pub fn icon_button_tagged(
    ui: &mut Ui,
    icon: Icon,
    label: &str,
    tag: &str,
    selected: bool,
    keys: Option<&str>,
) -> Response {
    let t = Tokens::get(ui.ctx());
    let resp = ui
        .push_id(("icon-button", tag), |ui| {
            let _act = anim::assume(ui, Act::Click);
            let button = Button::image(anim::glyph(ui, icon, t.icon, tag))
                .image_tint_follows_text_color(true)
                .frame_when_inactive(false)
                .selected(selected)
                .min_size(Vec2::splat(t.control));
            let resp = ui.add(button);
            anim::play(ui, &resp, icon, tag, t.icon, selected);
            resp
        })
        .inner;
    resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, selected, label));
    tip(&resp, label, keys);
    resp.on_hover_cursor(CursorIcon::PointingHand)
}

/// A 24 pt icon button for rows and toasts.
pub fn small_icon_button(ui: &mut Ui, icon: Icon, label: &str) -> Response {
    let resp = ui
        .push_id(("small-icon-button", label), |ui| {
            let _act = anim::assume(ui, Act::Click);
            let button = Button::image(anim::glyph(ui, icon, 14.0, label))
                .image_tint_follows_text_color(true)
                .frame_when_inactive(false)
                .min_size(Vec2::splat(24.0));
            let resp = ui.add(button);
            anim::play(ui, &resp, icon, label, 14.0, false);
            resp
        })
        .inner;
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, label));
    tip(&resp, label, None);
    resp.on_hover_cursor(CursorIcon::PointingHand)
}

/// The one filled button, its words in the ink that reads on `fill`.
pub fn primary_button<'a>(
    ui: &Ui,
    icon: Option<Icon>,
    label: &'a str,
    fill: Color32,
    t: &Tokens,
) -> PrimaryButton<'a> {
    PrimaryButton {
        glyph: icon.map(|icon| icon.image(ui, 16.0)),
        label,
        fill,
        t: *t,
        min_size: Vec2::ZERO,
        enabled: true,
    }
}

/// A filled button that paints its own states, so hover and press read on
/// every accent, and a disabled one stays legible instead of washing out.
pub struct PrimaryButton<'a> {
    glyph: Option<egui::Image<'static>>,
    label: &'a str,
    fill: Color32,
    t: Tokens,
    min_size: Vec2,
    enabled: bool,
}

impl PrimaryButton<'_> {
    /// The button's least size; text and icon can ask for more.
    pub fn min_size(mut self, min_size: Vec2) -> Self {
        self.min_size = min_size;
        self
    }

    /// A disabled button keeps a muted face but never clicks.
    pub fn enabled(mut self, enabled: bool) -> Self {
        self.enabled = enabled;
        self
    }
}

impl Widget for PrimaryButton<'_> {
    fn ui(self, ui: &mut Ui) -> Response {
        let t = self.t;
        let enabled = self.enabled && ui.is_enabled();
        let ink = match enabled {
            true => theme::ink_on(self.fill),
            false => t.ink,
        };
        let rest = match enabled {
            true => self.fill,
            // Near-neutral warm gray reads disabled at a glance.
            false => self.fill.lerp_to_gamma(t.card, 0.88),
        };
        let hover = match t.dark {
            true => self.fill.lerp_to_gamma(Color32::WHITE, 0.10),
            false => self.fill.lerp_to_gamma(Color32::BLACK, 0.08),
        };
        let press = match t.dark {
            true => self.fill.lerp_to_gamma(Color32::WHITE, 0.18),
            false => self.fill.lerp_to_gamma(Color32::BLACK, 0.16),
        };
        let galley = ui.fonts_mut(|f| {
            f.layout_no_wrap(self.label.to_owned(), FontId::proportional(t.text), ink)
        });
        let icon_w = self.glyph.as_ref().map_or(0.0, |_| 22.0);
        let pad = vec2(t.gap + 2.0, t.gap * 0.75) * 2.0;
        let want = vec2(galley.size().x + icon_w, galley.size().y.max(16.0)) + pad;
        let size = self.min_size.max(want);
        let sense = match enabled {
            true => Sense::click(),
            false => Sense::hover(),
        };
        let (rect, response) = ui.allocate_exact_size(size, sense);
        if ui.is_rect_visible(rect) {
            let bg = match (
                enabled,
                response.is_pointer_button_down_on(),
                response.hovered(),
            ) {
                (false, _, _) => rest,
                (true, true, _) => press,
                (true, false, true) => hover,
                (true, false, false) => rest,
            };
            let corner = CornerRadius::same(t.radius.round().clamp(0.0, 255.0) as u8);
            ui.painter().rect_filled(rect, corner, bg);
            let total = icon_w + galley.size().x;
            let mut x = rect.center().x - total / 2.0;
            if let Some(glyph) = self.glyph {
                let spot = Rect::from_min_size(pos2(x, rect.center().y - 8.0), Vec2::splat(16.0));
                glyph.tint(ink).paint_at(ui, spot);
                x += icon_w;
            }
            ui.painter().galley(
                pos2(x, rect.center().y - galley.size().y / 2.0),
                galley,
                ink,
            );
        }
        if enabled && response.hovered() {
            ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
        }
        response.widget_info(|| WidgetInfo::labeled(Role::Button, enabled, self.label));
        response
    }
}

/// Names a control with no visible label, for screen readers.
pub fn name(resp: &Response, label: &str) {
    resp.ctx
        .accesskit_node_builder(resp.id, |n| n.set_label(label));
}

/// Runs `add`, naming its nameless controls by `label` for screen readers.
pub fn labelled<R>(ui: &mut Ui, label: egui::Id, add: impl FnOnce(&mut Ui) -> R) -> R {
    let layer = ui.layer_id();
    let count = |ui: &Ui| {
        ui.ctx()
            .viewport(|v| v.this_pass.widgets.get_layer(layer).count())
    };
    let before = count(ui);
    let out = add(ui);
    let added: Vec<egui::Id> = ui.ctx().viewport(|v| {
        let all = v.this_pass.widgets.get_layer(layer).skip(before);
        all.filter(|w| w.sense.interactive())
            .map(|w| w.id)
            .collect()
    });
    for id in added {
        ui.ctx().accesskit_node_builder(id, |n| {
            if n.label().is_none() && n.labelled_by().is_empty() {
                n.push_labelled_by(label.accesskit_id());
            }
        });
    }
    out
}

pub(super) fn is_shortcut_hint(text: &str) -> bool {
    text.contains('⌘')
        || text.contains('⌃')
        || text.contains('⇧')
        || text.contains('⌥')
        || text.contains("Ctrl")
        || text.contains("Alt")
        || text.contains("Shift")
        || text == "Esc"
        || (text.starts_with('F')
            && text.len() > 1
            && text.len() <= 3
            && text[1..].chars().all(|c| c.is_ascii_digit()))
}

/// The app's tooltip: a small chip, the shortcut beside the words.
pub fn tip(resp: &Response, label: &str, keys: Option<&str>) {
    let t = Tokens::get(&resp.ctx);
    let mut tooltip = egui::Tooltip::for_enabled(resp);
    let frame = Frame::new()
        .fill(t.surface)
        .stroke(Stroke::new(1.0, t.line))
        .corner_radius(6)
        .inner_margin(Margin::symmetric(8, 4))
        .shadow(Shadow {
            offset: [0, 2],
            blur: 8,
            spread: 0,
            color: t.shadow.gamma_multiply(0.6),
        });
    tooltip.popup = tooltip.popup.frame(frame).gap(6.0);
    tooltip.show(|ui| {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 10.0;
            ui.label(RichText::new(label).size(t.text_small).color(t.ink));
            if let Some(keys) = keys {
                ui.label(RichText::new(keys).size(t.text_small).color(t.muted));
            }
        });
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_history_arrow_waits_for_the_press() {
        use egui::{Event, Modifiers, PointerButton, Rect, pos2};

        const TAG: &str = "Back";
        let ctx = egui::Context::default();
        let mut at = pos2(20.0, 20.0);
        let mut runs = Vec::new();
        for (n, time) in [0.0, 0.02, 0.04, 0.06].into_iter().enumerate() {
            let events = match n {
                // The pointer arrives and rests: a bar icon's usual trigger.
                1 | 2 => vec![Event::PointerMoved(at)],
                // Only the third frame presses.
                3 => vec![
                    Event::PointerMoved(at),
                    Event::PointerButton {
                        pos: at,
                        button: PointerButton::Primary,
                        pressed: true,
                        modifiers: Modifiers::default(),
                    },
                    Event::PointerButton {
                        pos: at,
                        button: PointerButton::Primary,
                        pressed: false,
                        modifiers: Modifiers::default(),
                    },
                ],
                _ => vec![Event::PointerMoved(pos2(190.0, 190.0))],
            };
            let raw = egui::RawInput {
                time: Some(time),
                screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), Vec2::splat(200.0))),
                events,
                ..Default::default()
            };
            let mut out = ctx.run_ui(raw, |ui| {
                // The title bar asks its icons to turn as the pointer arrives.
                let _bar = anim::announce(ui, Act::Hover);
                let resp = icon_button_on_press(ui, Icon::ChevronLeft, TAG, true, None);
                at = resp.rect.center();
                runs.push(
                    ui.push_id(("icon-button", TAG), |ui| {
                        crate::icons::anim::run_started(ui, Icon::ChevronLeft, TAG)
                    })
                    .inner,
                );
            });
            out.textures_delta.clear();
        }
        assert_eq!(
            runs,
            [false, false, false, true],
            "the arrow must hold still under the pointer and swing on the press"
        );
    }

    #[test]
    fn a_tagged_toggle_keeps_the_run_its_old_label_started() {
        use egui::{Event, Modifiers, PointerButton, Rect, pos2};

        const TAG: &str = "Page bookmark";
        let ctx = egui::Context::default();
        let mut at = pos2(20.0, 20.0);
        let mut clicked = Vec::new();
        let mut runs = Vec::new();
        for (n, time) in [0.0, 0.02, 0.04].into_iter().enumerate() {
            let events = match n {
                1 => vec![
                    Event::PointerMoved(at),
                    Event::PointerButton {
                        pos: at,
                        button: PointerButton::Primary,
                        pressed: true,
                        modifiers: Modifiers::default(),
                    },
                    Event::PointerButton {
                        pos: at,
                        button: PointerButton::Primary,
                        pressed: false,
                        modifiers: Modifiers::default(),
                    },
                ],
                _ => vec![Event::PointerMoved(pos2(190.0, 190.0))],
            };
            let raw = egui::RawInput {
                time: Some(time),
                screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), Vec2::splat(200.0))),
                events,
                ..Default::default()
            };
            let label = if n < 2 {
                "Bookmark this page"
            } else {
                "Remove bookmark"
            };
            let mut out = ctx.run_ui(raw, |ui| {
                let resp = icon_button_tagged(ui, Icon::Bookmark, label, TAG, n > 1, None);
                at = resp.rect.center();
                clicked.push(resp.clicked());
                runs.push(
                    ui.push_id(("icon-button", TAG), |ui| {
                        crate::icons::anim::run_started(ui, Icon::Bookmark, TAG)
                    })
                    .inner,
                );
            });
            out.textures_delta.clear();
        }
        assert_eq!(clicked, [false, true, false]);
        assert_eq!(
            runs,
            [false, true, true],
            "the changed label should keep the click's run"
        );
    }
}
