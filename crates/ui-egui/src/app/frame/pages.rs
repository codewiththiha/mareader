use super::*;
use crate::study_mode;
use mareader_settings::PaperMode;

struct PageContext {
    view: PaneView,
    tokens: theme::Tokens,
    every: bool,
    source: Option<PaneId>,
    corner: f32,
    blend: bool,
    pinned_bottom: f32,
    lit: Option<(PaneId, Lit)>,
    shading: Option<crate::vocab::Look>,
}

impl MareaderApp {
    pub(super) fn rail(
        &mut self,
        ui: &mut egui::Ui,
        ctx: &Context,
        route: Route,
        commands: &mut Commands,
    ) -> (f32, bool) {
        let overlay = !self.ui.sidebar.is_docked();
        let book = match route {
            Route::Space => None,
            _ => self.session.book_in(self.active()),
        };
        let rail = RailContext {
            slide: self.settings().motion.sidebar_slide,
            platform: self.ui.platform,
            can_go_back: self.session.can_go_back(),
            can_go_forward: self.session.can_go_forward(),
            book,
            bar_bottom: self.ui.titlebar.band_bottom(ctx),
            // Space keeps its resized width; older settings retain the cap.
            width: match route {
                Route::Space => self
                    .settings()
                    .chrome
                    .space_sidebar_width
                    .unwrap_or(self.settings().chrome.sidebar_width.min(256.0)),
                _ => self.settings().chrome.sidebar_width,
            },
            switcher: route != Route::Space,
            space: route == Route::Space,
        };
        let sidebar_drawn =
            route.has_rail() && (self.ui.sidebar.is_open() || self.ui.sidebar.offset().is_some());
        let tabs = if sidebar_drawn && self.ui.sidebar.panel() == Panel::Library {
            self.tabs()
        } else {
            Vec::new()
        };
        if let Some(made) = self.session.library_take_made() {
            self.ui.shelf_tree.made(self.session.library_model(), made);
        }
        let notes = self.rail_notes(sidebar_drawn);
        let active = self.active();
        let ai_notes = self.rail_ai_notes(active);
        self.thumbs_news(active, sidebar_drawn);
        let reading = self.documents().reading(active);
        let thumb_look = PageLook::new(
            &self.settings().layout,
            self.session.text(active),
            self.settings().paper.mode,
            self.settings().paper.blend,
        );
        let click = self.settings().workspace.library_click;
        let home = self.settings().library.home;
        let room = self.session.room();
        let ui_state = &mut self.ui;
        let inset = self.session.with_rail(|lib_state, texts| {
            let paused = lib_state
                .organizer()
                .paused()
                .map(mareader_engine::library::Paused::short);
            let shelves = PanelContext {
                model: lib_state.model(),
                tabs: &tabs,
                active,
                click,
                home,
                held: lib_state.held(),
                organizer: ui_library::Organizer {
                    busy: lib_state.busy(),
                    paused: paused.as_deref(),
                },
            };
            let documents = &mut ui_state.documents;
            let shelf_tree = &mut ui_state.shelf_tree;
            let (outline, thumbs) = (&mut ui_state.outline, &mut ui_state.thumbs);
            let space = &mut ui_state.space;
            let lib = lib_state.model();
            let mut body = |ui: &mut egui::Ui, panel: Panel, recentre: bool, out: &mut Commands| {
                if route == Route::Space {
                    return space.rail_body(ui, lib, room);
                }
                match panel {
                    Panel::Outline => reading.as_ref().is_some_and(|r| {
                        outline_panel::show(ui, r, outline, recentre, out);
                        true
                    }),
                    Panel::Thumbnails => {
                        let target = reading.as_ref().map(|r| (r, thumb_look));
                        documents.thumbnails(ui, target, texts, thumbs, recentre, out)
                    }
                    Panel::Library => library_panel::show(ui, &shelves, shelf_tree, out),
                    Panel::Notes => reading.as_ref().is_some_and(|r| {
                        notes_panel::show(ui, r, &notes, &ai_notes, out);
                        true
                    }),
                }
            };
            // The Space hub has no rail; its cards fill the window.
            let has_rail = route.has_rail()
                && !(route == Route::Space && room == mareader_engine::space::Room::Hub);
            match (has_rail, overlay) {
                (false, _) => 0.0,
                (true, true) => ui_state
                    .sidebar
                    .show_floating(ctx, &rail, &mut body, commands),
                (true, false) => ui_state.sidebar.show_docked(ui, &rail, &mut body, commands),
            }
        });
        (inset, overlay)
    }

