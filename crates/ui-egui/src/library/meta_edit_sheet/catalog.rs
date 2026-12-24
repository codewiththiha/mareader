//! The catalog lookup panel: search states, merge plans, candidate cards.

use egui::{Align, Color32, Id, Layout, RichText, Stroke, Ui};
use mareader_engine::library::{CatalogCandidate, CatalogLookup, CatalogQuery};
use mareader_engine::toast::Toast;

use crate::shared;
use crate::theme::{self, Tokens};
use crate::ui_command::{Commands, Sent, UiCommand};

use super::draft::{Draft, MergePlan, merge_candidate, merge_changes};

/// The catalog lookup's live state; every outcome scrolls in and tells.
pub(super) fn lookup_view(
    ui: &mut Ui,
    key: Id,
    lookup: &CatalogLookup,
    query: &CatalogQuery,
    draft: &mut Draft,
    out: &mut Commands,
    t: &Tokens,
) {
    match lookup {
        CatalogLookup::Idle => {}
        CatalogLookup::Searching(active) if active == query => {
            let changed = fresh_state(ui, key, "search-seen", active);
            let focus = take_focus(ui);
            let row = ui
                .horizontal(|ui| {
                    crate::shared::loading_mark::slot(ui, 16.0, t.accent);
                    ui.label("Searching Open Library…");
                })
                .response;
            if changed || focus {
                shared::scroll::jump_to(ui, row.rect);
            }
        }
        CatalogLookup::Failed {
            query: active,
            message,
        } if active == query => {
            let changed = fresh_state(ui, key, "fail-seen", active);
            let focus = take_focus(ui);
            if changed {
                out.push(Sent::Ui(UiCommand::NotifyJump(
                    Toast::error("Catalog lookup failed — tap to review"),
                    Box::new(UiCommand::FocusCatalogStatus),
                )));
            }
            let wide = ui.available_width();
            let slot = shared::fold::glow_slot(ui);
            let banner = status_banner(
                ui,
                wide,
                t.danger,
                message,
                "Check Title, Author, or ISBN and try again.",
                t,
            );
            if changed || focus {
                shared::scroll::jump_to(ui, banner.rect);
                let now = ui.input(|i| i.time);
                ui.data_mut(|d| d.insert_temp(key.with("glow"), now));
            }
            shared::fold::glow_in(ui, key, banner.rect, ui.input(|i| i.time), slot);
        }
        CatalogLookup::Results {
            query: active,
            candidates,
        } if active == query => {
            let changed = fresh_state(ui, key, "results-seen", active);
            let focus = take_focus(ui);
            if candidates.is_empty() {
                if changed {
                    out.push(Sent::Ui(UiCommand::NotifyJump(
                        Toast::warning("No catalog matches — tap to review"),
                        Box::new(UiCommand::FocusCatalogStatus),
                    )));
                }
                let wide = ui.available_width();
                let slot = shared::fold::glow_slot(ui);
                let banner = status_banner(
                    ui,
                    wide,
                    t.warn,
                    "No matches found.",
                    "Try a different title or ISBN.",
                    t,
                );
                if changed || focus {
                    shared::scroll::jump_to(ui, banner.rect);
                    let now = ui.input(|i| i.time);
                    ui.data_mut(|d| d.insert_temp(key.with("glow"), now));
                }
                shared::fold::glow_in(ui, key, banner.rect, ui.input(|i| i.time), slot);
                return;
            }
            let plans: Vec<_> = candidates.iter().map(|c| merge_changes(draft, c)).collect();
            let actionable = plans.iter().filter(|p| !p.0.is_empty()).count();
            let applied_all = plans.iter().all(|p| p.0.is_empty() && p.1.is_empty());
            if changed {
                let now = ui.input(|i| i.time);
                ui.data_mut(|d| d.insert_temp(key.with("glow"), now));
                let toast = match (actionable, applied_all) {
                    (0, true) => "Already up to date — matches catalog record".to_owned(),
                    (0, false) => "Locked — unlock fields to merge".to_owned(),
                    (n, _) => {
                        let word = match n == 1 {
                            true => "match",
                            false => "matches",
                        };
                        format!("Found {n} catalog {word} — review to merge")
                    }
                };
                out.push(Sent::Ui(UiCommand::NotifyJump(
                    Toast::info(toast),
                    Box::new(UiCommand::FocusCatalogStatus),
                )));
            }
            let wide = ui.available_width();
            let frame = egui::Frame::new()
                .stroke(Stroke::new(1.0, t.line))
                .corner_radius(t.radius)
                .inner_margin(egui::Margin::same(10));
            let best = candidates.iter().map(|c| c.confidence).max();
            let refocus = changed || focus;
            let pad = frame.total_margin().left + frame.total_margin().right;
            let slot = shared::fold::glow_slot(ui);
            let group = frame
                .show(ui, |ui| {
                    ui.set_min_width(wide - pad);
                    ui.set_max_width(wide - pad);
                    ui.spacing_mut().item_spacing.y = 6.0;
                    let banner_note = format!("Matches {} catalog record.", candidates[0].provider);
                    let head = if applied_all {
                        status_banner(
                            ui,
                            ui.available_width(),
                            t.success,
                            "✓ Metadata is already up to date",
                            &banner_note,
                            t,
                        )
                    } else {
                        let head_text =
                            format!("Retrieved from the catalog — {actionable} to review");
                        let (rect, head) = ui.allocate_exact_size(
                            egui::vec2(ui.available_width(), 22.0),
                            egui::Sense::hover(),
                        );
                        let galley = ui.painter().layout_no_wrap(
                            head_text.clone(),
                            theme::semibold(t.text),
                            t.ink,
                        );
                        ui.painter().galley(
                            egui::pos2(rect.left(), rect.center().y - galley.size().y / 2.0),
                            galley,
                            t.ink,
                        );
                        head.widget_info(|| {
                            egui::WidgetInfo::labeled(egui::Role::Label, true, head_text.as_str())
                        });
                        head
                    };
                    if refocus {
                        shared::scroll::jump_to(ui, head.rect);
                    }
                    for (candidate, plan) in candidates.iter().zip(&plans) {
                        if candidate_card(
                            ui,
                            candidate,
                            Some(candidate.confidence) == best,
                            plan,
                            t,
                        ) {
                            merge_candidate(draft, candidate);
                        }
                    }
                })
                .response
                .rect;
            shared::fold::glow_in(ui, key, group, ui.input(|i| i.time), slot);
        }
        CatalogLookup::Searching(_)
        | CatalogLookup::Results { .. }
        | CatalogLookup::Failed { .. } => {
            ui.label("The draft changed since this search; search again for current details.");
        }
    }
}

