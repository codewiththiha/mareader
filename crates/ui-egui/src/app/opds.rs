//! The online catalog page: one catalog's shelves below the bar.

use super::*;
use crate::icons::Icon;
use crate::modal::{primary, quiet, secondary};
use crate::shared;
use crate::theme::{self, Tokens};
use egui::{
    Align, Button, CornerRadius, Frame, Id, Label, Layout, Margin, RichText, ScrollArea, Sense,
    Stroke, Ui, UiBuilder, pos2, vec2,
};
use mareader_engine::command::Command;
use mareader_engine::library::State as LibraryState;
use mareader_engine::opds::Action as OpdsAction;
use mareader_engine::opds::fetch::feed_key;
use mareader_engine::opds::{Feed, Link, NavItem, Publication, Skeleton, entry_key, ext_of};

use super::feed_covers::FeedCovers;
use mareader_engine::route::Route;
use mareader_settings::Catalog;

/// The page column stays near screen width on wide windows.
const MAX_W: f32 = 1040.0;
/// The page's side margin.
const MARGIN: f32 = 24.0;
/// A navigation card never goes narrower than this.
const NAV_MIN_W: f32 = 240.0;
/// A book cover cell never goes narrower than this.
const PUB_MIN_W: f32 = 150.0;

impl MareaderApp {
    /// The catalog being browsed and the feed open in it, when both stand.
    fn opds_current(&self) -> Option<(Catalog, String)> {
        let id = self.session.opds_at()?;
        let catalog = self.settings().opds.get(id)?.clone();
        let url = self
            .session
            .opds_url()
            .filter(|url| !url.is_empty())
            .map(str::to_owned)
            .unwrap_or_else(|| catalog.url.clone());
        Some((catalog, url))
    }

    /// The title the bar shows: the open feed, else the catalog.
    pub(super) fn opds_title(&self) -> String {
        let Some((catalog, url)) = self.opds_current() else {
            return "Online Library".to_owned();
        };
        let key = feed_key(&catalog, &url);
        let library = self.session.library();
        if let Some(want) = self.session.opds_pub()
            && let Some(feed) = library.opds.feed(&key)
            && let Some(pub_) = find_pub(feed, want)
            && !pub_.title.trim().is_empty()
        {
            return pub_.title.trim().to_owned();
        }
        library
            .opds
            .feed(&key)
            .map(|feed| feed.title.trim())
            .filter(|title| !title.is_empty())
            .map(str::to_owned)
            .unwrap_or(catalog.name)
    }

    /// What the Opds bar carries: the trail, the catalog, its search.
    pub(super) fn opds_bar(&self) -> OpdsBar {
        let current = self.opds_current();
        let can_search = current.as_ref().is_some_and(|(catalog, url)| {
            let key = feed_key(catalog, url);
            self.session
                .library()
                .opds
                .feed(&key)
                .and_then(|feed| feed.search_link())
                .is_some()
        });
        crate::titlebar::OpdsBar {
            trail: self.session.opds_trail(),
            catalog: current.map(|(catalog, _)| catalog),
            catalog_id: self.session.opds_at().unwrap_or_default().to_owned(),
            can_search,
        }
    }

