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
use mareader_engine::library::{Action as LibraryAction, Pick};
use mareader_engine::opds::Action as OpdsAction;
use mareader_engine::opds::fetch::feed_key;
use mareader_engine::opds::{Facet, Feed, Link, NavItem, Publication, entry_key, ext_of};
use mareader_library::BookId;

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
    /// Search is there whenever a catalog is open: its own search
    /// link answers when it offers one, else the walk here does.
    pub(super) fn opds_bar(&self) -> OpdsBar {
        let current = self.opds_current();
        let can_search = current.is_some();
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
        let mut below = col.top();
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
            let pub_key = self.session.opds_pub().map(str::to_owned);
            if feed.is_none()
                && !fetching
                && error.is_none()
                && !mareader_engine::opds::is_deep_search_url(url)
            {
                out.push(Sent::Engine(Command::Opds(OpdsAction::FetchFeed {
                    catalog: catalog.clone(),
                    url: url.clone(),
                })));
            }
            feed_header(
                ui,
                catalog,
                url,
                feed,
                pub_key.as_deref(),
                fetching,
                &t,
                out,
            );
            ui.add_space(10.0);
            hairline(ui, &t);
            ui.add_space(10.0);
            below = ui.cursor().min.y.min(col.bottom());
        });
        // One scroll container on the full-width layer, under the fixed
        // header: the column lives inside it, so the wheel works over
        // the empty margins and the bar sits at the window's edge.
        // (Anatomy and the extent trap: docs/guides/full-width-scroll.md.)
        if let Some((catalog, url)) = &current {
            let library = self.session.library();
            let model = self.session.library_model();
            let key = feed_key(catalog, url);
            let feed = library.opds.feed(&key);
            let error = library.opds.feed_error(&key).map(str::to_owned);
            let pub_key = self.session.opds_pub().map(str::to_owned);
            let scroll_rect = egui::Rect::from_min_max(
                pos2(full.left(), below),
                pos2(full.right(), (full.bottom() - MARGIN).max(below)),
            );
            let height = scroll_rect.height();
            let col = column(full, top);
            ui.scope_builder(
                UiBuilder::new()
                    .max_rect(scroll_rect)
                    .layout(Layout::top_down(Align::Min)),
                |ui| {
                    let body = ScrollArea::vertical()
                        .id_salt("opds-page")
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            let top = ui.cursor().min.y;
                            let rect = egui::Rect::from_min_max(
                                pos2(col.left(), top),
                                pos2(col.right(), top + height),
                            );
                            let mut colui = ui.new_child(
                                UiBuilder::new()
                                    .max_rect(rect)
                                    .layout(Layout::top_down(Align::Min)),
                            );
                            colui.set_width(colui.available_width());
                            contents(
                                &mut colui,
                                catalog,
                                url,
                                feed,
                                error.as_deref(),
                                library,
                                model,
                                pub_key.as_deref(),
                                &mut covers,
                                &t,
                                out,
                            );
                            // A manual child's extent is not in the
                            // parent's reckoning until it is advanced:
                            // without this the scroll sees no content.
                            let extent = colui.min_rect();
                            ui.advance_cursor_after_rect(extent);
                        });
                    shared::scroll_fades(ui, &body, t.paper);
                },
            );
        }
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
    library: &LibraryState,
    model: &mareader_library::Library,
    pub_key: Option<&str>,
    covers: &mut FeedCovers,
    t: &Tokens,
    out: &mut Commands,
) {
    if let Some(feed) = feed
        && let Some(want) = pub_key
        && let Some(pub_) = find_pub(feed, want)
    {
        detail(ui, pub_, catalog, library, model, covers, t, out);
        footer(ui, catalog, t, out);
        return;
    }
    let Some(feed) = feed else {
        match error {
            Some(why) => {
                error_row(ui, why, catalog, url, t, out);
                footer(ui, catalog, t, out);
            }
            // Still fetching (or not yet asked): the mark takes the body.
            None => shared::loading_mark::waiting(ui, t.muted),
        }
        return;
    };
    facets(ui, feed, url, out);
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
    ui.add_space(18.0);
    hairline(ui, t);
    ui.add_space(10.0);
    ui.label(small(&catalog.url, t));
    ui.add_space(6.0);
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

/// A hairline rule across the column.
fn hairline(ui: &mut Ui, t: &Tokens) {
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 1.0), Sense::hover());
    ui.painter().rect_filled(rect, 0.0, t.line);
}

