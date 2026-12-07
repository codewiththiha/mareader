//! The Debug tab: live popup-animation tuning, one section per menu family.
//!
//! Debug builds only, unlocked by `--debug-animation`. Edits drive the real
//! menus at once; copy a family's values to paste them back into a preset.

use egui::{Rect, RichText, Sense, Slider, Stroke, StrokeKind, Ui, pos2, vec2};
use mareader_choreo::{Arrival, Ease, Exit, Fade, Reverse};

use crate::shared::combo;
use crate::shared::popup_tuning::{self, Group, Tuning};
use crate::theme::Tokens;

use super::shared::{divider, group, note, row, section};

/// The curve kinds the dropdown offers; Custom is the hand-shaped one.
const KINDS: [(&str, Ease); 12] = [
    ("Linear", Ease::Linear),
    ("Ease in", Ease::In),
    ("Ease out", Ease::Out),
    ("Smooth", Ease::Smooth),
    ("In-out", Ease::InOut),
    ("Power", Ease::Power(2.0)),
    ("Out power", Ease::OutPower(2.0)),
    ("Spring", Ease::Spring { zeta: 0.6 }),
    ("Elastic", Ease::Elastic { period: 0.3 }),
    ("Back", Ease::Back { overshoot: 1.7 }),
    ("Bounce", Ease::Bounce),
    (
        "Custom",
        Ease::Bezier {
            x1: 0.42,
            y1: 0.0,
            x2: 0.58,
            y2: 1.0,
        },
    ),
];

/// The whole tab: a tuning section for each menu family.
pub(super) fn tab(ui: &mut Ui) {
    let intro = "Live tuning for the real menus, with no menu preview. Changes \
        apply at once; copy a family's values to hardcode them into a preset.";
    note(ui, intro);
    for family in Group::ALL {
        section(ui, family.label());
        ui.push_id(family.label(), |ui| family_controls(ui, family));
    }
}

/// One family's entrance and exit, stored back only when it changes.
fn family_controls(ui: &mut Ui, family: Group) {
    let before = popup_tuning::get(ui.ctx(), family);
    let baseline = before.unwrap_or_else(|| Tuning::preset(family));
    let mut tuning = baseline;
    group(ui, |ui| {
        intro_rows(ui, &mut tuning);
        divider(ui);
        exit_rows(ui, &mut tuning);
    });
    if tuning != baseline {
        popup_tuning::set(ui.ctx(), family, tuning);
    }
    export_row(ui, family, tuning);
}

/// The entrance knobs: timing, shape, and the curve every channel inherits.
fn intro_rows(ui: &mut Ui, tuning: &mut Tuning) {
    let i = &mut tuning.intro;
    slider(ui, "Duration", &mut i.duration, 0.0..=0.6, 0.005, 3, " s");
    slider(ui, "Start scale", &mut i.from_scale, 0.0..=1.0, 0.01, 2, "");
    slider(ui, "Distance", &mut i.distance, 0.0..=40.0, 0.5, 1, " px");
    slider(ui, "Stagger", &mut i.stagger, 0.0..=0.2, 0.002, 3, " s");
    slider(ui, "Fade lead", &mut i.fade_lead, 0.5..=3.0, 0.05, 2, "x");
    arrival_row(ui, &mut i.arrival);
    curve_editor(ui, "Curve", &mut i.ease);
}

/// The exit knobs: pick a mode, then tune only what that mode uses.
fn exit_rows(ui: &mut Ui, tuning: &mut Tuning) {
    exit_mode_row(ui, &mut tuning.exit);
    match &mut tuning.exit {
        Exit::Fade(fade) => {
            slider(
                ui,
                "Fade out",
                &mut fade.duration,
                0.0..=0.5,
                0.005,
                3,
                " s",
            );
            curve_editor(ui, "Fade curve", &mut fade.ease);
        }
        Exit::Reverse(rev) => {
            reverse_duration(ui, rev);
            curve_editor(ui, "Reverse curve", &mut rev.ease);
        }
        Exit::Instant => note(ui, "Gone on the first frame; nothing to tune."),
    }
}

