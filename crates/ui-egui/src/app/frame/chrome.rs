use super::*;

use crate::library::add;

impl MareaderApp {
    pub(super) fn reader_overlay(
        &mut self,
        ui: &mut egui::Ui,
        ctx: &Context,
        route: Route,
        inset: f32,
        commands: &mut Commands,
    ) {
        let cache = self.session.library().cache.clone();
        self.ui.library.end_frame(ctx, cache.as_deref());
        self.glosses(ctx, commands);
        if route == Route::Reader {
            let mut stage = ctx.content_rect();
            stage.min.x += inset;
            stage.min.y += crate::theme::TITLE_BAR_H;
            // Leave room above the bottom page bar's resting band.
            stage.max.y -= crate::page_bar::BAR_H;
            let dictionary = self.settings().dictionary.clone();
            let whole = ctx.content_rect();
            let lift = self
                .toast_lift(ctx, whole)
                .max(crate::activity::stack::toast_lift(ctx, whole));
            let active = self.session.read_aloud().active();
            let toasts = self.ui.toasts.active_bed_for(
                ctx,
                ctx.content_rect(),
                lift,
                self.ui.read_aloud.island_anchor(active),
                self.ui.dict.window_cover(),
            );
            let now = ctx.input(|i| i.time);
            let player = self.ui.read_aloud.clearance_rect(active, now);
            let edge_parking = self.settings().workspace.edge_parking;
            if self.ui.dict.window(
                ctx,
                &mut self.session,
                (&dictionary, edge_parking),
                (stage, toasts, player),
                commands,
            ) {
                self.ui.read_aloud.yield_to_dictionary();
            }
        }
        self.lifted(ctx);
        self.drops_from_rail(ui, commands);
    }

    pub(super) fn bars(
        &mut self,
        ctx: &Context,
        route: Route,
        view: &PaneView,
        commands: &mut Commands,
    ) -> Backdrop {
        let backdrop = self.backdrop(ctx, view);
        ui_library::sheets::show(
            ctx,
            self.session.library(),
            self.ui.library.covers_mut(),
            &self.session.settings().opds,
            commands,
        );
        self.page_bars(ctx, &backdrop, commands);
        let top = self.ui.titlebar.band_bottom(ctx);
        let docs = self.ui.documents.as_view(self.session.documents());
        let found = found_in(self.session.search(), docs, &self.ui.find);
        self.ui.find.show(ctx, &self.ui.pane_rects, top, found);
        self.player(ctx, route, commands);
        self.drive_search(ctx);
        // Typing, or filtered by what was typed, the field stays in view.
        let searching = route == Route::Library
            && (self.session.library().searching() || ui_library::search::focused(ctx));
        let band = ctx
            .content_rect()
            .with_max_y(self.ui.titlebar.band_bottom(ctx));
        let tabbing = crate::focus::within(ctx, band);
        self.ui.titlebar.hold = self.ui.find.is_open() || searching || tabbing;
        let field = self
            .ui
            .dict
            .page_field()
            .filter(|_| route == Route::Dictionary);
        self.ui.titlebar.quiet = field;
        self.follow_focus(ctx, commands);
        self.ui.documents.end_frame(ctx, &mut self.session);
        backdrop
    }