/// The fixed head: feed title and words, pagination grouped at the right.
#[allow(clippy::too_many_arguments)]
fn feed_header(
    ui: &mut Ui,
    catalog: &Catalog,
    here: &str,
    feed: Option<&Feed>,
    pub_key: Option<&str>,
    fetching: bool,
    t: &Tokens,
    out: &mut Commands,
) {
    if let Some(pub_) = feed.and_then(|feed| pub_key.and_then(|key| find_pub(feed, key))) {
        ui.label(
            RichText::new(display_title(pub_))
                .font(theme::medium(22.0))
                .color(t.ink),
        );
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
    let updating = fetching && feed.is_some();
    let avail = ui.available_width();
    if avail < 540.0 {
        ui.label(RichText::new(&title).font(theme::medium(22.0)).color(t.ink));
        ui.horizontal(|ui| {
            ui.label(small(&subtitle, t));
            if updating {
                shared::loading_mark::slot(ui, 14.0, t.muted);
            }
        });
        if let Some(feed) = feed {
            ui.horizontal(|ui| {
                let parts = pager_steps(feed, here);
                let gap = ui.available_width() - pager_width(ui, parts, feed.page, t);
                ui.add_space(gap.max(0.0));
                pager(ui, feed, here, t, out);
            });
        }
        return;
    }
    ui.horizontal(|ui| {
        ui.vertical(|ui| {
            ui.set_width((avail * 0.64).max(160.0));
            ui.label(RichText::new(&title).font(theme::medium(22.0)).color(t.ink));
            ui.horizontal(|ui| {
                ui.label(small(&subtitle, t));
                if updating {
                    shared::loading_mark::slot(ui, 14.0, t.muted);
                }
            });
        });
        if let Some(feed) = feed {
            let parts = pager_steps(feed, here);
            let gap = ui.available_width() - pager_width(ui, parts, feed.page, t);
            ui.add_space(gap.max(0.0));
            pager(ui, feed, here, t, out);
        }
    });
}

/// How many pager steps a feed can honestly offer at `here`.
fn pager_steps(feed: &Feed, here: &str) -> usize {
    [
        feed.first_href(here).is_some(),
        feed.prev_href(here).is_some(),
        feed.next_href().is_some(),
        feed.last_href(here).is_some(),
    ]
    .into_iter()
    .filter(|on| *on)
    .count()
}

/// How wide the pager stands, so the head can pin it to the right edge.
fn pager_width(ui: &Ui, steps: usize, page: u32, t: &Tokens) -> f32 {
    let mut items = steps;
    let mut width = steps as f32 * 28.0;
    if page > 0 {
        items += 3;
        let words = format!("Page {page}");
        let font = egui::FontId::proportional(t.text_small);
        let tw = ui
            .ctx()
            .fonts_mut(|fonts| fonts.layout_no_wrap(words, font, t.muted).size().x);
        width += tw + 8.0;
    }
    if items > 1 {
        width += 4.0 * (items - 1) as f32;
    }
    width
}

/// First, previous, page number, next, and last: the way through a feed.
fn pager(ui: &mut Ui, feed: &Feed, here: &str, t: &Tokens, out: &mut Commands) {
    let first = feed.first_href(here);
    let prev = feed.prev_href(here);
    let next = feed.next_href();
    let last = feed.last_href(here);
    if pager_steps(feed, here) == 0 && feed.page == 0 {
        return;
    }
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        pager_back(ui, first.as_deref(), prev.as_deref(), t, out);
        pager_label(ui, feed, t);
        pager_forth(ui, next.as_deref(), last.as_deref(), t, out);
    });
}

/// The way back: first page, then the page before.
fn pager_back(
    ui: &mut Ui,
    first: Option<&str>,
    prev: Option<&str>,
    t: &Tokens,
    out: &mut Commands,
) {
    if let Some(href) = first {
        pager_step(ui, Icon::SkipBack, "First page", href, t, out);
    }
    if let Some(href) = prev {
        pager_step(ui, Icon::ChevronLeft, "Previous page", href, t, out);
    }
}

