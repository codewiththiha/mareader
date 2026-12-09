//! The Debug tab: live popup-animation tuning, on two pages of its own.
//!
//! Debug builds only, unlocked by `--debug-animation`. Edits drive the real
//! menus at once; a page's Play button runs its motion with no page on screen,
//! and copy a family's values to paste them back into a preset.

use crate::shared::drag_gate::DragGate;
use egui::{
    Align2, CornerRadius, Id, Rect, RichText, Sense, Slider, Stroke, StrokeKind, Ui, pos2, vec2,
};
use mareader_choreo::{Arrival, Curves, Ease, Exit, Fade, IntroSpec, Path, Reverse, intro_frame};

use crate::shared::callout;
use crate::shared::choreo;
use crate::shared::combo;
use crate::shared::popup_tuning::{self, Board, Group, Tuning};
use crate::theme::{self, Tokens};

use super::shared::{divider, group, note, row, section, switch_row};

/// The curve kinds the dropdown offers; Custom is the hand-shaped one.
const KINDS: [(&str, Ease); 13] = [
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
        "Bezier",
        Ease::Bezier {
            x1: 0.42,
            y1: 0.0,
            x2: 0.58,
            y2: 1.0,
        },
    ),
    ("Curve", Ease::Curve(Path::straight())),
];

/// The menus this page tunes: every family that is a menu.
const MENUS: [Group; 3] = [Group::TitleBar, Group::Context, Group::Other];

/// The two pages of the Debug tab: the menus as they were, and the callout.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Page {
    /// Title-bar, context and other popups, a section each.
    Menus,
    /// The callout board: its entrance, its exit, and its own two dials.
    Callout,
}

impl Page {
    const ALL: [Page; 2] = [Page::Menus, Page::Callout];

    fn label(self) -> &'static str {
        match self {
            Page::Menus => "Menus",
            Page::Callout => "Callout boards",
        }
    }
}

/// Where the tab keeps the page it is on.
fn page_key() -> Id {
    Id::new("debug-page")
}

/// The whole tab: the page's own selector, then that page.
pub(super) fn tab(ui: &mut Ui) {
    let intro = "Live tuning for the real surfaces, with no surface on screen: \
        press Play to watch a page's motion, then copy its values into a preset.";
    note(ui, intro);
    page_selector(ui);
    match page(ui.ctx()) {
        Page::Menus => menus(ui),
        Page::Callout => callout_page(ui),
    }
}

/// A row of pages; the choice is kept for the session.
fn page_selector(ui: &mut Ui) {
    let mut picked = page(ui.ctx());
    row(ui, "Page", "Which animations this page tunes.", |ui| {
        for each in Page::ALL {
            if ui.selectable_label(picked == each, each.label()).clicked() {
                picked = each;
            }
        }
    });
    if picked != page(ui.ctx()) {
        ui.ctx().data_mut(|d| d.insert_temp(page_key(), picked));
    }
}

/// The page the tab is on, Menus until one is picked.
fn page(ctx: &egui::Context) -> Page {
    ctx.data(|d| d.get_temp::<Page>(page_key()))
        .unwrap_or(Page::Menus)
}

/// Every menu family, a section each: its knobs, then its motion.
fn menus(ui: &mut Ui) {
    for family in MENUS {
        section(ui, family.label());
        ui.push_id(family.label(), |ui| family_controls(ui, family));
    }
}