/// Whether `query` is fresh for this tag; sibling stamps clear every call.
fn fresh_state(ui: &mut Ui, key: Id, tag: &str, query: &CatalogQuery) -> bool {
    ui.data_mut(|d| {
        let id = key.with(tag);
        for other in ["search-seen", "results-seen", "fail-seen"] {
            if other != tag {
                d.remove_temp::<CatalogQuery>(key.with(other));
            }
        }
        let seen = d.get_temp::<CatalogQuery>(id);
        d.insert_temp(id, query.clone());
        seen.as_ref() != Some(query)
    })
}

/// The toast tap asked to return to the catalog area.
fn take_focus(ui: &mut Ui) -> bool {
    let id = Id::unique("catalog-status-focus");
    let asked = ui.data_mut(|d| d.get_temp::<bool>(id).unwrap_or(false));
    if asked {
        ui.data_mut(|d| d.insert_temp(id, false));
    }
    asked
}

/// A soft tinted status banner with a recovery note.
fn status_banner(
    ui: &mut Ui,
    wide: f32,
    tint: Color32,
    message: &str,
    note: &str,
    t: &Tokens,
) -> egui::Response {
    let frame = egui::Frame::new()
        .fill(tint.lerp_to_gamma(t.card, 0.86))
        .stroke(Stroke::new(1.0, tint.lerp_to_gamma(t.card, 0.5)))
        .corner_radius(t.radius)
        .inner_margin(egui::Margin::same(10));
    let pad = frame.total_margin().left + frame.total_margin().right;
    let resp = frame
        .show(ui, |ui| {
            ui.set_min_width(wide - pad);
            ui.label(
                RichText::new(message)
                    .size(t.text)
                    .color(tint.lerp_to_gamma(t.ink, 0.3)),
            );
            ui.label(RichText::new(note).size(t.text_small).color(t.muted));
        })
        .response;
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, message));
    resp
}