    /// One catalog's shelves: header, cards, books, and the way onward.
    pub(super) fn opds_page(&mut self, ui: &mut Ui, ctx: &Context, out: &mut Commands) {
        self.ui.pane_rects.clear();
        self.ui.panes_area = None;
        self.ui.library_rect = None;
        let t = Tokens::get(ctx);
        let bar = Route::Opds.bar();
        let pinned = self.settings().chrome.pinned(bar);
        let top = self.ui.titlebar.page_top(ctx, bar, pinned);
        let full = ui.max_rect();
        ui.painter().rect_filled(full, 0.0, t.paper);
        let col = column(full, top);
        let current = self.opds_current();
        let builder = UiBuilder::new()
            .max_rect(col)
            .layout(Layout::top_down(Align::Min));
        let mut covers = std::mem::take(&mut self.ui.feed_covers);
        ui.scope_builder(builder, |ui| {
            let Some((catalog, url)) = &current else {
                empty(ui, &t, out);
                return;
            };
            let library = self.session.library();
            let key = feed_key(catalog, url);
            let feed = library.opds.feed(&key);
            let error = library.opds.feed_error(&key).map(str::to_owned);
            let fetching = library.opds.fetching(&key);
            let hint = self.session.opds_skeleton().unwrap_or_default();
            let pub_key = self.session.opds_pub().map(str::to_owned);
            if let Some(feed) = feed {
                pager(ui, feed, &t, out);
            }
            if feed.is_none() && !fetching && error.is_none() {
                out.push(Sent::Engine(Command::Opds(OpdsAction::FetchFeed {
                    catalog: catalog.clone(),
                    url: url.clone(),
                })));
            }
            let body = ScrollArea::vertical()
                .id_salt("opds-page")
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    contents(
                        ui,
                        catalog,
                        url,
                        feed,
                        error.as_deref(),
                        fetching,
                        library,
                        hint,
                        pub_key.as_deref(),
                        &mut covers,
                        &t,
                        out,
                    );
                });
            shared::scroll_fades(ui, &body, t.paper);
        });
        self.ui.feed_covers = covers;
    }
}

/// The centred column below `top`.
fn column(full: egui::Rect, top: f32) -> egui::Rect {
    let width = (full.width() - 2.0 * MARGIN).clamp(0.0, MAX_W);
    let left = full.center().x - width / 2.0;
    let bottom = (full.bottom() - MARGIN).max(top + 12.0);
    egui::Rect::from_min_max(pos2(left, top + 18.0), pos2(left + width, bottom))
}

/// No catalog open: the way to the catalogs, and back to the library.
fn empty(ui: &mut Ui, t: &Tokens, out: &mut Commands) {
    ui.with_layout(Layout::top_down(Align::Center), |ui| {
        ui.add_space(70.0);
        ui.label(RichText::new("Online Library").size(22.0).color(t.ink));
        ui.add_space(8.0);
        ui.label(
            RichText::new("Choose a catalog to browse it here.")
                .size(t.text_small)
                .color(t.muted),
        );
        ui.add_space(18.0);
        ui.horizontal(|ui| {
            if secondary(ui, "Online catalogs", t).clicked() {
                out.push(Sent::Engine(Command::Opds(OpdsAction::ShowCatalogs)));
            }
            if quiet(ui, "Back to library", t).clicked() {
                out.push(Sent::Engine(Command::ShowRoute(Route::Library)));
            }
        });
    });
}

/// Header, facets, shelves and books for one loaded (or loading) feed.
#[allow(clippy::too_many_arguments)]
fn contents(
    ui: &mut Ui,
    catalog: &Catalog,
    url: &str,
    feed: Option<&Feed>,
    error: Option<&str>,
    fetching: bool,
    library: &LibraryState,
    hint: Skeleton,
    pub_key: Option<&str>,
    covers: &mut FeedCovers,
    t: &Tokens,
    out: &mut Commands,
) {
    if let Some(feed) = feed
        && let Some(want) = pub_key
        && let Some(pub_) = find_pub(feed, want)
    {
        detail(ui, pub_, catalog, library, covers, t, out);
        footer(ui, catalog, t, out);
        return;
    }
    let title = feed
        .map(|feed| feed.title.trim())
        .filter(|title| !title.is_empty())
        .map(str::to_owned)
        .unwrap_or_else(|| catalog.name.clone());
    let subtitle = feed
        .map(|feed| feed.subtitle.trim())
        .filter(|sub| !sub.is_empty())
        .map(str::to_owned)
        .unwrap_or_else(|| catalog.url.clone());
    ui.label(RichText::new(title).font(theme::medium(22.0)).color(t.ink));
    ui.label(RichText::new(subtitle).size(t.text_small).color(t.muted));
    if fetching && feed.is_some() {
        ui.label(RichText::new("Updating…").size(t.text_small).color(t.muted));
    }
    ui.add_space(14.0);
    let Some(feed) = feed else {
        if fetching {
            skeleton(ui, t, hint);
        } else if let Some(why) = error {
            error_row(ui, why, catalog, url, t, out);
        } else {
            ui.label(RichText::new("Loading…").size(t.text_small).color(t.muted));
        }
        footer(ui, catalog, t, out);
        return;
    };
    facets(ui, feed, t, out);
    nav_grid(ui, &feed.navigation, library, covers, t, out);
    pub_grid(ui, &feed.publications, library, covers, t, out);
    for group in &feed.groups {
        if !group.title.trim().is_empty() {
            heading(ui, &group.title, t);
        }
        nav_grid(ui, &group.navigation, library, covers, t, out);
        pub_grid(ui, &group.publications, library, covers, t, out);
    }
    if feed.is_empty() {
        ui.label(
            RichText::new("Nothing is shelved here yet.")
                .size(t.text_small)
                .color(t.muted),
        );
        ui.add_space(6.0);
    }
    footer(ui, catalog, t, out);
}