    pub(super) fn show_titlebar(
        &mut self,
        ctx: &Context,
        route: Route,
        inset: f32,
        backdrop: &Backdrop,
        commands: &mut Commands,
    ) {
        let fullscreen = ctx.input(|i| i.viewport().fullscreen.unwrap_or(false));
        let presets = self.settings().all_presets();
        let user_presets = self.settings().user_presets.clone();
        let library_view = self.settings().library;
        let opds_name = self.opds_title();
        let (title, look, page) = match route {
            Route::Reader => {
                let active = self.active();
                let title = self.session.documents().title(active).unwrap_or("Mareader");
                let page = BarPage::Reader(self.reader_bar());
                (title, self.edit_look(active), page)
            }
            Route::Library => {
                let rect = self.ui.library_rect.unwrap_or_else(|| ctx.content_rect());
                let state = self.session.library();
                let here = add::Here::library(state.model(), state.at());
                let library = LibraryBar {
                    view: &library_view,
                    auto_columns: ui_library::view::page_columns(rect.width()),
                    recent_sessions: self.settings().workspace.recent_sessions,
                    trail: state.trail(),
                    renaming: state.renaming(),
                    search: state.field(),
                    here,
                    organizing: state.busy(),
                    paused: (state.organizer().paused())
                        .map(mareader_engine::library::Paused::short),
                };
                // On a shelf, the breadcrumb names the page.
                let title = if library.trail.is_empty() {
                    "Library"
                } else {
                    ""
                };
                (title, self.settings().appearance, BarPage::Library(library))
            }
            Route::Dictionary => (
                "Dictionary",
                self.settings().appearance,
                BarPage::Dictionary,
            ),
            Route::Space => {
                let room = self.session.room();
                let space = SpaceBar {
                    hub: room == mareader_engine::space::Room::Hub,
                    open: self.ui.sidebar.is_open() || self.ui.sidebar.is_docked(),
                    filtered: self.ui.space.rail_filtered(room),
                };
                (
                    self.space_title(),
                    self.settings().appearance,
                    BarPage::Space(space),
                )
            }
            Route::Opds => (
                opds_name.as_str(),
                self.settings().appearance,
                BarPage::Opds(self.opds_bar()),
            ),
        };
        self.ui
            .backdrops
            .attach(self.session.host().state_dir().as_deref());
        let load_pics =
            crate::titlebar::appearance_picker_open(ctx, self.settings().chrome.appearance_menu);
        let pics = self.ui.backdrops.menu(ctx, load_pics);
        let bar = BarContext {
            title,
            pinned: self.settings().chrome.pinned(route.bar()),
            platform: self.ui.platform,
            left_inset: inset,
            maximized: ctx.input(|i| i.viewport().maximized.unwrap_or(false)),
            fullscreen,
            // With no rail beside it, the bar hosts the lights.
            gutter: inset <= 0.0 && !fullscreen,
            appearance: &look,
            layout: &self.session.settings().layout,
            appearance_menu: self.settings().chrome.appearance_menu,
            presets: &presets,
            user_presets: &user_presets,
            gpu: self.ui.documents.gpu(),
            backdrop,
            pics: &pics,
            formats: self.open_formats(),
            transparent: self.settings().paper.blend
                && self.settings().paper.mode == mareader_settings::PaperMode::Transparent,
            can_go_back: self.session.can_go_back(),
            can_go_forward: self.session.can_go_forward(),
            page,
        };
        self.ui.titlebar.show(ctx, &bar, commands);
        if route == Route::Library {
            ui_library::search::suggestions(
                ctx,
                &mut self.session,
                self.ui.library.covers_mut(),
                commands,
            );
        }
    }

    pub(super) fn lights(
        &mut self,
        ctx: &Context,
        route: Route,
        inset: f32,
        commands: &mut Commands,
    ) {
        self.ui.lights = self.place_lights(ctx, route);
        // Shots and the preview simulate macOS; draw where the lights go.
        let simulated = self.ui.platform == Platform::Mac && !cfg!(target_os = "macos");
        let spots = if simulated {
            Some(LightSpots::STAND_IN)
        } else {
            self.ui.light_spots
        };
        if let Some(spots) = spots.filter(|_| self.ui.platform == Platform::Mac) {
            back_lights(ctx, self.ui.lights, spots, &theme::Tokens::get(ctx));
        }
        if simulated {
            stand_in_lights(ctx, self.ui.lights);
        }
        let mut stage = ctx.content_rect();
        stage.min.x += inset;
        // Runs and toasts rise over the page bar while it shows.
        let lift = match route {
            Route::Reader => self.toast_lift(ctx, stage),
            Route::Library | Route::Dictionary | Route::Space | Route::Opds => 0.0,
        };
        ctx.data_mut(|d| d.insert_temp(egui::Id::unique("toast-platform"), self.ui.platform));
        let active = self.session.read_aloud().active();
        // Toasts also rise over the AI stack, which they never cover.
        let over = lift.max(crate::activity::stack::toast_lift(ctx, stage));
        self.ui.toasts.show_with_player(
            ctx,
            stage,
            over,
            self.ui.read_aloud.island_anchor(active),
            self.ui.dict.window_cover(),
            commands,
        );
        // A paused run waits on the library page, off the pages read.
        let paused = route == Route::Library;
        // A run outlives the page that started it, so cards show on both.
        ui_library::runs::show(ctx, &mut self.session, (stage, lift), paused, commands);
    }