/// One catalog candidate card: full width, anchored header, tidy body.
fn candidate_card(
    ui: &mut Ui,
    candidate: &CatalogCandidate,
    best: bool,
    plan: &MergePlan,
    t: &Tokens,
) -> bool {
    let mut merge = false;
    let wide = ui.available_width();
    let frame = egui::Frame::new()
        .stroke(Stroke::new(1.0, t.line))
        .corner_radius(t.radius)
        .inner_margin(egui::Margin::same(10));
    let pad = frame.total_margin().left + frame.total_margin().right;
    let card = frame
        .show(ui, |ui| {
            ui.set_min_width(wide - pad);
            ui.set_max_width(wide - pad);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                ui.label(
                    RichText::new(&candidate.provider)
                        .size(t.text_small)
                        .color(t.muted),
                );
                let pct = candidate.confidence;
                let (ink, fill) = match pct {
                    _ if pct >= 80 => (
                        t.success.lerp_to_gamma(t.ink, 0.35),
                        t.success.lerp_to_gamma(t.card, 0.82),
                    ),
                    _ if pct >= 50 => (
                        t.warn.lerp_to_gamma(t.ink, 0.45),
                        t.warn.lerp_to_gamma(t.card, 0.75),
                    ),
                    _ => (t.muted, t.card.lerp_to_gamma(t.muted, 0.18)),
                };
                let pill =
                    shared::feedback::pill_tag(ui, &format!("{pct}% match"), (ink, fill), 8.0);
                pill.widget_info(|| {
                    egui::WidgetInfo::labeled(egui::Role::Label, true, format!("{pct}% match"))
                });
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if !plan.0.is_empty() {
                        let pill = ui.add(
                            shared::buttons::primary_button(
                                ui,
                                None,
                                "Merge into draft",
                                t.accent,
                                t,
                            )
                            .min_size(egui::vec2(0.0, 22.0)),
                        );
                        merge = pill.clicked();
                    } else if !plan.1.is_empty() {
                        let chip =
                            shared::feedback::muted_chip(ui, "Locked — unlock fields to merge", t);
                        chip.widget_info(|| {
                            egui::WidgetInfo::labeled(
                                egui::Role::Label,
                                true,
                                "Locked — unlock fields to merge",
                            )
                        });
                        shared::buttons::tip(
                            &chip,
                            &format!("Differs: {}", plan.1.join(", ")),
                            None,
                        );
                    } else {
                        let done = shared::feedback::pill_tag(
                            ui,
                            "✓ Already applied",
                            (
                                t.success.lerp_to_gamma(t.ink, 0.35),
                                t.success.lerp_to_gamma(t.card, 0.82),
                            ),
                            8.0,
                        );
                        done.widget_info(|| {
                            egui::WidgetInfo::labeled(egui::Role::Label, true, "✓ Already applied")
                        });
                    }
                });
            });
            ui.add(egui::Label::new(RichText::new(candidate.title.as_str()).strong()).wrap());
            if let Some(author) = &candidate.author {
                ui.add(egui::Label::new(format!("Author: {author}")).wrap());
            }
            let preview = [
                candidate.metadata.publisher.as_deref(),
                candidate.metadata.published.as_deref(),
                candidate.metadata.isbn.as_deref(),
            ]
            .into_iter()
            .flatten()
            .collect::<Vec<_>>()
            .join(" · ");
            if !preview.is_empty() {
                ui.add(
                    egui::Label::new(RichText::new(preview).size(t.text_small).color(t.muted))
                        .wrap(),
                );
            }
            if !plan.0.is_empty() {
                ui.add(
                    egui::Label::new(
                        RichText::new(format!("Updates: {}", plan.0.join(", ")))
                            .size(t.text_small)
                            .color(t.muted),
                    )
                    .wrap(),
                );
            }
        })
        .response
        .rect;
    // The best match gets an accent bar in the card's left margin.
    if best {
        let bar = egui::Rect::from_min_max(
            egui::pos2(card.left() + 1.0, card.top() + 5.0),
            egui::pos2(card.left() + 4.0, card.bottom() - 5.0),
        );
        ui.painter()
            .rect_filled(bar, egui::CornerRadius::same(2), t.accent);
    }
    merge
}