/// The catalog's address and the two ways off the page.
fn footer(ui: &mut Ui, catalog: &Catalog, t: &Tokens, out: &mut Commands) {
    ui.add_space(8.0);
    ui.label(
        RichText::new(&catalog.url)
            .size(t.text_small)
            .color(t.muted),
    );
    ui.add_space(8.0);
    ui.horizontal(|ui| {
        if secondary(ui, "Online catalogs", t).clicked() {
            out.push(Sent::Engine(Command::Opds(OpdsAction::ShowCatalogs)));
        }
        if quiet(ui, "Back to library", t).clicked() {
            out.push(Sent::Engine(Command::ShowRoute(Route::Library)));
        }
    });
    ui.add_space(24.0);
}

/// First, previous, page number, next, and last: the way through a feed.
fn pager(ui: &mut Ui, feed: &Feed, t: &Tokens, out: &mut Commands) {
    let later: Vec<String> = [feed.next_link(), feed.last_link()]
        .into_iter()
        .flatten()
        .map(|link| link.href.clone())
        .collect();
    let sooner: Vec<String> = [feed.first_link(), feed.prev_link()]
        .into_iter()
        .flatten()
        .map(|link| link.href.clone())
        .collect();
    if sooner.is_empty() && later.is_empty() && feed.page == 0 {
        return;
    }
    ui.horizontal(|ui| {
        for (at, label) in ["First", "Prev"].iter().enumerate() {
            if let Some(href) = sooner.get(at)
                && quiet(ui, label, t).clicked()
            {
                out.push(Sent::Engine(Command::Opds(OpdsAction::OpenUrl {
                    url: href.clone(),
                })));
            }
        }
        if feed.page > 0 {
            ui.add_space(8.0);
            ui.label(small(&format!("Page {}", feed.page), t));
            ui.add_space(8.0);
        }
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            for (at, label) in ["Last", "Next"].iter().enumerate() {
                if let Some(href) = later.get(1 - at)
                    && quiet(ui, label, t).clicked()
                {
                    out.push(Sent::Engine(Command::Opds(OpdsAction::OpenUrl {
                        url: href.clone(),
                    })));
                }
            }
        });
    });
    ui.add_space(4.0);
}

/// Placeholders shaped like the feed expected, while it loads.
fn skeleton(ui: &mut Ui, t: &Tokens, hint: Skeleton) {
    match hint {
        Skeleton::Labels => skeleton_labels(ui, t),
        Skeleton::Covers => skeleton_covers(ui, t),
        Skeleton::Rows => skeleton_rows(ui, t),
    }
}

/// Label cards standing in for navigation while a feed loads.
fn skeleton_labels(ui: &mut Ui, t: &Tokens) {
    for _ in 0..3 {
        Frame::new()
            .fill(t.card)
            .stroke(Stroke::new(1.0, t.line))
            .corner_radius(t.radius_lg)
            .inner_margin(Margin::same(14))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                let w = ui.available_width();
                let (wide, _) = ui.allocate_exact_size(vec2(w * 0.45, 12.0), Sense::hover());
                ui.painter()
                    .rect_filled(wide, CornerRadius::same(4), t.accent_soft);
                ui.add_space(8.0);
                let (mean, _) = ui.allocate_exact_size(vec2(w * 0.7, 10.0), Sense::hover());
                ui.painter()
                    .rect_filled(mean, CornerRadius::same(4), t.line);
            });
        ui.add_space(10.0);
    }
}