    /// What the thumbnails show of the session: the AI's offer, and the
    /// pages its page AI writes now.
    fn thumbs_news(&mut self, active: PaneId, sidebar_drawn: bool) {
        let offer = crate::thumbnails::Offer::of(self.settings());
        self.ui.thumbs.set_offer(offer);
        if sidebar_drawn && self.ui.sidebar.panel() == Panel::Thumbnails {
            let writing = self.session.page_ai_writing(active);
            self.ui.thumbs.set_writing(writing);
        }
    }

    fn rail_ai_notes(&self, active: PaneId) -> Vec<crate::notes_panel::SelectionRow> {
        let mut ai_notes: Vec<crate::notes_panel::SelectionRow> = self
            .session
            .skills()
            .asks()
            .iter()
            .filter(|a| {
                a.pane == active
                    && self
                        .session
                        .documents()
                        .place(active)
                        .is_some_and(|p| p.doc.get() == a.doc)
            })
            .filter_map(|a| {
                let mareader_engine::skills::Anchor::Text(spans) = &a.anchor else {
                    return None;
                };
                Some(crate::notes_panel::SelectionRow {
                    id: a.id,
                    spot: a.spot,
                    name: a.name.clone(),
                    source: a.source().to_owned(),
                    pinned: a.pinned.is_some(),
                    pin_status: a.pin_status,
                    found: !spans.is_empty(),
                })
            })
            .collect();
        ai_notes.sort_by_key(|a| a.spot.map(|s| crate::notes_panel::order(&s)));
        ai_notes
    }

    fn rail_notes(&self, sidebar_drawn: bool) -> Arc<[crate::notes_panel::Row]> {
        if !(sidebar_drawn && self.ui.sidebar.panel() == Panel::Notes) {
            return Arc::from([]);
        }
        let book = self.book_in(self.active());
        let name = self
            .session
            .documents()
            .title(self.active())
            .unwrap_or_default();
        let look = &self.settings().study.highlights;
        self.ui.study.notes_of(
            self.session.study(),
            self.session.library_model(),
            book,
            name,
            look,
        )
    }

    pub(super) fn pages(
        &mut self,
        ui: &mut egui::Ui,
        ctx: &Context,
        route: Route,
        drop_target: Option<PaneId>,
        commands: &mut Commands,
    ) -> PaneView {
        let context = self.page_context(ctx, drop_target);
        self.shots(ctx);
        match route {
            Route::Space => self.space_page(ui, ctx, commands),
            Route::Opds => self.opds_page(ui, ctx, commands),
            _ => self.central(ui, ctx, route, &context, commands),
        }
        context.view
    }

    fn page_context(&mut self, ctx: &Context, drop_target: Option<PaneId>) -> PageContext {
        let tokens = theme::Tokens::get(ctx);
        let has_empty = self
            .tree()
            .panes()
            .iter()
            .any(|&p| self.documents().reading(p).is_none());
        let recent = if has_empty {
            self.recent_books()
        } else {
            Vec::new()
        };
        let view = PaneView {
            active: self.active(),
            look: self.settings().workspace.look,
            focus: self.settings().workspace.pane_focus,
            chrome_bottom: self.ui.titlebar.band_bottom(ctx),
            drop_target,
            styles: self.pane_styles(),
            recent,
        };
        // Each pane reads its own paper while it has a colour of its own.
        let every = self.routing().colour();
        let source = self.paper_source();
        let corner = view.corner(self.tree().len() > 1, &tokens);
        let blend = self.settings().paper.blend
            && (self.settings().paper.mode == PaperMode::Immerse
                || (self.settings().paper.mode == PaperMode::Transparent
                    && self.settings().appearance.cut_pdf_images));
        let pinned_bottom = if self.settings().chrome.pinned(self.route().bar()) {
            view.chrome_bottom
        } else {
            f32::NEG_INFINITY
        };
        let lit = found_in(self.session.search(), self.documents(), &self.ui.find).map(|f| Lit {
            hits: f.hits.clone(),
            active: self.ui.find.active(),
        });
        let lit = self.ui.find.pane().zip(lit);
        let cefr = &self.settings().study.cefr;
        // Nothing explains, so the switch is off in effect: a shade is ink.
        let click = cefr.click_explain && self.session.study().wired();
        let shading = cefr.enabled.then_some(crate::vocab::Look {
            level: cefr.level.band(),
            click,
            hover: self.settings().dictionary.hover,
            delay: f64::from(self.settings().dictionary.hover_delay_ms) / 1000.0,
            ink: self.settings().study.highlights.cefr,
            opacity: self.settings().study.highlights.opacity,
        });
        PageContext {
            view,
            tokens,
            every,
            source,
            corner,
            blend,
            pinned_bottom,
            lit,
            shading,
        }
    }