/// The way onward: the next page, then the last.
fn pager_forth(
    ui: &mut Ui,
    next: Option<&str>,
    last: Option<&str>,
    t: &Tokens,
    out: &mut Commands,
) {
    if let Some(href) = next {
        pager_step(ui, Icon::ChevronRight, "Next page", href, t, out);
    }
    if let Some(href) = last {
        pager_step(ui, Icon::SkipForward, "Last page", href, t, out);
    }
}

/// The page number between the ways back and onward.
fn pager_label(ui: &mut Ui, feed: &Feed, t: &Tokens) {
    if feed.page > 0 {
        ui.add_space(4.0);
        ui.label(small(&format!("Page {}", feed.page), t));
        ui.add_space(4.0);
    }
}

/// One step of the pager; it stands only when its way exists.
fn pager_step(ui: &mut Ui, icon: Icon, tip: &str, href: &str, t: &Tokens, out: &mut Commands) {
    let step = Button::new(icon.image(ui, 15.0).tint(t.ink))
        .corner_radius(CornerRadius::same(14))
        .min_size(vec2(28.0, 28.0));
    let step = ui
        .add(step)
        .on_hover_text(tip)
        .on_hover_cursor(egui::CursorIcon::PointingHand);
    if step.clicked() {
        out.push(Sent::Engine(Command::Opds(OpdsAction::OpenUrl {
            url: href.to_owned(),
        })));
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

/// The feed's facet groups as filter dropdowns across one row.
fn facets(ui: &mut Ui, feed: &Feed, url: &str, out: &mut Commands) {
    let has_facets = feed.facets.iter().any(|facet| !facet.links.is_empty());
    if !has_facets {
        return;
    }
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 8.0;
        for facet in &feed.facets {
            if !facet.links.is_empty() {
                facet_menu(ui, facet, url, out);
            }
        }
    });
    ui.add_space(12.0);
}

/// One facet dropdown: the current choice on its face; picking
/// another value opens that link's feed address.
fn facet_menu(ui: &mut Ui, facet: &Facet, url: &str, out: &mut Commands) {
    let here = facet
        .active
        .filter(|at| *at < facet.links.len())
        .or_else(|| facet.links.iter().position(|link| link.href == url));
    let mut chosen = here.unwrap_or(0);
    let items = facet_items(ui, facet, url);
    let face = format!(
        "{}: {}",
        facet.title,
        items.get(chosen).map_or("", |(_, label)| label.as_str())
    );
    let row = shared::select(
        ui,
        Id::unique(("opds-facet", facet.title.as_str())),
        face,
        170.0,
        &mut chosen,
        &items,
    );
    if row.changed()
        && let Some(link) = facet.links.get(chosen)
    {
        out.push(Sent::Engine(Command::Opds(OpdsAction::OpenUrl {
            url: link.href.clone(),
        })));
    }
}

/// The facet's choices, built once per feed address and shared by
/// every frame after: a shelf would rebuild 163 labels per pass.
fn facet_items(ui: &mut Ui, facet: &Facet, url: &str) -> std::sync::Arc<Vec<(usize, String)>> {
    let key = Id::unique(("opds-facet-items", url, facet.title.as_str()));
    let cached: Option<std::sync::Arc<Vec<(usize, String)>>> = ui.data(|d| d.get_temp(key));
    match cached {
        Some(items) if items.len() == facet.links.len() => items,
        _ => {
            let items: std::sync::Arc<Vec<(usize, String)>> = std::sync::Arc::new(
                facet
                    .links
                    .iter()
                    .enumerate()
                    .map(|(at, link)| (at, link_label(link)))
                    .collect(),
            );
            ui.data_mut(|d| d.insert_temp(key, items.clone()));
            items
        }
    }
}