/// Cover cells standing in for books while a feed loads.
fn skeleton_covers(ui: &mut Ui, t: &Tokens) {
    let avail = ui.available_width();
    let cols = (((avail + 14.0) / (PUB_MIN_W + 14.0)).floor() as usize).clamp(1, 6);
    let cell_w = (avail - (cols - 1) as f32 * 14.0) / cols as f32;
    for _ in 0..2 {
        ui.horizontal(|ui| {
            for _ in 0..cols {
                let (rect, _) = ui.allocate_exact_size(vec2(cell_w, cell_w * 1.5), Sense::hover());
                ui.painter().rect_filled(rect, t.radius_lg, t.accent_soft);
            }
        });
        ui.add_space(14.0);
    }
}

/// Book rows standing in for publications while a feed loads.
fn skeleton_rows(ui: &mut Ui, t: &Tokens) {
    for _ in 0..3 {
        Frame::new()
            .fill(t.card)
            .stroke(Stroke::new(1.0, t.line))
            .corner_radius(t.radius_lg)
            .inner_margin(Margin::symmetric(14, 12))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal_top(|ui| {
                    let size = vec2(36.0, 54.0);
                    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
                    ui.painter()
                        .rect_filled(rect, CornerRadius::same(4), t.accent_soft);
                    ui.add_space(10.0);
                    ui.vertical(|ui| {
                        let w = ui.available_width();
                        let (wide, _) =
                            ui.allocate_exact_size(vec2(w * 0.45, 12.0), Sense::hover());
                        ui.painter()
                            .rect_filled(wide, CornerRadius::same(4), t.line);
                        ui.add_space(8.0);
                        let (mean, _) = ui.allocate_exact_size(vec2(w * 0.7, 10.0), Sense::hover());
                        ui.painter()
                            .rect_filled(mean, CornerRadius::same(4), t.line);
                    });
                });
            });
        ui.add_space(8.0);
    }
}

/// Why the feed never arrived, and the way to ask again.
fn error_row(ui: &mut Ui, why: &str, catalog: &Catalog, url: &str, t: &Tokens, out: &mut Commands) {
    Frame::new()
        .fill(t.danger.gamma_multiply(0.08))
        .stroke(Stroke::new(1.0, t.danger.gamma_multiply(0.4)))
        .corner_radius(t.radius_lg)
        .inner_margin(Margin::same(14))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.add(Icon::Alert.image(ui, 18.0).tint(t.danger));
                ui.add_space(2.0);
                ui.vertical(|ui| {
                    ui.label(
                        RichText::new("Couldn't load this shelf")
                            .font(theme::medium(14.0))
                            .color(t.ink),
                    );
                    ui.add(Label::new(RichText::new(why).size(t.text_small).color(t.muted)).wrap());
                });
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if primary(ui, "Retry", t.accent, t).clicked() {
                        out.push(Sent::Engine(Command::Opds(OpdsAction::FetchFeed {
                            catalog: catalog.clone(),
                            url: url.to_owned(),
                        })));
                    }
                });
            });
        });
}

/// The feed's facet groups as rows of chips.
fn facets(ui: &mut Ui, feed: &Feed, t: &Tokens, out: &mut Commands) {
    for facet in &feed.facets {
        if facet.links.is_empty() {
            continue;
        }
        if !facet.title.trim().is_empty() {
            ui.label(small(&facet.title, t));
            ui.add_space(4.0);
        }
        ui.horizontal_wrapped(|ui| {
            for link in &facet.links {
                let label = if link.title.trim().is_empty() {
                    link.href.rsplit('/').next().unwrap_or_default().to_owned()
                } else {
                    link.title.clone()
                };
                if label.is_empty() {
                    continue;
                }
                let chip = Button::new(RichText::new(label).size(t.text_small).color(t.ink))
                    .fill(t.card)
                    .stroke(Stroke::new(1.0, t.line))
                    .corner_radius(CornerRadius::same(13))
                    .min_size(vec2(0.0, 26.0));
                if ui.add(chip).clicked() {
                    out.push(Sent::Engine(Command::Opds(OpdsAction::OpenUrl {
                        url: link.href.clone(),
                    })));
                }
            }
        });
        ui.add_space(12.0);
    }
}