/// Fade holds the pose, Reverse unwinds the entrance, Instant vanishes.
fn exit_mode_row(ui: &mut Ui, exit: &mut Exit) {
    let mode = exit_mode(*exit);
    row(ui, "Exit", "", |ui| {
        for (i, name) in ["Fade", "Reverse", "Instant"].iter().enumerate() {
            if ui.selectable_label(i == mode, *name).clicked() && i != mode {
                *exit = match i {
                    0 => Exit::Fade(Fade::default()),
                    1 => Exit::Reverse(Reverse::default()),
                    _ => Exit::Instant,
                };
            }
        }
    });
}

/// The dropdown index of an exit mode.
fn exit_mode(exit: Exit) -> usize {
    match exit {
        Exit::Fade(_) => 0,
        Exit::Reverse(_) => 1,
        Exit::Instant => 2,
    }
}

/// A reverse length; zero mirrors the entrance's own span.
fn reverse_duration(ui: &mut Ui, rev: &mut Reverse) {
    let mut secs = rev.duration.unwrap_or(0.0);
    slider(ui, "Reverse out", &mut secs, 0.0..=0.6, 0.005, 3, " s");
    rev.duration = if secs <= 0.0 { None } else { Some(secs) };
    note(ui, "0 s mirrors the entrance's own length.");
}

/// A labelled slider that shows its value to `decimals` with a suffix.
fn slider(
    ui: &mut Ui,
    label: &str,
    value: &mut f32,
    range: std::ops::RangeInclusive<f32>,
    step: f64,
    decimals: usize,
    suffix: &str,
) {
    row(ui, label, "", |ui| {
        ui.spacing_mut().slider_width = 150.0;
        ui.add(
            Slider::new(value, range)
                .step_by(step)
                .fixed_decimals(decimals)
                .suffix(suffix),
        );
    });
}

/// Bloom scales the whole card; Box opens it from the corner.
fn arrival_row(ui: &mut Ui, arrival: &mut Arrival) {
    row(ui, "Arrival", "", |ui| {
        ui.selectable_value(arrival, Arrival::Scale, "Bloom");
        ui.selectable_value(arrival, Arrival::Expand, "Box");
    });
}

/// A curve dropdown, its parameters, and a bar that Custom lets you drag.
fn curve_editor(ui: &mut Ui, label: &str, ease: &mut Ease) {
    ui.push_id(label, |ui| {
        let kind = kind_index(*ease);
        row(ui, label, "", |ui| {
            combo(ui.id().with("combo"))
                .selected_text(KINDS[kind].0)
                .width(150.0)
                .show_ui(ui, |ui| {
                    for (i, (name, _)) in KINDS.iter().enumerate() {
                        let picked = ui.selectable_label(i == kind, *name).clicked();
                        if picked && i != kind {
                            *ease = KINDS[i].1;
                        }
                    }
                });
        });
        ease_params(ui, ease);
        curve_bar(ui, ease);
    });
}

/// The dropdown index of a curve, ignoring its parameters.
fn kind_index(ease: Ease) -> usize {
    match ease {
        Ease::Linear => 0,
        Ease::In => 1,
        Ease::Out => 2,
        Ease::Smooth => 3,
        Ease::InOut => 4,
        Ease::Power(_) => 5,
        Ease::OutPower(_) => 6,
        Ease::Spring { .. } => 7,
        Ease::Elastic { .. } => 8,
        Ease::Back { .. } => 9,
        Ease::Bounce => 10,
        Ease::Bezier { .. } => 11,
    }
}