/// A link's display words: its title, else its address.
fn link_label(link: &Link) -> String {
    if link.title.trim().is_empty() {
        link.href.clone()
    } else {
        link.title.clone()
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
    for (row_at, chunk) in items.chunks(cols).enumerate() {
        ui.horizontal(|ui| {
            for (cell_at, item) in chunk.iter().enumerate() {
                nav_card(
                    ui,
                    item,
                    card_w,
                    library,
                    covers,
                    t,
                    row_at * cols + cell_at,
                    out,
                );
                ui.add_space(12.0);
            }
        });
        ui.add_space(12.0);
    }
}

/// One navigation card: cover, title, summary, and the way in.
#[allow(clippy::too_many_arguments)]
fn nav_card(
    ui: &mut Ui,
    item: &NavItem,
    width: f32,
    library: &LibraryState,
    covers: &mut FeedCovers,
    t: &Tokens,
    at: usize,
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
            ui.set_min_height(98.0);
            ui.horizontal_top(|ui| {
                if cover_art(ui, covers, library, item.cover.as_deref(), "", 44.0, t) {
                    ui.add_space(10.0);
                }
                ui.vertical(|ui| {
                    let text_w = (inner_w - 92.0).max(40.0);
                    ui.set_width(text_w);
                    let ink = if off_shelf(item) { t.muted } else { t.ink };
                    ui.add(clamped_label(&title, theme::medium(14.0), ink, 2, text_w));
                    if !item.summary.trim().is_empty() {
                        let words = downloads_line(&item.summary)
                            .unwrap_or_else(|| item.summary.trim().to_owned());
                        ui.add(clamped_label(
                            &words,
                            egui::FontId::proportional(t.text_small),
                            t.muted,
                            2,
                            text_w,
                        ));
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
        Id::unique(("opds-nav", item.href.clone(), at)),
        Sense::click(),
    );
    // Labels sit on the card and take egui's hover; the pointer over
    // the card still hovers the card, unless a popup lies over it.
    if shared::hovering(ui, rect) {
        ui.painter()
            .rect_filled(rect, t.radius_lg, t.accent_soft.gamma_multiply(0.45));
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
    for (row_at, chunk) in pubs.chunks(cols).enumerate() {
        ui.horizontal(|ui| {
            for (cell_at, pub_) in chunk.iter().enumerate() {
                pub_cell(
                    ui,
                    pub_,
                    cell_w,
                    library,
                    covers,
                    t,
                    row_at * cols + cell_at,
                    out,
                );
                ui.add_space(14.0);
            }
        });
        ui.add_space(14.0);
    }
}

/// One cover cell: art or its blank, title, and authors.
#[allow(clippy::too_many_arguments)]
fn pub_cell(
    ui: &mut Ui,
    pub_: &Publication,
    width: f32,
    library: &LibraryState,
    covers: &mut FeedCovers,
    t: &Tokens,
    at: usize,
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
                ui.set_min_height(inner_w * 1.45 + 96.0);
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
                ui.add(clamped_label(
                    &title,
                    theme::medium(13.5),
                    t.ink,
                    2,
                    inner_w,
                ));
                let meta = meta_line(pub_);
                if !meta.is_empty() {
                    ui.add(clamped_label(
                        &meta,
                        egui::FontId::proportional(t.text_small),
                        t.muted,
                        1,
                        inner_w,
                    ));
                }
            });
        });
    let rect = frame.response.rect;
    let r = ui.interact(
        rect,
        Id::unique(("opds-pub", key.clone(), at)),
        Sense::click(),
    );
    if shared::hovering(ui, rect) {
        ui.painter()
            .rect_filled(rect, t.radius_lg, t.accent_soft.gamma_multiply(0.45));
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
#[allow(clippy::too_many_arguments)]
fn detail(
    ui: &mut Ui,
    pub_: &Publication,
    catalog: &Catalog,
    library: &LibraryState,
    model: &mareader_library::Library,
    covers: &mut FeedCovers,
    t: &Tokens,
    out: &mut Commands,
) {
    let key = entry_key(pub_);
    let taken = library.opds.taken(&catalog.id, &key, &pub_.updated);
    let taking = library.opds.taking(&catalog.id, &key);
    let landing = library.opds.landing(&catalog.id, &key);
    let percent = library.opds.download_percent(&catalog.id, &key);
    let placed = library
        .opds
        .placed_book(&catalog.id, &key)
        .or_else(|| held_book(model, pub_));
    let formats = pub_.formats();
    let back = Button::new(Icon::ChevronLeft.image(ui, 16.0).tint(t.muted))
        .corner_radius(CornerRadius::same(15))
        .min_size(vec2(30.0, 30.0));
    let back = ui
        .add(back)
        .on_hover_text("Back to shelves")
        .on_hover_cursor(egui::CursorIcon::PointingHand);
    if back.clicked() {
        out.push(Sent::Engine(Command::NavigateBack));
    }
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
            if !pub_.subtitle.trim().is_empty() {
                ui.label(small(pub_.subtitle.trim(), t));
            }
            let meta = meta_line(pub_);
            let lang = pub_.language.trim();
            if !meta.is_empty() || !lang.is_empty() {
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    if !meta.is_empty() {
                        ui.label(RichText::new(&meta).font(theme::medium(14.0)).color(t.ink));
                    }
                    if !lang.is_empty() {
                        ui.add_space(6.0);
                        lang_pill(ui, lang, t);
                    }
                });
            }
            let mut facts: Vec<String> = Vec::new();
            if !pub_.published.trim().is_empty() {
                facts.push(pub_.published.trim().to_owned());
            }
            if !pub_.publisher.trim().is_empty() {
                facts.push(pub_.publisher.trim().to_owned());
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
                let (body, tail) = split_trailing_facts(pub_.summary.trim());
                let job = egui::text::LayoutJob::simple(
                    body.to_owned(),
                    egui::FontId::proportional(t.text),
                    t.ink,
                    ui.available_width(),
                );
                ui.add(Label::new(job).selectable(false));
                if let Some(tail) = tail {
                    ui.add_space(6.0);
                    ui.label(small(&tail, t));
                }
            }
            ui.add_space(16.0);
            ui.horizontal(|ui| {
                download_row(
                    ui, pub_, &formats, taken, taking, landing, percent, placed, catalog, t, out,
                );
                if let Some(link) = pub_.catalog_link() {
                    ui.add_space(10.0);
                    let href = link.href.clone();
                    if secondary(ui, "Other editions", t).clicked() {
                        out.push(Sent::Engine(Command::Opds(OpdsAction::OpenUrl {
                            url: href,
                        })));
                    }
                }
            });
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
    landing: bool,
    percent: Option<u32>,
    placed: Option<BookId>,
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
            if let Some(book) = placed {
                placed_row(ui, pub_, book, t, out);
            } else {
                ui.add_enabled(
                    false,
                    Button::new(RichText::new("In library").color(t.muted))
                        .corner_radius(t.radius)
                        .min_size(vec2(120.0, 34.0)),
                );
            }
        }
        (_, true) => {
            // One control: the pill, its cross tight beside it. The
            // pill fills with the bytes (to ninety percent) and holds
            // there while the book is saved in; a size never reported
            // shimmers instead of claiming a number. The cross stops
            // the stream; landing has nothing left to stop.
            let stage = if landing { "Saving" } else { "Downloading" };
            ui.horizontal(|ui| {
                download_pill(ui, stage, percent, t);
                if !landing {
                    ui.add_space(8.0);
                    if cancel_cross(ui, t).clicked() {
                        out.push(Sent::Engine(Command::Opds(OpdsAction::CancelDownload {
                            id: catalog.id.clone(),
                            key: entry_key(pub_),
                        })));
                    }
                }
            });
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
                    let widest = formats
                        .iter()
                        .map(|link| format_label(link).chars().count())
                        .max()
                        .unwrap_or(0) as f32;
                    let menu_w = (widest * 7.0 + 64.0).clamp(220.0, 360.0);
                    let popup = egui::Popup::from_toggle_button_response(&more)
                        .id(menu)
                        .sense(shared::POPUP_SENSE)
                        .close_behavior(egui::PopupCloseBehavior::CloseOnClick)
                        .align(egui::RectAlign::BOTTOM_START)
                        .gap(6.0)
                        .width(menu_w);
                    shared::popup::show(popup, |ui| {
                        shared::menu_style(ui, menu_w);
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

/// Height of the download pill and its cross, matching the row's
/// buttons, so the pair reads as one control on one midline.
const PILL_H: f32 = 30.0;
/// Breathing room inside each end of the pill.
const PILL_PAD: f32 = 12.0;
/// Gap between the stage word and its percent.
const PILL_GAP: f32 = 8.0;

/// The download pill: plain words over a fill clipped to the pill's
/// own curve, so the advancing edge stays a straight line. The
/// percent keeps a fixed slot (its widest form), so the pill never
/// changes width as digits tick; a size never reported shimmers.
fn download_pill(ui: &mut Ui, stage: &str, percent: Option<u32>, t: &Tokens) {
    let painter = ui.painter().clone();
    let visuals = ui.visuals().clone();
    let font = egui::FontId::proportional(t.text);
    let ink = visuals.text_color();
    let wide = |text: &str| {
        painter
            .layout_no_wrap(text.to_owned(), font.clone(), ink)
            .size()
            .x
    };
    let stage_w = wide(stage);
    let slot_w = wide("100%");
    let pct = percent.map(|p| format!("{p}%"));
    let pct_w = pct.as_ref().map_or(0.0, |text| wide(text));
    let width = PILL_PAD * 2.0 + stage_w + PILL_GAP + slot_w;
    let (rect, _resp) = ui.allocate_exact_size(vec2(width, PILL_H), Sense::hover());
    let round = CornerRadius::same((PILL_H / 2.0) as u8);
    painter.rect_filled(rect, round, visuals.widgets.inactive.bg_fill);
    painter.rect(
        rect,
        round,
        egui::Color32::TRANSPARENT,
        visuals.widgets.inactive.bg_stroke,
        egui::StrokeKind::Inside,
    );
    let accent = visuals.selection.bg_fill;
    let fill = |ui: &Ui, x0: f32, x1: f32, color: egui::Color32| {
        let pts = pill_slab(rect, x0, x1);
        if pts.len() >= 3 {
            ui.painter().add(egui::epaint::PathShape::convex_polygon(
                pts,
                color,
                Stroke::NONE,
            ));
        }
    };
    match percent {
        Some(p) => {
            let edge = rect.left() + rect.width() * (p as f32 / 100.0).clamp(0.0, 1.0);
            fill(ui, rect.left(), edge, accent);
        }
        None => {
            // The band asks for the next refresh; chunks never gate it.
            let ctx = ui.ctx();
            let phase = if crate::motion::enabled(ctx) {
                crate::motion::frame_after(ctx);
                (ctx.input(|i| i.time) as f32 / 1.8).fract()
            } else {
                0.5
            };
            let band = rect.width() * 0.45;
            let start = rect.left() - band + phase * (rect.width() + band);
            let alphas = [30u8, 58, 86, 58, 30];
            for (i, a) in alphas.iter().enumerate() {
                let x0 = start + band * i as f32 / 5.0;
                let x1 = start + band * (i + 1) as f32 / 5.0;
                let shade =
                    egui::Color32::from_rgba_unmultiplied(accent.r(), accent.g(), accent.b(), *a);
                fill(ui, x0, x1, shade);
            }
        }
    }
    let mut words = ui.new_child(
        UiBuilder::new()
            .max_rect(rect)
            .layout(Layout::left_to_right(Align::Center)),
    );
    words.add_space(PILL_PAD);
    words.add(Label::new(stage).selectable(false));
    if let Some(pct) = &pct {
        let rest = rect.right() - PILL_PAD - pct_w - (rect.left() + PILL_PAD + stage_w);
        words.add_space(rest.max(PILL_GAP));
        words.add(Label::new(pct).selectable(false));
    }
}

/// The pill's outline sliced between two verticals: the left side
/// follows the pill's curve, the right side stays a straight line.
fn pill_slab(rect: egui::Rect, x0: f32, x1: f32) -> Vec<egui::Pos2> {
    let r = rect.height() / 2.0;
    let (l, t, rr, b) = (rect.left(), rect.top(), rect.right(), rect.bottom());
    let mut pts: Vec<egui::Pos2> = Vec::with_capacity(28);
    let arc = |cx: f32, cy: f32, from: f32, pts: &mut Vec<egui::Pos2>| {
        for i in 0..=6 {
            let a = (from + i as f32 * 15.0).to_radians();
            pts.push(pos2(cx + r * a.cos(), cy + r * a.sin()));
        }
    };
    arc(l + r, t + r, 180.0, &mut pts);
    arc(rr - r, t + r, 270.0, &mut pts);
    arc(rr - r, b - r, 0.0, &mut pts);
    arc(l + r, b - r, 90.0, &mut pts);
    fn clip(pts: Vec<egui::Pos2>, edge: f32, keep_before: bool) -> Vec<egui::Pos2> {
        let inside = |p: egui::Pos2| {
            if keep_before {
                p.x <= edge
            } else {
                p.x >= edge
            }
        };
        let cross = |a: egui::Pos2, b: egui::Pos2| {
            let f = if (b.x - a.x).abs() < f32::EPSILON {
                0.0
            } else {
                (edge - a.x) / (b.x - a.x)
            };
            pos2(edge, a.y + f * (b.y - a.y))
        };
        let mut out = Vec::with_capacity(pts.len() + 2);
        for i in 0..pts.len() {
            let cur = pts[i];
            let prev = pts[(i + pts.len() - 1) % pts.len()];
            match (inside(prev), inside(cur)) {
                (true, true) => out.push(cur),
                (true, false) => out.push(cross(prev, cur)),
                (false, true) => {
                    out.push(cross(prev, cur));
                    out.push(cur);
                }
                (false, false) => {}
            }
        }
        out
    }
    clip(clip(pts, x0, false), x1, true)
}

/// The pill's cross: a quiet glyph in a circle that tints on hover,
/// dead-center beside the pill, with tooltip and hand cursor.
fn cancel_cross(ui: &mut Ui, t: &Tokens) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(vec2(PILL_H, PILL_H), Sense::click());
    let center = rect.center();
    if resp.is_pointer_button_down_on() {
        ui.painter()
            .circle_filled(center, PILL_H / 2.0 - 1.0, t.pressed);
    } else if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        ui.painter()
            .circle_filled(center, PILL_H / 2.0 - 1.0, t.hover);
    }
    Icon::Close.image(ui, t.icon).tint(t.muted).paint_at(
        ui,
        egui::Rect::from_center_size(center, vec2(t.icon, t.icon)),
    );
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, "Cancel download"));
    resp.on_hover_text("Cancel download")
}

/// The taken state: get to the book we already hold.
fn placed_row(ui: &mut Ui, pub_: &Publication, book: BookId, t: &Tokens, out: &mut Commands) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        let ink = theme::ink_on(t.accent);
        let round = t.radius.round() as u8;
        let head = Button::new(RichText::new("Show in library").color(ink))
            .fill(t.accent)
            .corner_radius(CornerRadius {
                nw: round,
                sw: round,
                ne: 0,
                se: 0,
            })
            .min_size(vec2(112.0, 30.0));
        let head = ui.add(head).on_hover_cursor(egui::CursorIcon::PointingHand);
        if head.clicked() {
            reveal_book(out, book);
        }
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
        let menu = Id::unique(("opds-placed", entry_key(pub_)));
        let popup = egui::Popup::from_toggle_button_response(&more)
            .id(menu)
            .sense(shared::POPUP_SENSE)
            .close_behavior(egui::PopupCloseBehavior::CloseOnClick)
            .align(egui::RectAlign::BOTTOM_START)
            .gap(6.0)
            .width(210.0);
        shared::popup::show(popup, |ui| {
            shared::menu_style(ui, 210.0);
            if shared::menu_row(ui, Icon::Book, "Open book", None, false).clicked() {
                out.push(Sent::Engine(Command::OpenBook(book)));
            }
            if shared::menu_row(ui, Icon::Library, "Show in library", None, false).clicked() {
                reveal_book(out, book);
            }
            shared::close_on_key(ui);
        });
    });
}

