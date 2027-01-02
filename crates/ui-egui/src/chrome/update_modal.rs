//! Centered in-app startup update modal showing structured release highlights.

use egui::text::LayoutJob;
use egui::{
    Align, Context, Frame, Label, Layout, Margin, ProgressBar, Rect, RichText, ScrollArea, Sense,
    TextFormat, Ui, Vec2, pos2, vec2,
};
use mareader_engine::command::Command;
use mareader_engine::updates::{Action, ReleaseInfo, State, Status, UpdatePlatform};

use crate::icons::Icon;
use crate::modal::{self, Dialog};
use crate::theme::{self, Tokens};
use crate::ui_command::{Commands, Sent};

/// What the header's GitHub mark says it does.
const RELEASE_LABEL: &str = "View release on GitHub";

/// Draws the startup/manual update modal when an update prompt is open.
pub(crate) fn show(ctx: &Context, updates: &State, out: &mut Commands) {
    if !updates.modal_open() {
        return;
    }
    let Some(release) = updates.release() else {
        return;
    };
    let t = Tokens::get(ctx);
    let subtitle = format!(
        "Mareader {} is available (you have {}).",
        release.version,
        updates.current_version()
    );

    let modal = Dialog::new("update-available")
        .width(460.0)
        .show(ctx, |ui| {
            ui.spacing_mut().item_spacing.y = 12.0;

            header(ui, &subtitle, &t, out);
            summary_well(ui, release, &t);
            status_band(ui, updates, &t);
            hairline(ui, &t);
            action_row(ui, updates, release, &t, out);
        });

    if modal.should_close() {
        out.push(Sent::Engine(Command::Update(Action::Dismiss)));
    }
}

/// The mark, the title and its line, with the release page beside them.
fn header(ui: &mut Ui, subtitle: &str, t: &Tokens, out: &mut Commands) {
    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = 10.0;
        ui.add(Icon::Download.image(ui, 18.0).tint(t.accent));
        let room = (ui.available_width() - 30.0).max(0.0);
        ui.allocate_ui_with_layout(vec2(room, 0.0), Layout::top_down(Align::Min), |ui| {
            ui.set_width(room);
            ui.spacing_mut().item_spacing.y = 3.0;
            let title = RichText::new("Update available")
                .font(theme::medium(15.0))
                .color(t.ink);
            ui.add(Label::new(title).wrap());
            ui.add(Label::new(RichText::new(subtitle).color(t.muted)).wrap());
        });
        if release_link(ui, t) {
            out.push(Sent::Engine(Command::Update(Action::OpenNotes)));
        }
    });
}

/// A small GitHub mark, top-right, opening the release page.
fn release_link(ui: &mut Ui, t: &Tokens) -> bool {
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(22.0), Sense::click());
    if resp.hovered() {
        ui.painter().rect_filled(rect, t.radius, t.hover);
    }
    let mark = Rect::from_center_size(rect.center(), Vec2::splat(15.0));
    let tint = if resp.hovered() { t.ink } else { t.muted };
    Icon::GitHub.paint(ui, mark, tint);
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, RELEASE_LABEL));
    resp.on_hover_text(RELEASE_LABEL).clicked()
}

/// A hairline, so the footer stands apart from the notes above it.
fn hairline(ui: &mut Ui, t: &Tokens) {
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 1.0), Sense::hover());
    ui.painter().rect_filled(
        Rect::from_min_size(pos2(rect.min.x, rect.min.y), rect.size()),
        0.0,
        t.line,
    );
}

/// The notes, sunk into the card rather than boxed inside it.
fn summary_well(ui: &mut Ui, release: &ReleaseInfo, t: &Tokens) {
    Frame::new()
        .fill(theme::inset(t))
        .corner_radius(t.radius)
        .inner_margin(Margin::symmetric(14, 12))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            let salt = ("update-summary", &release.tag);
            let scroll = ScrollArea::vertical()
                .id_salt(salt)
                .max_height(240.0)
                .auto_shrink([false, true]);
            let scroll = crate::shared::apply_keyboard_scroll(ui, salt, scroll, true);
            let out = scroll.show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 6.0;
                if release.summary.is_empty() {
                    let text = "See the GitHub release page for what changed in this version.";
                    ui.add(Label::new(RichText::new(text).color(t.muted)).wrap());
                    return;
                }
                if !release.summary.added.is_empty() {
                    bullet_group(ui, "New", &release.summary.added, t);
                }
                if !release.summary.added.is_empty() && !release.summary.fixes.is_empty() {
                    ui.add_space(6.0);
                }
                if !release.summary.fixes.is_empty() {
                    bullet_group(ui, "Fixes", &release.summary.fixes, t);
                }
            });
            crate::shared::sync_keyboard_scroll(ui, salt, &out);
        });
}

