//! Space in the frame: the page below the bar, its CSV saved through the
//! window's file dialog, and the keys a shot shows it by.

use super::*;
use crate::space::Source;
use mareader_engine::space::{CSV_NAME, Room};

impl MareaderApp {
    /// Space fills the window; no pane is drawn behind it.
    pub(super) fn space_page(&mut self, ui: &mut egui::Ui, ctx: &Context, out: &mut Commands) {
        self.ui.pane_rects.clear();
        self.ui.panes_area = None;
        self.ui.library_rect = None;
        let bar = Route::Space.bar();
        let pinned = self.settings().chrome.pinned(bar);
        let top = self.ui.titlebar.page_top(ctx, bar, pinned);
        let room = self.session.room();
        // The hub has no rail; only a room's rail insets the page.
        let docked = self.ui.sidebar.is_docked() && room != Room::Hub;
        let from = Source {
            lib: self.session.library_model(),
            room,
            look: &self.session.settings().study.highlights,
            docked,
        };
        // The page starts right of the docked rail.
        let inset = match docked {
            true => self
                .ui
                .sidebar
                .offset()
                .map(|o| (o + self.ui.sidebar.drawn_width()).max(0.0))
                .unwrap_or(0.0),
            false => 0.0,
        };
        let full = ui.max_rect();
        let space = &mut self.ui.space;
        match inset > 0.0 && inset < full.width() {
            true => {
                let rect =
                    egui::Rect::from_min_max(egui::pos2(full.left() + inset, full.top()), full.max);
                ui.scope_builder(egui::UiBuilder::new().max_rect(rect), |ui| {
                    space.show(ui, from, top, out)
                });
            }
            false => space.show(ui, from, top, out),
        }
        let stop = self.ui.space.to_stop(self.session.room());
        self.session.sync_space_stop(stop);
        if let Some(word) = self.ui.space.take_lookup() {
            let ticket = self.session.dict_look_up(&word);
            self.ui.space.set_lookup_ticket(ticket);
        }
        if let Some(words) = self.ui.space.take_delete_ai() {
            let ticket = self
                .session
                .dict_ask(mareader_dict::Query::ForgetWords { words });
            self.ui.space.set_delete_ticket(ticket);
        }
        if let Some(csv) = self.ui.space.take_pending_csv() {
            let name = (crate::space::EXPORT, CSV_NAME.to_owned());
            let bytes = csv.into_bytes();
            self.ui.files.save_as(ctx, name, ("CSV", "csv"), bytes);
        }
    }
}

/// Shot/test keys for route, Space room, and card/list view.
///
/// Seed demo content with `words=demo` and `marks=demo`.
pub(super) fn own_key(app: &mut MareaderApp, key: &str, value: &str) -> Option<Result<(), String>> {
    let route = match (key, value) {
        ("route", "space") => Route::Space,
        ("route", "library") => Route::Library,
        ("route", "dictionary") => Route::Dictionary,
        ("route", "reader") => Route::Reader,
        ("route", "opds") => Route::Opds,
        ("space_view", "cards" | "list") => {
            app.ui.space.cards = value == "cards";
            app.ui.space.notes_cards = Some(value == "cards");
            return Some(Ok(()));
        }
        ("space_rail", "open" | "closed") => {
            if value == "open" {
                app.ui.sidebar.open(None);
            } else {
                app.ui.sidebar.close();
            }
            return Some(Ok(()));
        }
        ("space_filter", "text") => {
            app.ui.space.filter.text = "the".into();
            app.ui.space.notes.text = "the".into();
            return Some(Ok(()));
        }
        ("space_filter", "nomatch") => {
            app.ui.space.filter.text = "zzzz".into();
            app.ui.space.notes.text = "zzzz".into();
            return Some(Ok(()));
        }
        ("space_filter", "level") => {
            app.ui.space.filter.levels = vec![3];
            return Some(Ok(()));
        }
        ("route", _) => {
            return Some(Err(
                "route: reader, library, dictionary, space or opds".into()
            ));
        }
        ("space_view", _) => return Some(Err("space_view: list or cards".into())),
        ("space", _) => {
            let Some(room) = Room::parse(value) else {
                return Some(Err("space: hub, words or notes".into()));
            };
            app.send(Command::ShowSpace(room));
            return Some(Ok(()));
        }
        _ => return None,
    };
    app.go(route);
    Some(Ok(()))
}