/// Navigation cards in a row of even columns.
fn nav_grid(
    ui: &mut Ui,
    items: &[NavItem],
    library: &LibraryState,
    covers: &mut FeedCovers,
    t: &Tokens,
    out: &mut Commands,
) {
    if items.is_empty() {
        return;
    }
    let avail = ui.available_width();
    let cols = (((avail + 12.0) / (NAV_MIN_W + 12.0)).floor() as usize).clamp(1, 3);
    let card_w = (avail - (cols - 1) as f32 * 12.0) / cols as f32;
    for chunk in items.chunks(cols) {
        ui.horizontal(|ui| {
            for item in chunk {
                nav_card(ui, item, card_w, library, covers, t, out);
                ui.add_space(12.0);
            }
        });
        ui.add_space(12.0);
    }
}

/// One navigation card: cover, title, summary, and the way in.
fn nav_card(
    ui: &mut Ui,
    item: &NavItem,
    width: f32,
    library: &LibraryState,
    covers: &mut FeedCovers,
    t: &Tokens,
    out: &mut Commands,
) {
    let title = label_or(&item.title, &item.href);
    let frame = Frame::new()
        .fill(t.card)
        .stroke(Stroke::new(1.0, t.line))
        .corner_radius(t.radius_lg)
        .inner_margin(Margin::same(14))
        .show(ui, |ui| {
            let inner_w = (width - 28.0).max(60.0);
            ui.set_width(inner_w);
            ui.set_min_height(58.0);
            ui.horizontal_top(|ui| {
                if cover_art(ui, covers, library, item.cover.as_deref(), "", 44.0, t) {
                    ui.add_space(10.0);
                }
                ui.vertical(|ui| {
                    ui.set_width((inner_w - 92.0).max(40.0));
                    ui.add(
                        Label::new(RichText::new(&title).font(theme::medium(14.0)).color(t.ink))
                            .wrap(),
                    );
                    if !item.summary.trim().is_empty() {
                        ui.add(
                            Label::new(
                                RichText::new(&item.summary)
                                    .size(t.text_small)
                                    .color(t.muted),
                            )
                            .wrap(),
                        );
                    }
                });
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.add(Icon::ChevronRight.image(ui, 16.0).tint(t.muted));
                });
            });
        });
    let rect = frame.response.rect;
    let r = ui.interact(
        rect,
        Id::unique(("opds-nav", item.href.clone())),
        Sense::click(),
    );
    if r.hovered() {
        ui.painter().rect_stroke(
            rect,
            t.radius_lg,
            Stroke::new(1.5, t.accent),
            egui::StrokeKind::Inside,
        );
    }
    let r = r.on_hover_cursor(egui::CursorIcon::PointingHand);
    r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &title));
    if r.clicked() {
        out.push(Sent::Engine(Command::Opds(OpdsAction::OpenUrl {
            url: item.href.clone(),
        })));
    }
}

/// Publication cover cells in a grid; a click opens the book's page.
fn pub_grid(
    ui: &mut Ui,
    pubs: &[Publication],
    library: &LibraryState,
    covers: &mut FeedCovers,
    t: &Tokens,
    out: &mut Commands,
) {
    if pubs.is_empty() {
        return;
    }
    let avail = ui.available_width();
    let cols = (((avail + 14.0) / (PUB_MIN_W + 14.0)).floor() as usize).clamp(1, 6);
    let cell_w = (avail - (cols - 1) as f32 * 14.0) / cols as f32;
    for chunk in pubs.chunks(cols) {
        ui.horizontal(|ui| {
            for pub_ in chunk {
                pub_cell(ui, pub_, cell_w, library, covers, t, out);
                ui.add_space(14.0);
            }
        });
        ui.add_space(14.0);
    }
}