fn bullet_group(ui: &mut Ui, title: &str, items: &[String], t: &Tokens) {
    let format = TextFormat {
        font_id: theme::medium(11.5),
        color: t.ink,
        extra_letter_spacing: 0.8,
        ..TextFormat::default()
    };
    let job = LayoutJob::single_section(title.to_uppercase(), format);
    ui.add(Label::new(job).selectable(false));
    for item in items {
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            ui.label(RichText::new("•").color(t.accent.gamma_multiply(0.62)));
            ui.add(Label::new(RichText::new(item).color(t.ink)).wrap());
        });
    }
}

fn status_band(ui: &mut Ui, updates: &State, t: &Tokens) {
    match updates.status() {
        Status::Downloading { received, total } => {
            let (frac, label) = match total {
                Some(total) if *total > 0 => {
                    let ratio = (*received as f32 / *total as f32).clamp(0.0, 1.0);
                    (ratio, format!("Downloading… {:.0}%", ratio * 100.0))
                }
                _ => (0.0, format!("Downloading… {} KB", received / 1024)),
            };
            ui.add(
                ProgressBar::new(frac)
                    .fill(t.accent)
                    .text(RichText::new(label).size(t.text_small)),
            );
        }
        Status::ReadyToRestart { version, .. } => {
            let msg = format!("Version {version} is verified and ready to install.");
            ui.add(Label::new(RichText::new(msg).size(t.text_small).color(t.muted)).wrap());
        }
        Status::Failed(err) => {
            ui.add(Label::new(RichText::new(err).size(t.text_small).color(t.danger)).wrap());
        }
        _ if !updates.can_self_update() => {
            let hint = match updates.platform() {
                UpdatePlatform::Mac => {
                    "Opens the download in your browser. Drag the updated app into Applications."
                }
                UpdatePlatform::Windows | UpdatePlatform::Linux => {
                    "Installed in a system folder — download the release or update via your package manager."
                }
            };
            ui.add(Label::new(RichText::new(hint).size(t.text_small).color(t.muted)).wrap());
        }
        _ => {}
    }
}

fn action_row(ui: &mut Ui, updates: &State, release: &ReleaseInfo, t: &Tokens, out: &mut Commands) {
    modal::buttons(ui, |ui| match updates.status() {
        Status::Downloading { .. } => {
            if modal::quiet(ui, "Hide", t).clicked() {
                out.push(Sent::Engine(Command::Update(Action::Dismiss)));
            }
        }
        Status::ReadyToRestart { .. } => {
            if modal::primary(ui, "Restart now", t.accent, t).clicked() {
                out.push(Sent::Engine(Command::Update(Action::Restart)));
            }
            if modal::secondary(ui, "Later", t).clicked() {
                out.push(Sent::Engine(Command::Update(Action::Dismiss)));
            }
        }
        Status::Failed(_) => {
            if modal::primary(ui, "Download manually", t.accent, t).clicked() {
                out.push(Sent::Engine(Command::Update(Action::OpenDownload)));
            }
            if modal::secondary(ui, "Later", t).clicked() {
                out.push(Sent::Engine(Command::Update(Action::Dismiss)));
            }
        }
        _ if updates.can_self_update() => {
            if modal::primary(ui, "Update & Restart", t.accent, t).clicked() {
                out.push(Sent::Engine(Command::Update(Action::Install)));
            }
            if modal::quiet(ui, "Release notes", t).clicked() {
                out.push(Sent::Engine(Command::Update(Action::OpenNotes)));
            }
            if modal::secondary(ui, "Later", t).clicked() {
                out.push(Sent::Engine(Command::Update(Action::Dismiss)));
            }
        }
        _ => {
            if modal::primary(ui, "Download update", t.accent, t).clicked() {
                out.push(Sent::Engine(Command::Update(Action::OpenDownload)));
            }
            if release.download_url != release.html_url
                && modal::secondary(ui, "Release notes", t).clicked()
            {
                out.push(Sent::Engine(Command::Update(Action::OpenNotes)));
            }
            if modal::secondary(ui, "Later", t).clicked() {
                out.push(Sent::Engine(Command::Update(Action::Dismiss)));
            }
        }
    });
}