/// The sliders a curve's own parameters need, if it has any.
fn ease_params(ui: &mut Ui, ease: &mut Ease) {
    match ease {
        Ease::Spring { zeta } => slider(ui, "Bounciness", zeta, 0.15..=0.999, 0.01, 2, ""),
        Ease::Power(p) => slider(ui, "Exponent", p, 0.2..=5.0, 0.1, 2, ""),
        Ease::OutPower(p) => slider(ui, "Exponent", p, 0.2..=5.0, 0.1, 2, ""),
        Ease::Elastic { period } => slider(ui, "Period", period, 0.05..=2.0, 0.01, 2, " s"),
        Ease::Back { overshoot } => slider(ui, "Overshoot", overshoot, 0.0..=4.0, 0.05, 2, ""),
        Ease::Bezier { x1, y1, x2, y2 } => {
            slider(ui, "x1", x1, 0.0..=1.0, 0.01, 2, "");
            slider(ui, "y1", y1, -1.0..=2.0, 0.01, 2, "");
            slider(ui, "x2", x2, 0.0..=1.0, 0.01, 2, "");
            slider(ui, "y2", y2, -1.0..=2.0, 0.01, 2, "");
        }
        _ => {}
    }
}

/// A unit-square bar of the curve; Custom shows handles you can drag.
fn curve_bar(ui: &mut Ui, ease: &mut Ease) {
    let t = Tokens::get(ui.ctx());
    let side = 160.0;
    ui.add_space(6.0);
    let (rect, _) = ui.allocate_exact_size(vec2(side, side), Sense::hover());
    let to_screen = |x: f32, y: f32| pos2(rect.left() + x * side, rect.bottom() - y * side);
    let curve = *ease;
    let painter = ui.painter();
    painter.rect_filled(rect, t.radius, t.card);
    painter.rect_stroke(rect, t.radius, Stroke::new(1.0, t.line), StrokeKind::Inside);
    let mut prev = to_screen(0.0, curve.eval(0.0).clamp(0.0, 1.0));
    for k in 1..=32 {
        let x = k as f32 / 32.0;
        let p = to_screen(x, curve.eval(x).clamp(0.0, 1.0));
        painter.line_segment([prev, p], Stroke::new(2.0, t.accent));
        prev = p;
    }
    let Ease::Bezier { x1, y1, x2, y2 } = ease else {
        note(ui, "Choose Custom to drag this curve.");
        return;
    };
    let h1 = to_screen(*x1, (*y1).clamp(0.0, 1.0));
    let h2 = to_screen(*x2, (*y2).clamp(0.0, 1.0));
    painter.line_segment([to_screen(0.0, 0.0), h1], Stroke::new(1.0, t.muted));
    painter.line_segment([to_screen(1.0, 1.0), h2], Stroke::new(1.0, t.muted));
    painter.circle_filled(h1, 6.0, t.accent);
    painter.circle_filled(h2, 6.0, t.accent);
    let drag = |resp: &egui::Response, x: &mut f32, y: &mut f32| {
        if resp.dragged_by(egui::PointerButton::Primary)
            && let Some(p) = resp.interact_pointer_pos()
        {
            *x = ((p.x - rect.left()) / side).clamp(0.0, 1.0);
            *y = ((rect.bottom() - p.y) / side).clamp(0.0, 1.0);
        }
    };
    let r1 = ui.interact(
        Rect::from_center_size(h1, vec2(20.0, 20.0)),
        ui.id().with("h1"),
        Sense::drag(),
    );
    let r2 = ui.interact(
        Rect::from_center_size(h2, vec2(20.0, 20.0)),
        ui.id().with("h2"),
        Sense::drag(),
    );
    drag(&r1, x1, y1);
    drag(&r2, x2, y2);
    if r1.dragged_by(egui::PointerButton::Primary) || r2.dragged_by(egui::PointerButton::Primary) {
        ui.ctx().request_repaint();
    }
    note(ui, "Drag the handles to shape the curve.");
}

/// Copy a family's values as preset code, or reset it to the shipped preset.
fn export_row(ui: &mut Ui, family: Group, tuning: Tuning) {
    let text = popup_tuning::export(family, tuning);
    let tok = Tokens::get(ui.ctx());
    ui.add_space(8.0);
    ui.horizontal(|ui| {
        if ui.button("Copy values").clicked() {
            ui.ctx().copy_text(text.clone());
        }
        if ui.button("Reset to preset").clicked() {
            popup_tuning::clear(ui.ctx(), family);
        }
    });
    ui.add_space(4.0);
    ui.label(RichText::new(text).monospace().small().color(tok.muted));
}