/// One cover cell: art or its blank, title, and authors.
fn pub_cell(
    ui: &mut Ui,
    pub_: &Publication,
    width: f32,
    library: &LibraryState,
    covers: &mut FeedCovers,
    t: &Tokens,
    out: &mut Commands,
) {
    let title = placed_title(pub_);
    let key = entry_key(pub_);
    let inner_w = (width - 20.0).max(60.0);
    let frame = Frame::new()
        .fill(t.card)
        .stroke(Stroke::new(1.0, t.line))
        .corner_radius(t.radius_lg)
        .inner_margin(Margin::same(10))
        .show(ui, |ui| {
            ui.vertical(|ui| {
                ui.set_width(inner_w);
                let drew = cover_art(
                    ui,
                    covers,
                    library,
                    pub_.cover.as_deref(),
                    &pub_.updated,
                    inner_w,
                    t,
                );
                if !drew {
                    let (rect, _) =
                        ui.allocate_exact_size(vec2(inner_w, inner_w * 1.45), Sense::hover());
                    ui.painter()
                        .rect_filled(rect, CornerRadius::same(6), t.accent_soft);
                }
                ui.add_space(8.0);
                ui.add(
                    Label::new(RichText::new(&title).font(theme::medium(13.5)).color(t.ink)).wrap(),
                );
                let meta = meta_line(pub_);
                if !meta.is_empty() {
                    ui.label(small(&cap(&meta, 56), t));
                }
            });
        });
    let rect = frame.response.rect;
    let r = ui.interact(rect, Id::unique(("opds-pub", key.clone())), Sense::click());
    if r.hovered() {
        ui.painter().rect_stroke(
            rect,
            t.radius_lg,
            Stroke::new(1.5, t.accent),
            egui::StrokeKind::Inside,
        );
    }
    let r = r.on_hover_cursor(egui::CursorIcon::PointingHand);
    r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &title));
    if r.clicked() {
        out.push(Sent::Engine(Command::Opds(OpdsAction::OpenPublication {
            key,
        })));
    }
}

/// One publication's page: big art, full words, and every format offered.
fn detail(
    ui: &mut Ui,
    pub_: &Publication,
    catalog: &Catalog,
    library: &LibraryState,
    covers: &mut FeedCovers,
    t: &Tokens,
    out: &mut Commands,
) {
    let title = display_title(pub_);
    let key = entry_key(pub_);
    let taken = library.opds.taken(&catalog.id, &key, &pub_.updated);
    let taking = library.opds.taking(&catalog.id, &key);
    let formats = pub_.formats();
    ui.horizontal(|ui| {
        ui.add(Icon::ChevronLeft.image(ui, 14.0).tint(t.muted));
        if quiet(ui, "Shelves", t).clicked() {
            out.push(Sent::Engine(Command::NavigateBack));
        }
    });
    ui.add_space(12.0);
    ui.horizontal_top(|ui| {
        let drew = cover_art(
            ui,
            covers,
            library,
            pub_.cover.as_deref(),
            &pub_.updated,
            150.0,
            t,
        );
        if !drew {
            let (rect, _) = ui.allocate_exact_size(vec2(150.0, 225.0), Sense::hover());
            ui.painter()
                .rect_filled(rect, CornerRadius::same(8), t.accent_soft);
        }
        ui.add_space(18.0);
        ui.vertical(|ui| {
            ui.set_width((ui.available_width() - 200.0).max(160.0));
            ui.add(Label::new(RichText::new(&title).font(theme::medium(20.0)).color(t.ink)).wrap());
            if !pub_.subtitle.trim().is_empty() {
                ui.label(small(pub_.subtitle.trim(), t));
            }
            let meta = meta_line(pub_);
            if !meta.is_empty() {
                ui.add_space(4.0);
                ui.label(RichText::new(&meta).font(theme::medium(14.0)).color(t.ink));
            }
            let mut facts: Vec<String> = Vec::new();
            if !pub_.language.trim().is_empty() {
                facts.push(pub_.language.trim().to_owned());
            }
            if !pub_.identifier.trim().is_empty() {
                facts.push(pub_.identifier.trim().to_owned());
            }
            if !pub_.subjects.is_empty() {
                facts.push(pub_.subjects.join(", "));
            }
            if !facts.is_empty() {
                ui.label(small(&facts.join(" · "), t));
            }
            if !pub_.summary.trim().is_empty() {
                ui.add_space(10.0);
                ui.add(
                    Label::new(RichText::new(pub_.summary.trim()).size(t.text).color(t.ink)).wrap(),
                );
            }
            ui.add_space(16.0);
            download_row(ui, pub_, &formats, taken, taking, catalog, t, out);
            if let Some(link) = pub_.catalog_link() {
                ui.add_space(8.0);
                let href = link.href.clone();
                if secondary(ui, "Other editions", t).clicked() {
                    out.push(Sent::Engine(Command::Opds(OpdsAction::OpenUrl {
                        url: href,
                    })));
                }
            }
        });
    });
}