    fn shots(&mut self, ctx: &Context) {
        if self.ui.read_aloud_shot && self.documents().reading(self.active()).is_some() {
            self.ui.read_aloud_shot = false;
            let cmd = Command::ReadAloud {
                pane: self.active(),
                from: ReadFrom::default(),
            };
            self.session.execute(cmd, ctx.input(|i| i.time));
            self.drain(ctx);
        }
        let shot = std::mem::take(&mut self.ui.transcript_shot);
        for (card, track) in shot {
            if !self
                .ui
                .documents
                .open_transcript(self.active(), card, track)
            {
                self.ui.transcript_shot.push((card, track));
            }
        }
        let shot = std::mem::take(&mut self.ui.trigger_shot);
        for (target, visible) in shot {
            if !self
                .ui
                .documents
                .set_trigger(self.active(), target, visible)
            {
                self.ui.trigger_shot.push((target, visible));
            }
        }
        // A screenshot's clicks wait for the scripts' first pages.
        if let Some(first) = self.ui.script_shot.first()
            && self.ui.documents.pick_script(self.active(), first)
        {
            for selector in self.ui.script_shot.split_off(1) {
                self.ui.documents.pick_script(self.active(), &selector);
            }
            self.ui.script_shot.clear();
        }
        let wake = self.session.waker();
        let docs = self.session.documents();
        for toast in self
            .ui
            .scripts
            .tick(ctx, &wake, docs, &mut self.ui.documents)
        {
            self.ui.toasts.push(toast);
        }
        for (doc, clip) in self.ui.documents.take_clips(self.session.documents()) {
            self.session.act_clip(&doc, clip);
        }
        let now = ctx.input(|i| i.time);
        let rise = self.ui.read_aloud.rise();
        if let Some(wait) = self
            .session
            .read_aloud_tick(now, rise, &mut self.ui.documents)
        {
            ctx.request_repaint_after(wait);
        }
        self.ui.documents.reveal_read_markers(&mut self.session);
    }