/// Goes to the library and rings the held book, as a duplicate import would.
fn reveal_book(out: &mut Commands, book: BookId) {
    out.push(Sent::Engine(Command::ShowRoute(Route::Library)));
    out.push(Sent::Engine(Command::Library(LibraryAction::Reveal(
        Pick::Book(book),
    ))));
}

/// The held copy of a feed entry, found by identifier or title and author.
fn held_book(model: &mareader_library::Library, pub_: &Publication) -> Option<BookId> {
    let ident = pub_.identifier.trim();
    let title = display_title(pub_);
    let author = pub_.authors.first().map(|a| a.trim()).unwrap_or_default();
    model.books().find_map(|book| {
        let by_id = !ident.is_empty()
            && book
                .catalog_metadata()
                .identifier
                .as_deref()
                .is_some_and(|held| held.trim() == ident);
        let by_title = book.title.value.trim() == title
            && (author.is_empty()
                || book
                    .author
                    .value
                    .as_deref()
                    .is_some_and(|held| held.contains(author)));
        (by_id || by_title).then_some(book.id)
    })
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

/// Feed summaries sometimes tuck catalog facts at the end; part them off.
fn split_trailing_facts(summary: &str) -> (&str, Option<String>) {
    const KEYS: [&str; 7] = [
        "Subtitle:",
        "Published:",
        "Language:",
        "Author:",
        "Publisher:",
        "Credits:",
        "Subject:",
    ];
    let mut cut: Option<usize> = None;
    for key in KEYS {
        for (at, _) in summary.match_indices(key) {
            let head = &summary[..at];
            if at == 0 || head.ends_with(". ") || head.ends_with(": ") {
                cut = Some(cut.map_or(at, |best| best.min(at)));
            }
        }
    }
    match cut {
        Some(at) if at > 0 => (
            summary[..at].trim_end(),
            Some(summary[at..].trim().to_owned()),
        ),
        _ => (summary, None),
    }
}

/// A download count with its thousands grouped, when the words are only that.
fn downloads_line(summary: &str) -> Option<String> {
    let words = summary.trim();
    let rest = words
        .strip_suffix(" downloads")
        .or_else(|| words.strip_suffix(" download"))?;
    let digits: String = rest.chars().filter(|c| c.is_ascii_digit()).collect();
    if digits.is_empty() || digits.len() != rest.replace(',', "").len() {
        return None;
    }
    let mut grouped = String::new();
    for (i, ch) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            grouped.push(',');
        }
        grouped.push(ch);
    }
    Some(format!("{grouped} downloads"))
}