    pub(super) fn windows(&mut self, ctx: &Context, commands: &mut Commands) {
        let window = self.settings_scope();
        self.voices_shown(ctx);
        let settings = self.settings().clone();
        let voices = crate::settings_window::Voices {
            booth: &self.session.read_aloud().booth,
            shelf: &self.session.read_aloud().shelf,
            platform: self.ui.platform,
            sounds: self.session.sounds(),
            english: self.english_voice(),
        };
        self.ui
            .backdrops
            .attach(self.session.host().state_dir().as_deref());
        let load_pics = self.ui.settings_window.backdrop_picker_visible();
        let pics = self.ui.backdrops.menu(ctx, load_pics);
        self.ui.settings_window.show(
            ctx,
            &settings,
            &window,
            crate::settings_window::Services {
                ai: &self.ui.ai,
                dict: self.session.dict(),
                vocab: self.session.vocab(),
                voices: &voices,
                updates: self.session.updates(),
                platform: self.ui.platform,
                pics: &pics,
                formats: self.open_formats(),
                look: if self.route() == Route::Reader {
                    self.edit_look(self.active())
                } else {
                    self.settings().appearance
                },
            },
            commands,
        );
        if !self.ui.settings_window.is_open() {
            crate::update_modal::show(ctx, self.session.updates(), commands);
        }
        let panes = &self.ui.pane_rects;
        let area = self.ui.panes_area;
        self.ui
            .study_mode
            .choosing(ctx, &self.session, panes, area, commands);
        crate::shortcuts::show(ctx, self.ui.platform);
        crate::palette::show(ctx, &self.session, self.ui.platform, commands);
        crate::focus::paint(ctx);
        self.film_grain(ctx);
        self.backdrop_delete_confirmation(ctx, commands);
    }

    pub(super) fn finish(&mut self, ctx: &Context, outside: bool, commands: Commands) {
        // Extra mouse buttons fire on press, after the UI pass.
        if !egui::Popup::is_any_open(ctx) && !crate::image_viewer::is_open(ctx) {
            let (back, forward) = ctx.input(|i| {
                (
                    i.pointer.button_pressed(egui::PointerButton::Extra1),
                    i.pointer.button_pressed(egui::PointerButton::Extra2),
                )
            });
            let mut nav = Vec::new();
            if back {
                nav.push(Sent::Engine(Command::NavigateBack));
            } else if forward {
                nav.push(Sent::Engine(Command::NavigateForward));
            }
            if !nav.is_empty() {
                for command in nav {
                    self.apply(ctx, command);
                }
                ctx.request_repaint();
            }
        }
        // Applied after drawing, so the next frame must show the result.
        if !commands.is_empty() {
            ctx.request_repaint();
            let before = self.held();
            let before_look = self.look_snap(ctx);
            for command in commands {
                self.apply(ctx, command);
            }
            self.reconcile_looks(ctx);
            // A change owes a write; book the frame that carries it.
            if *self.settings() != *before.settings() {
                ctx.request_repaint_after(SAVE_EVERY + Duration::from_millis(50));
            }
            if self.leapt(&before) {
                if !outside && self.may_fade(ctx) {
                    self.ui.fade.start(ctx.input(|i| i.time), before_look);
                } else {
                    self.ui.fade.clear();
                }
            }
            // Start text changes now instead of idling through VSync.
            self.reconcile_texts();
            self.ui.documents.sync_text(&mut self.session);
        }
        // This frame drew with the old look; show the new one next frame.
        if self.restyle(ctx) {
            ctx.request_repaint();
        }
    }
}