/// The download choice: the best format plainly, the rest in a menu.
#[allow(clippy::too_many_arguments)]
fn download_row(
    ui: &mut Ui,
    pub_: &Publication,
    formats: &[&Link],
    taken: bool,
    taking: bool,
    catalog: &Catalog,
    t: &Tokens,
    out: &mut Commands,
) {
    let Some(first) = formats.first() else {
        ui.label(small("No downloadable file is offered here.", t));
        return;
    };
    match (taken, taking) {
        (true, _) => {
            ui.add_enabled(
                false,
                Button::new(RichText::new("In library").color(t.muted))
                    .corner_radius(t.radius)
                    .min_size(vec2(120.0, 34.0)),
            );
        }
        (_, true) => {
            ui.add_enabled(
                false,
                Button::new(RichText::new("Downloading…").color(t.muted))
                    .corner_radius(t.radius)
                    .min_size(vec2(140.0, 34.0)),
            );
        }
        _ => {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 0.0;
                let ink = theme::ink_on(t.accent);
                let round = t.radius.round() as u8;
                let joint = u8::from(formats.len() > 1) * round;
                let label = format!("Download {}", badge_text(first));
                let head = Button::new(RichText::new(&label).color(ink))
                    .fill(t.accent)
                    .corner_radius(CornerRadius {
                        nw: round,
                        sw: round,
                        ne: round - joint,
                        se: round - joint,
                    })
                    .min_size(vec2(84.0, 30.0));
                let head = ui.add(head).on_hover_cursor(egui::CursorIcon::PointingHand);
                if head.clicked() {
                    push_download(out, catalog, pub_, first);
                }
                if formats.len() > 1 {
                    let tail = Button::new(Icon::ChevronDown.image(ui, 14.0).tint(ink))
                        .fill(t.accent)
                        .corner_radius(CornerRadius {
                            nw: 0,
                            sw: 0,
                            ne: round,
                            se: round,
                        })
                        .min_size(vec2(28.0, 30.0));
                    let more = ui.add(tail).on_hover_cursor(egui::CursorIcon::PointingHand);
                    let menu = Id::unique(("opds-formats", entry_key(pub_)));
                    let popup = egui::Popup::from_toggle_button_response(&more)
                        .id(menu)
                        .sense(shared::POPUP_SENSE)
                        .close_behavior(egui::PopupCloseBehavior::CloseOnClick)
                        .align(egui::RectAlign::BOTTOM_START)
                        .gap(6.0)
                        .width(260.0);
                    shared::popup::show(popup, |ui| {
                        shared::menu_style(ui, 260.0);
                        for link in formats.iter() {
                            let label = format_label(link);
                            if shared::menu_row(ui, Icon::Download, &label, None, false).clicked() {
                                push_download(out, catalog, pub_, link);
                            }
                        }
                        shared::close_on_key(ui);
                    });
                }
            });
        }
    }
}

/// Queues one format's download to the library.
fn push_download(out: &mut Commands, catalog: &Catalog, pub_: &Publication, link: &Link) {
    out.push(Sent::Engine(Command::Opds(OpdsAction::Download {
        catalog: catalog.id.clone(),
        key: entry_key(pub_),
        title: display_title(pub_),
        url: link.href.clone(),
        kind: link.kind.clone(),
        meta: Box::new(pub_.meta()),
        updated: pub_.updated.clone(),
    })));
}

