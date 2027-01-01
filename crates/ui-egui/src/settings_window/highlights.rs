//! The Highlights tab: each pen's colour and the selection menu.

use egui::{Align2, Color32, FontId, Sense, Ui, vec2};
use mareader_appearance::Rgb;
use mareader_settings::{HighlightSettings, Pen, PickColor, Reserved};

use super::{
    choice_row, choices, disclosure_with, divider, folded, group, row, section, section_help,
};
use crate::fold;
use crate::shared;
use crate::study::marks::pen_area;
use crate::study::restyle;
use crate::theme::{self, Tokens};
use crate::ui_command::{Commands, Sent};
use mareader_engine::command::Command;
use mareader_engine::settings::Tab;

/// Which non-highlighter tool owns a reserved mark look.
#[derive(Clone, Copy)]
pub(super) enum ReservedKind {
    Ai,
    Cefr,
    Note,
}

impl ReservedKind {
    fn swatch_name(self) -> &'static str {
        match self {
            Self::Ai => "AI",
            Self::Cefr => "Shading",
            Self::Note => "Notes",
        }
    }

    fn get(self, h: &HighlightSettings) -> Reserved {
        match self {
            Self::Ai => h.ai,
            Self::Cefr => h.cefr,
            Self::Note => h.note,
        }
    }

    fn set(self, h: &mut HighlightSettings, value: Reserved) {
        match self {
            Self::Ai => h.ai = value,
            Self::Cefr => h.cefr = value,
            Self::Note => h.note = value,
        }
    }

    fn others(self, h: &HighlightSettings) -> [Reserved; 2] {
        match self {
            Self::Ai => [h.cefr, h.note],
            Self::Cefr => [h.ai, h.note],
            Self::Note => [h.ai, h.cefr],
        }
    }
}

/// The looks kept off the pens that are in use now.
#[derive(Clone, Copy, Debug, Default)]
pub struct Marks {
    /// A model answers the AI Dictionary, which marks words.
    pub ai: bool,
    /// The word levels are in, so words can be shaded.
    pub shading: bool,
}

pub fn tab(ui: &mut Ui, h: &mut HighlightSettings, marks: Marks, out: &mut Commands) {
    section(ui, "Highlighters");
    group(ui, |ui| {
        for (i, pen) in Pen::ALL.into_iter().enumerate() {
            if i > 0 {
                divider(ui);
            }
            pen_row(ui, h, pen);
        }
        divider(ui);
        row(
            ui,
            "Fill strength",
            "How strongly fills tint the text",
            |ui| {
                ui.spacing_mut().slider_width = 140.0;
                let (lo, hi) = HighlightSettings::OPACITY;
                let mut pct = h.opacity * 100.0;
                let slider = egui::Slider::new(&mut pct, lo * 100.0..=hi * 100.0)
                    .step_by(5.0)
                    .fixed_decimals(0)
                    .suffix("%");
                if ui.add(slider).changed() {
                    h.opacity = pct / 100.0;
                }
            },
        );
    });
    section(ui, "When a highlighter is clicked");
    group(ui, |ui| {
        let picks = [
            (
                PickColor::Default,
                "Use its colour",
                "Highlights at once; new colours above recolour them.",
            ),
            (
                PickColor::Ask,
                "Choose a colour each time",
                "Shows the colours; the one picked stays with that highlight.",
            ),
        ];
        for (i, (pick, title, detail)) in picks.into_iter().enumerate() {
            if i > 0 {
                divider(ui);
            }
            if choice_row(ui, title, detail, h.pick == pick) {
                h.pick = pick;
            }
        }
    });
    other_marks(ui, h, marks, out);
}

/// AI and shading link to their tabs; Notes unfolds in place.
fn other_marks(ui: &mut Ui, h: &mut HighlightSettings, marks: Marks, out: &mut Commands) {
    section_help(
        ui,
        "Other marks",
        &[(
            "",
            "Highlights can't take these looks, so none passes for them.",
        )],
    );
    group(ui, |ui| {
        if marks.ai {
            let ai = ReservedKind::Ai.get(h);
            let hint = "Words the AI Dictionary explained";
            row(ui, "AI Dictionary", hint, |ui| {
                change(ui, ("Change in AI", Tab::Ai), out);
                preview(ui, ai.pen, ai.color, h.opacity);
            });
            divider(ui);
        }
        if marks.shading {
            let cefr = ReservedKind::Cefr.get(h);
            let hint = "Words above your level, while shading is on";
            row(ui, "Vocabulary shading", hint, |ui| {
                change(ui, ("Change in Vocabulary", Tab::Vocabulary), out);
                preview(ui, cefr.pen, cefr.color, h.opacity);
            });
            divider(ui);
        }
        let note = ReservedKind::Note.get(h);
        let opacity = h.opacity;
        let (id, fold) = disclosure_with(
            ui,
            "Notes",
            "Passages where you wrote a note",
            false,
            |ui| {
                preview(ui, note.pen, note.color, opacity);
            },
        );
        fold::body(ui, id, fold, None, |ui| {
            divider(ui);
            folded(ui, |ui| {
                reserved_rows(
                    ui,
                    h,
                    ReservedKind::Note,
                    "How noted passages are marked",
                    false,
                );
            });
        });
    });
}