    fn central(
        &mut self,
        ui: &mut egui::Ui,
        ctx: &Context,
        route: Route,
        context: &PageContext,
        commands: &mut Commands,
    ) {
        let view = &context.view;
        let layout = self.settings().layout.clone();
        let pdf_mode = self.settings().paper.mode;
        let pdf_blend = self.settings().paper.blend;
        let (window, library_look) = (self.settings().text.clone(), self.settings().library);
        let highlight_look = self.settings().study.highlights.clone();
        let dictionary_look = self.settings().dictionary.clone();
        let lift = self.tree().len() > 1;
        let tree = self.tree().clone();
        let pane_texts = self.pane_texts(&tree.panes());
        let highlight_reveal = self.highlight_reveal(ctx);
        let lifted = self.ui.lifting.map(|l| l.pane);
        let pinned = self.settings().chrome.pinned(route.bar());
        let page_top = self.ui.titlebar.page_top(ctx, route.bar(), pinned);
        let menu_shot = self.ui.menu_shot;
        let documents = &mut self.ui.documents;
        let (library, library_view) = (&mut self.ui.library, &library_look);
        let study = &mut self.ui.study;
        let page_ai = &mut self.ui.page_ai;
        study.begin_frame();
        let host = self.session.host().clone();
        let backdrops = &mut self.ui.backdrops;
        backdrops.attach(host.state_dir().as_deref());
        let (layout, session) = (&layout, &mut self.session);
        self.ui.library_rect = None;
        if route == Route::Dictionary {
            self.ui.pane_rects.clear();
            self.ui.panes_area = None;
            self.ui
                .dict
                .page(ui, session, &dictionary_look, page_top, commands);
            session.sync_dict_query(self.ui.dict.page_text().to_owned());
            return;
        }
        let mut library_rect = None;
        let rects = egui::CentralPanel::no_frame().show(ui, |ui| {
            if route == Route::Library {
                library_rect = Some(ui.max_rect());
                ui_library::view::show(ui, session, library, library_view, page_top, commands);
                return Vec::new();
            }
            ui_panes::show(ui, &tree, lifted, view, commands, |ui, id| {
                let style = view.style(id);
                let pane_text = text_for(&pane_texts, id, &window);
                let marks = pane_marks(session, study, id, &highlight_look);
                let bookmarks = pane_bookmarks(session, study, id);
                let mut ai = page_ai.overlays(ctx, session, id);
                let reserve = ui_panes::close_reserve(lift, context.tokens.control);
                ai.top = crate::chrome_clearance::top(ui.max_rect(), view.chrome_bottom, reserve);
                let mut tokens = style.map_or(context.tokens, |s| s.tokens);
                let open = session.study_mode().recalling(id).filter(|r| !r.closing());
                let active_recall = open.map(|r| (r.word.page, r.word.chars.start));
                let tint = open.and_then(|r| recall_tint(r, &tokens));
                let rings = recall_marks(session, id);
                let focus = crate::focus_ring::step_pane(
                    ctx,
                    id,
                    study.active_note(id),
                    active_recall,
                    tint,
                    &rings,
                    reveal_for_pane(highlight_reveal, id),
                );
                let pane_look = session.look(id);
                let choice = pane_look.backdrop;
                let backdrop = match (choice.is_some(), documents.gpu().cloned()) {
                    (true, Some(gpu)) => backdrops.gpu(&gpu, choice),
                    _ => None,
                };
                let unavailable =
                    reconcile_unavailable_backdrop(choice, backdrop.is_some(), &mut tokens);
                let backdrop_grounds = if backdrop.is_some() {
                    backdrops.grounds(choice)
                } else {
                    None
                };
                let knock_paper = documents
                    .as_view(session.documents())
                    .paper(id, session.settings().paper.area);
                let mut pane_page = PageLook::new(layout, pane_text, pdf_mode, pdf_blend);
                pane_page.adaptive_ink = pdf_blend
                    && pdf_mode == PaperMode::Transparent
                    && pane_look.backdrop_readability
                        == mareader_appearance::BackdropReadability::Repaint;
                let cx = ViewContext {
                    active: id == view.active,
                    lift,
                    tokens,
                    top_inset: (context.pinned_bottom - ui.max_rect().top()).max(0.0),
                    page: pane_page,
                    paper: style.and_then(|s| s.paper),
                    backdrop,
                    backdrop_grounds,
                    backdrop_window: session
                        .settings()
                        .workspace
                        .backdrop_window
                        .then(|| ui.ctx().content_rect()),
                    backdrop_readability: pane_look.backdrop_readability,
                    backdrop_shadow_color: pane_look.backdrop_shadow_color.to_unit(),
                    backdrop_stroke_color: pane_look.backdrop_stroke_color.to_unit(),
                    backdrop_stroke_size: f32::from(pane_look.backdrop_stroke_size),
                    cut_pdf_images: pane_look.cut_pdf_images,
                    knock_pictures: pane_look.knock_pictures,
                    knock_comics: pane_look.knock_comics,
                    knock_paper,
                    fade: if unavailable {
                        None
                    } else {
                        style.and_then(|s| s.fade)
                    },
                    corner: context.corner,
                    sample: context.blend && (context.every || Some(id) == context.source),
                    marks,
                    bookmarks,
                    highlights: highlight_look.clone(),
                    focus,
                    selection_restricted: session.study_mode().on(id),
                    card: study.card_mark(id),
                    picked: study.picked(id),
                    asking: session.study().asking_marks(),
                    shading: study_mode::shading(session, id, context.shading),
                    skips: study_mode::skips(session, id),
                    menu_shot: menu_shot && id == view.active,
                    found: pane_found(&context.lit, id),
                    aloud: session.read_aloud().lit(id),
                    ai,
                    host: host.clone(),
                    study_span: study_mode::span(session, id),
                };
                let drawn = documents.show(ui, session, id, &cx, true);
                let sheets = documents.as_view(session.documents()).sheets(id);
                let room = (id, ui.max_rect());
                crate::activity::seen::page_runs(ctx, session.page_ai(), room, sheets);
                drawn
            })
        });
        self.ui.pane_rects = rects.inner;
        self.ui.panes_area = Some(rects.response.rect);
        self.ui.library_rect = library_rect;
    }

    /// Snapshots each pane's text settings before borrowing `session`.
    fn highlight_reveal(
        &self,
        ctx: &Context,
    ) -> Option<(PaneId, mareader_library::MarkId, f32, bool)> {
        self.ui
            .vocab_location
            .as_ref()?
            .highlight_reveal(ctx.input(|i| i.time), crate::motion::enabled(ctx))
    }

    fn pane_texts(&self, panes: &[PaneId]) -> Vec<(PaneId, TextSettings)> {
        panes
            .iter()
            .map(|&id| (id, self.session.text(id).clone()))
            .collect()
    }
}