/// One family's entrance and exit, stored back only when it changes.
fn family_controls(ui: &mut Ui, family: Group) {
    let before = popup_tuning::get(ui.ctx(), family);
    let baseline = before.unwrap_or_else(|| Tuning::preset(family));
    let mut tuning = baseline;
    // The motion comes first, so a page can be watched before a knob is touched.
    let span = tuning.intro.total_span(1) + exit_span(tuning.exit);
    stage(ui, play_key(family.label()), span, |ui, tile, elapsed| {
        menu_card(ui, tile, elapsed, tuning.intro);
    });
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

/// The callout's own page: its entrance, its exit, its dot and bead, a play.
fn callout_page(ui: &mut Ui) {
    let before = popup_tuning::get(ui.ctx(), Group::Callout);
    let baseline = before.unwrap_or_else(|| Tuning::preset(Group::Callout));
    let mut tuning = baseline;
    let board_before = popup_tuning::board(ui.ctx());
    let mut board = board_before;
    let mut indicator = indicator_on(ui.ctx());
    section(ui, Group::Callout.label());
    let span = callout::lands(tuning.intro) + callout::BEAD_TIME;
    stage(ui, play_key("callout"), span, |ui, tile, elapsed| {
        let trigger = Rect::from_center_size(
            pos2(tile.left() + 52.0, tile.top() + 27.0),
            vec2(72.0, 26.0),
        );
        trigger_pill(ui, trigger);
        let id = Id::new("debug-callout-preview");
        callout::preview(ui, id, trigger, tile, elapsed as f64, indicator);
    });
    ui.push_id("callout-tuning", |ui| {
        group(ui, |ui| {
            intro_rows(ui, &mut tuning);
            note(
                ui,
                "Box opens the card out of its dot; Bloom arrives whole and only \
                 fades. The board reveals its words where they stand, so Distance \
                 and Start scale do not move it.",
            );
            divider(ui);
            exit_rows(ui, &mut tuning);
            divider(ui);
            board_rows(ui, &mut board);
            divider(ui);
            switch_row(
                ui,
                "Indicator",
                "The bead that points at the button; off leaves the bare card.",
                &mut indicator,
            );
        });
    });
    if tuning != baseline {
        popup_tuning::set(ui.ctx(), Group::Callout, tuning);
    }
    if board != board_before {
        popup_tuning::set_board(ui.ctx(), board);
    }
    if indicator != indicator_on(ui.ctx()) {
        ui.ctx()
            .data_mut(|d| d.insert_temp(indicator_key(), indicator));
    }
    export_row(ui, Group::Callout, tuning);
}

/// The board's own dials: its dot, its bead, where it opens from, how solid.
fn board_rows(ui: &mut Ui, board: &mut Board) {
    slider(ui, "Dot", &mut board.dot, 4.0..=64.0, 1.0, 0, " px");
    slider(ui, "Bead", &mut board.bead, 0.0..=32.0, 0.5, 1, " px");
    slider(ui, "Fade from", &mut board.solid, 0.0..=1.0, 0.01, 2, "");
    slider(
        ui,
        "Bead starts",
        &mut board.bead_at,
        0.0..=1.5,
        0.05,
        2,
        "x",
    );
    bead_move_row(ui, &mut board.bead_move);
    slider(
        ui,
        "Bead takes",
        &mut board.bead_time,
        0.02..=1.0,
        0.01,
        2,
        " s",
    );
    curve_editor(ui, "Bead curve", &mut board.bead_ease);
    origin_row(ui, &mut board.origin);
    note(
        ui,
        "Fade from 0 arrives out of nothing, 1 arrives already solid; the \
         middle opens from its own centre, the trigger from the bead's point. \
         Bead starts is where in the card's entrance its point begins: 1 once \
         the card has landed, 0.5 while it is still opening, above 1 a pause; \
         Bead takes is how long it takes, so shorter is faster, on whatever \
         curve Bead curve gives it. Grow swells it in place, Rise lifts it out \
         of the edge it stands on, Pop swells it past its size once.",
    );
}

/// How the bead comes out of the edge: swelled, risen or popped.
fn bead_move_row(ui: &mut Ui, how: &mut callout::BeadMove) {
    row(ui, "Bead move", "", |ui| {
        for each in callout::BeadMove::ALL {
            ui.selectable_value(how, each, each.label());
        }
    });
}

/// Where the box opens from: out of the board's middle, or off the trigger.
fn origin_row(ui: &mut Ui, origin: &mut callout::Origin) {
    row(ui, "Opens from", "", |ui| {
        for each in callout::Origin::ALL {
            ui.selectable_value(origin, each, each.label());
        }
    });
}

/// Each channel its own curve, so a fade can lag the box it rides in.
fn channel_curves(ui: &mut Ui, curves: &mut Curves) {
    let channels = [
        ("Grow curve", &mut curves.scale),
        ("Travel curve", &mut curves.rise),
        ("Fade curve", &mut curves.fade),
    ];
    for (label, slot) in channels {
        let mut own = slot.is_some();
        switch_row(ui, label, "Off inherits the curve above.", &mut own);
        if !own {
            *slot = None;
        } else {
            let mut ease = slot.unwrap_or(Ease::Out);
            curve_editor(ui, label, &mut ease);
            *slot = Some(ease);
        }
    }
}

/// Where the tab keeps whether the previewed board grows its bead.
fn indicator_key() -> Id {
    Id::new("debug-callout-indicator")
}

/// Whether the previewed board grows its bead, yes until switched off.
fn indicator_on(ctx: &egui::Context) -> bool {
    ctx.data(|d| d.get_temp::<bool>(indicator_key()))
        .unwrap_or(true)
}

/// Where a page keeps when its play started.
fn play_key(page: &str) -> Id {
    Id::new(("debug-play", page))
}

/// How long an exit takes; instant and reverse are known only at a run.
fn exit_span(exit: Exit) -> f32 {
    match exit {
        Exit::Fade(fade) => fade.duration,
        Exit::Reverse(_) | Exit::Instant => 0.0,
    }
}

/// A Play button and the tile its motion plays in.
///
/// Pressing it starts the run over; the page asks for frames while it lasts,
/// and the last frame stays up so the settled shape can be read.
fn stage(ui: &mut Ui, id: Id, span: f32, draw: impl FnOnce(&mut Ui, Rect, f32)) {
    let now = ui.ctx().input(|i| i.time);
    let mut run = ui.ctx().data(|d| d.get_temp::<f64>(id));
    row(
        ui,
        "Preview",
        "Watch the motion with nothing else on screen.",
        |ui| {
            if ui.button("Play").clicked() {
                run = Some(now);
                ui.ctx().data_mut(|d| d.insert_temp(id, now));
            }
        },
    );
    let t = Tokens::get(ui.ctx());
    let size = vec2(ui.available_width().min(360.0), 190.0);
    let (tile, _) = ui.allocate_exact_size(size, Sense::hover());
    ui.painter().rect_filled(tile, t.radius, t.surface);
    ui.painter()
        .rect_stroke(tile, t.radius, Stroke::new(1.0, t.line), StrokeKind::Inside);
    let Some(started) = run else {
        let hint = Align2::CENTER_CENTER;
        let font = theme::medium(t.text_small);
        ui.painter()
            .text(tile.center(), hint, "Press Play", font, t.muted);
        return;
    };
    let elapsed = ((now - started).max(0.0) as f32).min(span);
    if elapsed < span {
        ui.ctx().request_repaint();
    }
    draw(ui, tile, elapsed);
}

/// A popup card playing `spec` in the middle of `tile`.
///
/// Bloom scales the card; Box opens it from its middle, as the callout does.
fn menu_card(ui: &mut Ui, tile: Rect, elapsed: f32, spec: IntroSpec) {
    let t = Tokens::get(ui.ctx());
    let (frame, _) = intro_frame(elapsed, 0, spec);
    let card = Rect::from_center_size(tile.center(), tile.size() * vec2(0.46, 0.52));
    let (open, round) = match spec.arrival {
        Arrival::Scale => (choreo::pose_rect(card, frame), t.radius_lg),
        Arrival::Expand => {
            let open = callout::opening(
                card,
                card.center(),
                0.0,
                frame.sweep,
                callout::Origin::Middle,
            );
            let round = callout::rounding(open, 0.0, frame.sweep);
            (open, round as f32)
        }
    };
    let round = CornerRadius::same(round.clamp(0.0, 255.0) as u8);
    let shadow = ui.ctx().global_style().visuals.window_shadow;
    let mut painter = ui.painter().clone();
    painter.set_opacity(frame.opacity.clamp(0.0, 1.0));
    painter.add(shadow.as_shape(open, round));
    painter.rect_filled(open, round, t.card);
    painter.rect_stroke(open, round, Stroke::new(1.0, t.line), StrokeKind::Inside);
}

/// The little button a previewed board points away from.
fn trigger_pill(ui: &Ui, at: Rect) {
    let t = Tokens::get(ui.ctx());
    let painter = ui.painter();
    painter.rect_filled(at, t.radius, t.card);
    painter.rect_stroke(at, t.radius, Stroke::new(1.0, t.line), StrokeKind::Inside);
    let font = theme::medium(t.text_small);
    painter.text(at.center(), Align2::CENTER_CENTER, "Button", font, t.ink);
}

/// The entrance knobs: timing, shape, and the curve every channel inherits.
fn intro_rows(ui: &mut Ui, tuning: &mut Tuning) {
    let i = &mut tuning.intro;
    slider(ui, "Duration", &mut i.duration, 0.0..=1.0, 0.005, 3, " s");
    slider(ui, "Start scale", &mut i.from_scale, 0.0..=1.0, 0.01, 2, "");
    slider(ui, "Distance", &mut i.distance, 0.0..=80.0, 0.5, 1, " px");
    slider(ui, "Stagger", &mut i.stagger, 0.0..=1.0, 0.002, 3, " s");
    slider(ui, "Fade lead", &mut i.fade_lead, 0.1..=4.0, 0.05, 2, "x");
    arrival_row(ui, &mut i.arrival);
    curve_editor(ui, "Curve", &mut i.ease);
    channel_curves(ui, &mut i.curves);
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
                0.0..=1.0,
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
    slider(ui, "Reverse out", &mut secs, 0.0..=1.0, 0.005, 3, " s");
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
        Ease::Curve(_) => 12,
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
    if let Ease::Curve(path) = ease {
        path_editor(ui, rect, path);
        return;
    }
    let Ease::Bezier { x1, y1, x2, y2 } = ease else {
        note(ui, "Choose Bezier or Curve to shape this one.");
        return;
    };
    let h1 = to_screen(*x1, (*y1).clamp(0.0, 1.0));
    let h2 = to_screen(*x2, (*y2).clamp(0.0, 1.0));
    painter.line_segment([to_screen(0.0, 0.0), h1], Stroke::new(1.0, t.muted));
    painter.line_segment([to_screen(1.0, 1.0), h2], Stroke::new(1.0, t.muted));
    painter.circle_filled(h1, 6.0, t.accent);
    painter.circle_filled(h2, 6.0, t.accent);
    let drag = |resp: &egui::Response, x: &mut f32, y: &mut f32| {
        if resp.dragged_primary()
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
    if r1.dragged_primary() || r2.dragged_primary() {
        ui.ctx().request_repaint();
    }
    note(ui, "Drag the handles to shape the curve.");
}

/// A drawn curve's points: click to add one, drag to move it, right-click to drop.
///
/// The two ends hold still — a curve maps `0` to `0` and `1` to `1` — so only
/// a point between them can be placed or taken away.
fn path_editor(ui: &mut Ui, rect: Rect, path: &mut Path) {
    let t = Tokens::get(ui.ctx());
    let side = rect.width().max(1.0);
    let to_screen = |p: [f32; 2]| {
        let (x, y) = (
            p.first().copied().unwrap_or(0.0),
            p.last().copied().unwrap_or(0.0),
        );
        pos2(rect.left() + x * side, rect.bottom() - y * side)
    };
    let ground = ui.interact(rect, ui.id().with("path-ground"), Sense::click());
    let points = path.points().to_vec();
    let mut removed = false;
    for (i, p) in points.iter().enumerate() {
        let centre = to_screen(*p);
        let grip = ui.interact(
            Rect::from_center_size(centre, vec2(22.0, 22.0)),
            ui.id().with(("path-point", i)),
            Sense::click_and_drag(),
        );
        let interior = i > 0 && i + 1 < points.len();
        if grip.dragged_primary()
            && let Some(cur) = grip.interact_pointer_pos()
        {
            let x = ((cur.x - rect.left()) / side).clamp(0.0, 1.0);
            let y = ((rect.bottom() - cur.y) / side).clamp(-0.5, 1.5);
            path.place(i, x, y);
            ui.ctx().request_repaint();
        }
        if grip.secondary_clicked() && interior {
            path.remove(i);
            removed = true;
            break;
        }
        let fill = match interior {
            true => t.accent,
            false => t.muted,
        };
        let ring = match grip.hovered() && interior {
            true => t.ink,
            false => t.card,
        };
        ui.painter().circle_filled(centre, 6.0, ring);
        ui.painter().circle_filled(centre, 4.5, fill);
    }
    if !removed
        && ground.clicked()
        && let Some(click) = ground.interact_pointer_pos()
    {
        let near = points.iter().any(|p| to_screen(*p).distance(click) < 14.0);
        let x = ((click.x - rect.left()) / side).clamp(0.0, 1.0);
        let y = ((rect.bottom() - click.y) / side).clamp(-0.5, 1.5);
        if !near && path.add(x, y).is_some() {
            ui.ctx().request_repaint();
        }
    }
    note(
        ui,
        "Click the curve to add a point, drag one to move it, right-click to \
         take it away; the two ends stay put.",
    );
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