/// A format's menu words: the feed's own name for it, else its badge.
fn format_label(link: &Link) -> String {
    let named = link.title.trim();
    if named.is_empty() {
        badge_text(link)
    } else {
        cap(named, 64)
    }
}

/// Draws one cover at `width`, keeping its shape; true when art showed.
fn cover_art(
    ui: &mut Ui,
    covers: &mut FeedCovers,
    library: &LibraryState,
    url: Option<&str>,
    updated: &str,
    width: f32,
    _t: &Tokens,
) -> bool {
    let Some(url) = url.filter(|url| !url.is_empty()) else {
        return false;
    };
    let Some(tex) = covers.texture(ui.ctx(), library, url, updated) else {
        return false;
    };
    let [tex_w, tex_h] = tex.resolution();
    let height = if tex_w > 0 {
        (width * tex_h as f32 / tex_w as f32).clamp(width * 0.6, width * 1.7)
    } else {
        width * 1.5
    };
    let size = vec2(tex_w as f32, tex_h as f32);
    let source = egui::load::SizedTexture::new(tex.id(), size);
    ui.add(egui::Image::from_texture(source).fit_to_exact_size(vec2(width, height)));
    true
}

/// A publication by its entry key, at any group depth little feeds use.
fn find_pub<'a>(feed: &'a Feed, key: &str) -> Option<&'a Publication> {
    feed.publications
        .iter()
        .chain(
            feed.groups
                .iter()
                .flat_map(|group| group.publications.iter()),
        )
        .find(|pub_| entry_key(pub_) == key || pub_.id == key)
}

/// The words a book is called by, series place included.
fn placed_title(pub_: &Publication) -> String {
    let title = display_title(pub_);
    match &pub_.series {
        Some(series) => match &series.position {
            Some(pos) if !pos.is_empty() => format!("{title} #{pos}"),
            _ => title,
        },
        None => title,
    }
}

/// The words a book is called by, or a plain stand-in.
fn display_title(pub_: &Publication) -> String {
    if pub_.title.trim().is_empty() {
        "Untitled".to_owned()
    } else {
        pub_.title.trim().to_owned()
    }
}
/// Authors, series name, and year, in one muted line.
fn meta_line(pub_: &Publication) -> String {
    let mut parts: Vec<String> = Vec::new();
    if !pub_.authors.is_empty() {
        parts.push(pub_.authors.join(", "));
    }
    if let Some(series) = &pub_.series
        && !series.name.trim().is_empty()
    {
        parts.push(series.name.trim().to_owned());
    }
    let year = pub_.published.get(..4).unwrap_or_default();
    if year.len() == 4 && year.chars().all(|c| c.is_ascii_digit()) {
        parts.push(year.to_owned());
    }
    parts.join(" \u{00b7} ")
}

/// The format a download button offers, as a badge word.
fn badge_text(link: &Link) -> String {
    ext_of(link)
        .map(|ext| ext.to_uppercase())
        .unwrap_or_else(|| "Book".to_owned())
}

/// A section heading over groups.
fn heading(ui: &mut Ui, text: &str, t: &Tokens) {
    ui.add_space(4.0);
    ui.label(RichText::new(text).font(theme::medium(13.0)).color(t.muted));
    ui.add_space(8.0);
}

/// Small muted words.
fn small(text: &str, t: &Tokens) -> RichText {
    RichText::new(text).size(t.text_small).color(t.muted)
}

/// A display name, falling back to the address's last stretch.
fn label_or(title: &str, href: &str) -> String {
    if !title.trim().is_empty() {
        return title.trim().to_owned();
    }
    href.rsplit('/')
        .find(|part| !part.trim().is_empty())
        .map(|part| part.split('?').next().unwrap_or_default().to_owned())
        .filter(|part| !part.is_empty())
        .unwrap_or_else(|| "Open".to_owned())
}

/// At most `max` characters, with an ellipsis when cut.
fn cap(text: &str, max: usize) -> String {
    let flat: String = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if flat.chars().count() <= max {
        return flat;
    }
    let cut: String = flat.chars().take(max).collect();
    format!("{cut}…")
}
