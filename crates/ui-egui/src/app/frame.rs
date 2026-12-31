use super::appearance::{back_lights, stand_in_lights};
use super::navigation::found_in;
use super::*;
use mareader_session::Anchor;

mod chrome;
mod input;
mod pages;

impl eframe::App for MareaderApp {
    fn raw_input_hook(&mut self, _ctx: &Context, raw_input: &mut egui::RawInput) {
        if let Some(control) = &mut self.ui.control {
            control.inject_raw_input(raw_input);
        }
    }

    /// The remembered paper from the very first frame, never a dark flash.
    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        let target = self.target_tokens();
        let paper = self.ui.fade.tokens(&target).paper;
        paper.to_normalized_gamma_f32()
    }

    fn logic(&mut self, ctx: &Context, _frame: &mut eframe::Frame) {
        if self.ui.fonts == FontState::Missing {
            theme::install_fonts(ctx);
            egui_extras::install_image_loaders(ctx);
            // Zoom keys zoom the document, not the interface.
            ctx.options_mut(|o| o.zoom_with_keyboard = false);
            // Nothing zooms the interface now: a size saved before goes.
            ctx.set_zoom_factor(1.0);
            self.ui.fonts = FontState::Installed;
            self.ui.wake.bind(ctx);
        }
        self.restyle(ctx);
        self.backdrop_ui(ctx);
        crate::surface::install(ctx, &self.settings().layout, &self.look(self.active()));
    }

    fn ui(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        crate::surface::ui_root(ui);
        if !self.prepare(ui, &ctx, frame) {
            return;
        }
        crate::shared::dismiss_custom_color_popup(&ctx);
        let appearance = egui::Id::unique(crate::titlebar::APPEARANCE_POPOVER);
        if !egui::Popup::is_id_open(&ctx, appearance) {
            crate::shared::reset_custom_color_popups(&ctx, appearance);
        }
        crate::modal::set_glass_backdrop(&ctx, self.settings().chrome.modal_blur);
        let (mut commands, route, outside) = self.commands(&ctx);
        self.poll_control(&ctx);
        let drop_target = self.escape(&ctx, route, &mut commands);
        let (inset, overlay) = self.rail(ui, &ctx, route, &mut commands);
        let view = self.pages(ui, &ctx, route, drop_target, &mut commands);
        let docked_inset = if overlay { 0.0 } else { inset };
        self.reader_overlay(ui, &ctx, route, docked_inset, &mut commands);
        let backdrop = self.bars(&ctx, route, &view, &mut commands);
        self.show_titlebar(&ctx, route, inset, &backdrop, &mut commands);
        if self.ui.find.is_open() && egui::Popup::is_any_open(&ctx) {
            self.ui.find.close();
            ctx.request_repaint();
        }
        self.lights(&ctx, route, inset, &mut commands);
        self.windows(&ctx, &mut commands);
        // A field that shut with its list cannot hold the keys afterwards.
        crate::side_list::release_unseen(&ctx);
        crate::z_order::enforce(&ctx);
        // A floating surface that stopped painting fades where it stood.
        crate::shared::ghost::sweep(&ctx);
        self.finish(&ctx, outside, commands);
    }

    /// Writes happen on eframe's persist thread, and only when changed.
    #[cfg(target_arch = "wasm32")]
    fn auto_save_interval(&self) -> Duration {
        SAVE_EVERY
    }

    /// The engine saves itself; a page keeps the two files it hands over.
    fn save(&mut self, _storage: &mut crate::import::Store<'_>) {
        self.session.flush();
        crate::import::keep(self);
    }

    /// Writes what is owed before the window goes.
    fn on_exit(&mut self) {
        self.flush();
    }
}

impl MareaderApp {
    /// Advances engine background jobs and drains their events.
    pub(super) fn tick_session(&mut self, ctx: &Context) {
        self.session.set_area(Self::area(ctx));
        let tick = self.session.tick(ctx.input(|i| i.time));
        if tick.repaint {
            ctx.request_repaint();
        }
        if let Some(wait) = tick.wait {
            ctx.request_repaint_after(Duration::from_secs_f64(wait));
        }
        self.drain(ctx);
    }

    /// Writes the engine's files when due, and books the frame that pays.
    fn keep(&mut self, ctx: &Context, now: f64) {
        // A launch that writes somewhere needs to know what was read.
        let saving = self.session.persists() || crate::import::keeps();
        let last = if saving { self.last_document() } else { None };
        let anchors = if saving {
            self.live_pane_anchors()
        } else {
            Vec::new()
        };
        if let Some(wait) = self.session.keep_with(now, last, |p, _| {
            anchors.iter().find(|(id, _)| *id == p).map(|(_, a)| *a)
        }) {
            ctx.request_repaint_after(Duration::from_secs_f64(wait));
        }
        self.drain(ctx);
    }

    /// Writes everything owed: the library's rows and the engine's files.
    pub fn flush(&mut self) {
        let last = self.last_document();
        let anchors = self.live_pane_anchors();
        self.session.settle_with(last, |p, _| {
            anchors.iter().find(|(id, _)| *id == p).map(|(_, a)| *a)
        });
    }

    pub(super) fn live_pane_anchors(&self) -> Vec<(PaneId, Anchor)> {
        let docs = self.documents();
        let doc_state = self.session.documents();
        self.session
            .tree()
            .panes()
            .into_iter()
            .filter_map(|p| {
                let place = doc_state.place(p)?;
                let anchor = docs.pane_view(p)?.place(place)?;
                Some((p, anchor))
            })
            .collect()
    }
}