/// Shared Mark and Colour rows for a reserved mark look.
pub(super) fn reserved_rows(
    ui: &mut Ui,
    h: &mut HighlightSettings,
    kind: ReservedKind,
    mark_hint: &str,
    show_preview: bool,
) {
    let mut current = kind.get(h);
    let opacity = h.opacity;
    row(ui, "Mark", mark_hint, |ui| {
        choices(ui, &mut current.pen, &Pen::ALL, Pen::label);
        if show_preview {
            preview(ui, current.pen, current.color, opacity);
        }
    });
    divider(ui);
    let taken = h.color(current.pen);
    let others = kind.others(h);
    let hint = "A pen's own colour and other reserved looks can't be used";
    row(ui, "Colour", hint, |ui| {
        let pen = current.pen;
        let kept = |color: Rgb| restyle::kept_tip(pen, color, h);
        let free = |color| {
            let wanted = Reserved { pen, color };
            color != taken && !others.contains(&wanted)
        };
        palette(ui, kind.swatch_name(), kept, &mut current.color, free);
    });
    kind.set(h, current);
}

/// A link to the tab where a mark's look is set.
fn change(ui: &mut Ui, (text, tab): (&str, Tab), out: &mut Commands) {
    if ui.link(text).clicked() {
        out.push(Sent::Engine(Command::OpenSettings(tab)));
    }
    ui.add_space(8.0);
}

/// A pen's preview and the colours it may take.
fn pen_row(ui: &mut Ui, h: &mut HighlightSettings, pen: Pen) {
    let hint = "Its colour unless one is picked for a highlight";
    let opacity = h.opacity;
    let reserved = h.reserved();
    let mut color = h.color(pen);
    row(ui, pen.label(), hint, |ui| {
        let free = |c: Rgb| !reserved.contains(&Reserved { pen, color: c });
        let kept = |c: Rgb| restyle::kept_tip(pen, c, h);
        palette(ui, pen.label(), kept, &mut color, free);
        preview(ui, pen, color, opacity);
    });
    *h.color_mut(pen) = color;
}

/// "Aa" drawn over with `pen`, as a page shows it.
pub(super) fn preview(ui: &mut Ui, pen: Pen, color: Rgb, opacity: f32) {
    let t = Tokens::get(ui.ctx());
    let (rect, _) = ui.allocate_exact_size(vec2(34.0, 22.0), Sense::hover());
    let area = pen_area(rect.shrink2(vec2(3.0, 3.0)), pen);
    // As a page lays it: under the ink, on the group's fill.
    let fill = if pen == Pen::Underline {
        theme::color(color)
    } else {
        let [r, g, b, _] = t.card.to_array();
        let ground = [r, g, b].map(|c| f32::from(c) / 255.0);
        let lit = t.page.mark(color.to_unit(), opacity).over(ground);
        let [r, g, b] = lit.map(|c| (c * 255.0).round() as u8);
        Color32::from_rgb(r, g, b)
    };
    let painter = ui.painter();
    painter.rect_filled(area, 0.0, fill);
    let font = FontId::proportional(t.text);
    painter.text(rect.center(), Align2::CENTER_CENTER, "Aa", font, t.ink);
}

/// The palette as dots, laid right to left; kept ones can't be picked.
pub(super) fn palette(
    ui: &mut Ui,
    name: &str,
    kept: impl Fn(Rgb) -> String,
    value: &mut Rgb,
    free: impl Fn(Rgb) -> bool,
) {
    ui.spacing_mut().item_spacing.x = 4.0;
    let mut custom = *value;
    if shared::custom_color_button_labeled_in(ui, &mut custom, name, super::settings_popup_owner())
        && custom != *value
        && free(custom)
    {
        *value = custom;
    }
    for c in HighlightSettings::PALETTE.into_iter().rev() {
        let open = free(c);
        let label = format!("{name} {}", c.to_hex());
        let tip = if open { c.to_hex() } else { kept(c) };
        if shared::swatch_dot(ui, theme::color(c), *value == c, open, &label, &tip) {
            *value = c;
        }
    }
}