/// Social and help entries ride along in feeds; they sit quieter in the grid.
fn off_shelf(item: &NavItem) -> bool {
    let href = item.href.to_ascii_lowercase();
    let at = href.split('/').nth(2).unwrap_or_default();
    const HOSTS: [&str; 10] = [
        "facebook",
        "twitter",
        "instagram",
        "youtube",
        "tiktok",
        "discord",
        "reddit",
        "patreon",
        "ko-fi",
        "x.com",
    ];
    if HOSTS.iter().any(|mark| at.contains(*mark)) {
        return true;
    }
    let title = item.title.to_ascii_lowercase();
    title.contains("documentation") || title.contains("community")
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

/// A label that stops after `rows`, ending in an ellipsis.
fn clamped_label(
    text: &str,
    font: egui::FontId,
    color: egui::Color32,
    rows: usize,
    width: f32,
) -> Label {
    let mut job = egui::text::LayoutJob::simple_singleline(text.to_owned(), font, color);
    job.wrap = egui::text::TextWrapping {
        max_width: width.max(8.0),
        max_rows: rows,
        // Words wrap whole: a title breaks between words, never inside
        // one; the clamp's ellipsis still ends what does not fit.
        break_anywhere: false,
        overflow_character: Some('\u{2026}'),
    };
    Label::new(job).selectable(false)
}

/// A quiet language badge: short words on a soft ground.
fn lang_pill(ui: &mut Ui, lang: &str, t: &Tokens) {
    let word = lang.to_ascii_uppercase();
    let width = (word.len() as f32 * 7.0 + 10.0).clamp(24.0, 48.0);
    let (rect, _) = ui.allocate_exact_size(vec2(width, 16.0), Sense::hover());
    ui.painter()
        .rect_filled(rect, CornerRadius::same(8), t.accent_soft);
    ui.painter().text(
        rect.center(),
        egui::Align2::CENTER_CENTER,
        &word,
        egui::FontId::proportional(10.0),
        t.accent,
    );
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

#[cfg(test)]
mod pill_slab_tests {
    use super::pill_slab;

    fn area(pts: &[egui::Pos2]) -> f32 {
        let mut sum = 0.0;
        for i in 0..pts.len() {
            let a = pts[i];
            let b = pts[(i + 1) % pts.len()];
            sum += a.x * b.y - b.x * a.y;
        }
        (sum / 2.0).abs()
    }

    #[test]
    fn slab_is_the_pill_sliced_between_two_verticals() {
        let rect = egui::Rect::from_min_size(egui::pos2(10.0, 20.0), egui::vec2(200.0, 30.0));
        let full = pill_slab(rect, rect.left(), rect.right());
        // A stadium: rectangle minus the four corners' missing bits.
        let want = rect.width() * rect.height() - (4.0 - std::f32::consts::PI) * 15.0 * 15.0;
        assert!(
            (area(&full) - want).abs() < want * 0.03,
            "full slab {} vs stadium {}",
            area(&full),
            want
        );
        let half = pill_slab(rect, rect.left(), rect.left() + 90.0);
        assert!(half.len() >= 3, "a slice still points");
        assert!(
            half.iter()
                .all(|p| (rect.left() - 0.01..=rect.left() + 90.01).contains(&p.x)),
            "every point inside the slice: {half:?}"
        );
        assert!(
            area(&half) > 0.35 * want && area(&half) < 0.6 * want,
            "half slice {} of {}",
            area(&half),
            want
        );
    }
}