fn reveal_for_pane(
    reveal: Option<(PaneId, mareader_library::MarkId, f32, bool)>,
    pane: PaneId,
) -> Option<(mareader_library::MarkId, f32)> {
    let (owner, mark, progress, from_note) = reveal?;
    // Note-route reveals skip the hide-then-redraw; vocab keeps it.
    (owner == pane && !from_note).then_some((mark, progress))
}

fn reconcile_unavailable_backdrop(
    choice: mareader_appearance::BackdropChoice,
    available: bool,
    tokens: &mut crate::theme::Tokens,
) -> bool {
    let unavailable = choice.is_some() && !available;
    if unavailable {
        tokens.page.backdrop = false;
        tokens.book.backdrop = false;
    }
    unavailable
}

fn text_for<'a>(
    panes: &'a [(PaneId, TextSettings)],
    id: PaneId,
    fallback: &'a TextSettings,
) -> &'a TextSettings {
    panes
        .iter()
        .find(|(p, _)| *p == id)
        .map_or(fallback, |(_, t)| t)
}

/// The find bar's hit in this pane, and no other pane's.
fn pane_found(lit: &Option<(PaneId, Lit)>, pane: PaneId) -> Option<Lit> {
    lit.as_ref()
        .filter(|(p, _)| *p == pane)
        .map(|(_, l)| l.clone())
}

fn pane_marks(
    session: &Session,
    study: &StudyUi,
    pane: PaneId,
    look: &mareader_settings::HighlightSettings,
) -> Arc<[crate::study::marks::Shown]> {
    let book = session.book_in(pane);
    let name = session.documents().title(pane).unwrap_or_default();
    study.marks_of(session.study(), session.library_model(), book, name, look)
}

/// Rings for the recalls `pane` keeps or has just finished: the open one keeps
/// the focus ring, green while right; a check, a wait, or a spent place wears a
/// still rainbow until read, then green for right and red for a miss.
fn recall_marks(session: &Session, pane: PaneId) -> Vec<crate::focus_ring::RecallMark> {
    use crate::focus_ring::{RecallMark, ring_of};
    let state = session.study_mode();
    // Rings belong to the mode: with it off, words show nothing.
    if state.run(pane).is_none() {
        return Vec::new();
    }
    // The open one keeps the focus ring as it fades; it has nothing to say.
    let open = state
        .recalling(pane)
        .map(|r| (r.word.page, r.word.chars.start));
    state
        .recalls(pane)
        .into_iter()
        .filter_map(|recalling| {
            let ring = ring_of(recalling, open).wheel()?;
            Some(RecallMark {
                page: recalling.word.page,
                start: recalling.word.chars.start,
                ring,
            })
        })
        .collect()
}

/// The colour the open recall's ring wears in place of the accent, if any.
///
/// A right answer stays green while its field has the focus; a miss keeps the
/// theme accent there, and takes its own colour once the field has gone.
fn recall_tint(
    recalling: &mareader_engine::study_mode::Recalling,
    tokens: &crate::theme::Tokens,
) -> Option<egui::Color32> {
    crate::focus_ring::verdict_tint(recalling.verdict(), tokens)
}

fn pane_bookmarks(session: &Session, study: &StudyUi, pane: PaneId) -> Vec<usize> {
    bookmarks::on_pages(session, study, pane)
        .into_iter()
        .map(|(_, page)| page)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use mareader_appearance::{Appearance, BackdropChoice};

    #[test]
    fn unavailable_requested_picture_falls_back_without_erasing_plain_sentinels() {
        let requested = Appearance {
            backdrop: BackdropChoice::Custom(7),
            ..Appearance::default()
        };
        let mut tokens = crate::theme::Tokens::new(&requested);
        assert!(tokens.page.backdrop && tokens.book.backdrop);
        assert!(reconcile_unavailable_backdrop(
            requested.backdrop,
            false,
            &mut tokens
        ));
        assert!(!tokens.page.backdrop && !tokens.book.backdrop);

        let mut available = crate::theme::Tokens::new(&requested);
        assert!(!reconcile_unavailable_backdrop(
            requested.backdrop,
            true,
            &mut available
        ));
        assert!(available.page.backdrop && available.book.backdrop);

        let mut plain = crate::theme::Tokens::new(&Appearance::default());
        plain.page.backdrop = true;
        plain.book.backdrop = true;
        assert!(!reconcile_unavailable_backdrop(
            BackdropChoice::None,
            false,
            &mut plain
        ));
        assert!(plain.page.backdrop && plain.book.backdrop);
    }
}
