//! The settings window: a modal with a sidebar of tabs, grouped.
use egui::{
    Align, Button, CornerRadius, FontId, Frame, Layout, Margin, RichText, Sense, Stroke, Ui,
    UiBuilder, Vec2, pos2, vec2,
};
use mareader_appearance::{Appearance, BackdropReadability, Rgb};
use mareader_settings::{
    AppearanceMenuStyle, Corners, EdgeParking, FloatingLabelStyle, HistoryReach, LayoutSettings,
    LibraryClick, PageIndicatorStyle, PaneFocus, PaneLook, PaperArea, PaperMode, Settings,
    StartupFit, Swatch,
};

use crate::icons::Icon;
use crate::modal::Dialog;
use crate::theme::{self, Tokens};
use crate::ui_command::{Commands, Sent, UiCommand};
use mareader_engine::command::Command;
mod about;
#[cfg(not(target_arch = "wasm32"))]
mod ai;
#[cfg(debug_assertions)]
mod debug;
mod dictionary;
mod languages;
pub use dictionary::{ALL_LANGUAGES, DOWNLOADED_LANGUAGES, ELSEWHERE, MORE_LANGUAGES};
mod downloads;
mod fonts;
mod highlights;
#[cfg(not(target_arch = "wasm32"))]
mod model_picker;
#[cfg(not(target_arch = "wasm32"))]
mod models;
mod nav;
#[cfg(not(target_arch = "wasm32"))]
mod provider_card;
mod read_aloud;
mod search;
mod shared;
mod shortcuts;

pub(crate) use shortcuts::reveal_row;
#[cfg(not(target_arch = "wasm32"))]
mod skills;
mod space;
mod study;
#[cfg(not(target_arch = "wasm32"))]
mod updates;
mod vocabulary;
mod voice_model;
use mareader_engine::scope::{Applies, Scope, Shown};
pub use read_aloud::Voices;
use shared::*;
pub use shared::{fold_open, reveal, voice_fold};
pub use voice_model::accent;

/// Its size at most; below that, it takes [`SHARE`] of the window.
pub const MAX_SIZE: Vec2 = vec2(760.0, 960.0);
pub const SHARE: Vec2 = vec2(0.92, 0.86);
const SETTINGS_ID: &str = "settings-window";

fn settings_popup_owner() -> egui::Id {
    egui::Id::unique(SETTINGS_ID)
}

/// The window's width-wise size in an app window of `screen` points.
pub fn window_size(screen: Vec2) -> Vec2 {
    (screen * SHARE).min(MAX_SIZE)
}

/// The sidebar of tabs, and each tab's row in it.
const NAV_W: f32 = 184.0;
const NAV_ROW_H: f32 = 32.0;
/// The voice engines' fold title.
const ENGINES: &str = "Voice engines";
/// How far the engines sit in from the tabs.
const ENGINE_INDENT: f32 = 10.0;
/// The shown tab's name and the close button.
const HEADER_H: f32 = 56.0;
/// Clear space under the page, below the scroll's fade.
const FOOT_H: f32 = 12.0;

use mareader_engine::settings::Tab;
use nav::{nav_heading, nav_row};

/// Live engine/front-end services read by individual settings tabs.
pub struct Services<'a> {
    pub ai: &'a crate::ai::Ai,
    pub dict: &'a mareader_engine::dict::Service,
    pub vocab: &'a mareader_engine::vocab::Vocab,
    pub voices: &'a Voices<'a>,
    pub updates: &'a mareader_engine::updates::State,
    pub platform: crate::platform::Platform,
    /// Backdrop pictures for the Appearance tab's picker.
    pub pics: &'a [crate::backdrops::MenuPic],
    /// Which formats stand open, for the backdrop cutout rows.
    pub formats: crate::documents::Formats,
    /// The focused pane's look, which this tab edits like the popover.
    pub look: Appearance,
}

#[derive(Clone, Debug, Default)]
pub struct SettingsWindow {
    open: bool,
    tab: Tab,
    /// Opened away from the books: only the tabs that matter there.
    limited: bool,
    /// Neither an AI nor a dictionary could write study's cards.
    no_study: bool,
    query: String,
    jump: Option<search::Entry>,
    conditional: bool,
    /// Manual EPUB visibility for this settings opening; None follows focus.
    epub_choice: Option<bool>,
    /// Tab whose visible page owns the current nested colour popup.
    popup_tab: Option<Tab>,
}

impl SettingsWindow {
    pub fn is_open(&self) -> bool {
        self.open
    }

    /// Opens on `tab`, or where it was left; `limited` lists fewer tabs.
    pub fn open(&mut self, tab: Option<Tab>, limited: bool) {
        self.open = true;
        self.query.clear();
        self.jump = None;
        self.conditional = false;
        self.epub_choice = None;
        self.limited = limited;
        if let Some(t) = tab {
            self.tab = t;
        }
    }

    pub fn close(&mut self) {
        self.open = false;
        self.query.clear();
        self.jump = None;
        self.epub_choice = None;
    }

    /// The tab on screen: one not listed falls back to the first listed.
    pub fn tab(&self) -> Tab {
        if self.lists(self.tab) {
            self.tab
        } else if self.limited {
            Tab::ReadAloud
        } else {
            Tab::Appearance
        }
    }

    pub(crate) fn backdrop_picker_visible(&self) -> bool {
        self.open && self.tab() == Tab::Appearance && self.query.trim().is_empty()
    }

    /// Whether the sidebar names `tab` this time.
    fn lists(&self, tab: Tab) -> bool {
        // The Debug tab shows only once `--debug-animation` unlocked it.
        #[cfg(debug_assertions)]
        if tab == Tab::Debug {
            return crate::shared::popup_tuning::unlocked() && tab.available();
        }
        let study = tab != Tab::Study || !self.no_study;
        tab.available() && (!self.limited || tab.beyond_books()) && study
    }

    /// Edits a copy of `current`; any change goes out as one command.
    pub fn show(
        &mut self,
        ctx: &egui::Context,
        current: &Settings,
        cx: &Scope,
        services: Services<'_>,
        out: &mut Commands,
    ) {
        if !self.open {
            crate::backdrops::settle_caption_rename(ctx, out);
            crate::shared::reset_custom_color_popups(ctx, settings_popup_owner());
            self.popup_tab = None;
            return;
        }
        let tab = self.tab();
        let popup_visible = self.query.trim().is_empty();
        if !popup_visible || self.popup_tab != Some(tab) {
            crate::backdrops::settle_caption_rename(ctx, out);
            crate::shared::reset_custom_color_popups(ctx, settings_popup_owner());
            self.popup_tab = popup_visible.then_some(tab);
        }
        let (ai, dict) = mareader_engine::study_mode::writers(current, services.dict);
        self.no_study = !ai && !dict;
        let models = services.voices.shelf.ready();
        let roots = services.voices.shelf.downloaded();
        // A removed model's tab goes; its engine's settings stay.
        if let Tab::Model(m) = self.tab
            && !models.iter().any(|r| r.family() == m.id)
        {
            self.tab = Tab::ReadAloud;
        }
        let enter = self.search_enter(ctx);
        let hits = self.search_hits(ctx);
        let t = crate::surface::tokens(ctx, crate::surface::SurfaceKind::Modal, Tokens::get(ctx));
        let size = window_size(ctx.content_rect().size());
        let seed = services.look;
        let default_epub = cx.book();
        let split = cx.split;
        let (epub_toggle, mut show_epub) = epub_visibility(cx, services.formats, self.epub_choice);
        if !split || !epub_toggle {
            self.epub_choice = None;
        }
        let previous_epub = self.epub_choice.unwrap_or(default_epub);
        let mut draft = current.clone();
        draft.appearance = seed;
        let mut close = false;
        let modal = Dialog::new(SETTINGS_ID)
            .margin(0)
            .width(size.x)
            .show(ctx, |ui| {
                ui.set_height(size.y);
                ui.spacing_mut().item_spacing = Vec2::ZERO;
                ui.horizontal_top(|ui| {
                    let search_changed = self.nav(ui, size.y, &roots, &current.read_aloud.engine);
                    let (line, _) = ui.allocate_exact_size(vec2(1.0, size.y), Sense::hover());
                    let edge = Stroke::new(1.0, t.line);
                    ui.painter().vline(line.center().x, line.y_range(), edge);
                    ui.vertical(|ui| {
                        ui.set_width(size.x - NAV_W - 1.0);
                        let tab = self.tab();
                        close = header(ui, tab);
                        if self.query.trim().is_empty() && self.conditional {
                            search::conditional_note(ui);
                        }
                        if tab == Tab::Shortcuts && self.query.trim().is_empty() {
                            shortcuts::controls(ui, &mut draft.chrome, services.platform, out);
                        }
                        // Short of the rounded corner, fade and all.
                        let room = ui.available_height() - FOOT_H;
                        let scroll = search::scroll(tab, &self.query, room, search_changed, ui);
                        let (idle, hovered) = {
                            let w = &ui.visuals().widgets;
                            (w.inactive.bg_fill, w.hovered.bg_fill)
                        };
                        {
                            let v = ui.visuals_mut();
                            v.widgets.inactive.bg_fill = t.muted.gamma_multiply(0.45);
                            v.widgets.hovered.bg_fill = t.muted.gamma_multiply(0.75);
                        }
                        let body = scroll.show(ui, |ui| {
                            let margin = Margin {
                                left: 24,
                                right: 24,
                                top: 0,
                                bottom: 24,
                            };
                            Frame::new().inner_margin(margin).show(ui, |ui| {
                                ui.spacing_mut().item_spacing.y = 0.0;
                                if self.query.trim().is_empty() {
                                    self.search_page(
                                        ui,
                                        (tab, &mut draft, cx, &services, out),
                                        &mut show_epub,
                                    );
                                } else {
                                    self.search_results(ui, &hits, enter);
                                }
                            });
                        });
                        {
                            let v = ui.visuals_mut();
                            v.widgets.inactive.bg_fill = idle;
                            v.widgets.hovered.bg_fill = hovered;
                        }
                        crate::shared::sync_keyboard_scroll(
                            ui,
                            ("settings-body", tab.label()),
                            &body,
                        );
                        crate::shared::scroll_fades(ui, &body, t.surface);
                    });
                });
            });
        if epub_toggle && show_epub != previous_epub {
            self.epub_choice = Some(show_epub);
        }
        if close || modal.should_close() {
            crate::shared::reset_custom_color_popups(ctx, settings_popup_owner());
            self.popup_tab = None;
            out.push(Sent::Ui(UiCommand::CloseSettings));
        }
        // Appearance edits ride the popover's command; the rest ride Settings.
        let mut outgoing = draft.clone();
        outgoing.appearance = current.appearance;
        if outgoing != *current {
            out.push(Sent::Engine(Command::SetSettings(Box::new(outgoing))));
        }
        if draft.appearance != seed {
            out.push(Sent::Engine(Command::SetAppearance(draft.appearance)));
        }
    }

    /// The sidebar: every tab named, under its group's heading.
    fn nav(
        &mut self,
        ui: &mut Ui,
        height: f32,
        models: &[&'static mareader_speech::Model],
        engine: &str,
    ) -> bool {
        let t = Tokens::get(ui.ctx());
        let (rect, _) = ui.allocate_exact_size(vec2(NAV_W, height), Sense::hover());
        let r = t.radius_lg as u8;
        let corners = CornerRadius {
            nw: r,
            sw: r,
            ne: 0,
            se: 0,
        };
        ui.painter()
            .rect_filled(rect, corners, t.hover.gamma_multiply(0.5));
        let inner = rect.shrink2(vec2(10.0, 12.0));
        let layout = Layout::top_down(Align::Min);
        let mut ui = ui.new_child(UiBuilder::new().max_rect(inner).layout(layout));
        ui.spacing_mut().item_spacing.y = 2.0;
        let changed = search::field(&mut ui, &mut self.query).changed();
        ui.add_space(8.0);
        egui::ScrollArea::vertical()
            .id_salt("settings-navigation")
            .auto_shrink(false)
            .max_height(ui.available_height())
            .show(&mut ui, |ui| self.nav_tabs(ui, models, engine));
        changed
    }

    fn nav_tabs(&mut self, ui: &mut Ui, models: &[&'static mareader_speech::Model], engine: &str) {
        let shown = self.tab();
        let mut group = None;
        let tabs: Vec<Tab> = Tab::ALL.into_iter().filter(|&t| self.lists(t)).collect();
        #[cfg(debug_assertions)]
        let tabs = {
            let mut tabs = tabs;
            if self.lists(Tab::Debug) {
                tabs.push(Tab::Debug);
            }
            tabs
        };
        for tab in tabs {
            if group != Some(tab.group()) {
                ui.add_space(if group.is_some() { 14.0 } else { 6.0 });
                nav_heading(ui, tab.group());
                group = Some(tab.group());
            }
            if nav_row(ui, tab, tab == shown).clicked()
                && (self.tab != tab || !self.query.is_empty())
            {
                self.tab = tab;
                self.query.clear();
                self.conditional = false;
                ui.ctx().request_repaint();
            }
            // The downloaded models fold under Read aloud.
            if tab == Tab::ReadAloud && !models.is_empty() {
                self.engines(ui, models, engine, shown);
            }
        }
    }

    /// The engines' fold; shut, it keeps the engine in use and the one shown.
    fn engines(
        &mut self,
        ui: &mut Ui,
        models: &[&'static mareader_speech::Model],
        engine: &str,
        shown: Tab,
    ) {
        ui.add_space(4.0);
        let roots: Vec<&'static mareader_speech::Model> = (models.iter())
            .copied()
            .filter(|m| m.family() == m.id)
            .collect();
        let (shown_root, in_use) = families(models, shown, engine);
        let id = egui::Id::unique(ENGINES);
        let head = crate::fold::Head::Title {
            count: Some(roots.len()),
            help: &[],
        };
        let fold = crate::fold::head(ui, id, ENGINES, head, false);
        let rows = roots.iter().map(|m| {
            let tab = Tab::Model(m);
            let selected = m.id == shown_root;
            ((tab, selected), m.id == in_use || selected)
        });
        crate::fold::rows(
            ui,
            fold,
            (NAV_ROW_H, ENGINE_INDENT),
            rows,
            |ui, (tab, selected), live| {
                let r = nav_row(ui, tab, live && selected);
                if live && r.clicked() && (self.tab != tab || !self.query.is_empty()) {
                    self.tab = tab;
                    self.query.clear();
                    self.conditional = false;
                    ui.ctx().request_repaint();
                }
            },
        );
    }
}

/// The family of the tab shown, and the family of the engine in use.
fn families(
    models: &[&'static mareader_speech::Model],
    shown: Tab,
    engine: &str,
) -> (&'static str, &'static str) {
    let family = |id: &str| -> &'static str {
        let here = (models.iter()).find(|m| m.id == id).copied();
        let known = mareader_speech::MODELS.iter().find(|m| m.id == id);
        here.or(known).map_or("", |m| m.family())
    };
    let shown_root = match shown {
        Tab::Model(m) => m.family(),
        _ => "",
    };
    (shown_root, family(engine))
}

/// The shown tab's name over its page, and the close button; true on close.
fn header(ui: &mut Ui, tab: Tab) -> bool {
    let t = Tokens::get(ui.ctx());
    let size = vec2(ui.available_width(), HEADER_H);
    ui.allocate_ui_with_layout(size, Layout::right_to_left(Align::Center), |ui| {
        ui.set_min_height(HEADER_H);
        ui.add_space(12.0);
        let close = crate::shared::icon_button(ui, Icon::Close, "Close settings", false).clicked();
        // Painted, not a label: the sidebar already names the tab.
        let at = pos2(ui.max_rect().left() + 24.0, ui.max_rect().center().y);
        let font = theme::medium(18.0);
        ui.painter()
            .text(at, egui::Align2::LEFT_CENTER, tab.label(), font, t.ink);
        close
    })
    .inner
}

fn tab_body(
    ui: &mut Ui,
    tab: Tab,
    s: &mut Settings,
    cx: &Scope,
    live: &Services<'_>,
    out: &mut Commands,
    show_epub: &mut bool,
) {
    match tab {
        Tab::Appearance => appearance(ui, s, cx, out, live.pics, live.formats, show_epub),
        Tab::Layout => layout(ui, s, cx),
        Tab::ReadAloud => read_aloud::tab(ui, &mut s.read_aloud, live.voices, out),
        Tab::Model(m) => voice_model::tab(ui, &mut s.read_aloud, m, live.voices, out),
        Tab::Motion => motion(ui, s, cx),
        Tab::Highlights => {
            let marks = highlights::Marks {
                ai: cx.explains && Tab::Ai.available(),
                shading: *live.vocab.state(mareader_cefr::Part::Dataset)
                    == mareader_cefr::State::Ready,
            };
            highlights::tab(ui, &mut s.study.highlights, marks, out);
        }
        Tab::Vocabulary => {
            let heard = (live.vocab, live.voices.sounds, live.voices.english.as_ref());
            let can = vocabulary::Can {
                ai: cx.explains && Tab::Ai.available(),
                dict: !live.dict.languages().is_empty(),
            };
            vocabulary::tab(ui, (&mut s.study, &mut s.dictionary), heard, can, out);
        }
        Tab::Dictionary => dictionary::tab(ui, &mut s.dictionary, live.dict, out),
        Tab::Languages => languages::tab(
            ui,
            s,
            live.dict,
            #[cfg(not(target_arch = "wasm32"))]
            live.ai.board(),
            out,
        ),
        Tab::Study => {
            let writers = mareader_engine::study_mode::writers(s, live.dict);
            study::tab(
                ui,
                s,
                writers,
                #[cfg(not(target_arch = "wasm32"))]
                live.ai.board(),
                out,
            );
        }
        #[cfg(not(target_arch = "wasm32"))]
        Tab::Ai => {
            let looks = (&mut s.study.highlights, &mut s.study.gloss);
            ai::tab(ui, &mut s.ai, looks, live.ai.board(), out);
        }
        #[cfg(not(target_arch = "wasm32"))]
        Tab::Skills => skills::tab(ui, &mut s.ai, out),
        #[cfg(not(target_arch = "wasm32"))]
        Tab::Models => {
            let jobs = live.ai.jobs();
            let room = |p: &mareader_settings::ModelPreset| live.ai.capacity(p).unwrap_or(1);
            let live_m = live.ai.board().map(|board| models::Live {
                board,
                jobs: &jobs,
                room: &room,
            });
            models::models_tab(ui, &mut s.ai, live_m, out);
        }
        #[cfg(target_arch = "wasm32")]
        Tab::Ai | Tab::Skills | Tab::Models => pending(ui, "AI answers need the desktop app."),
        Tab::Space => space::tab(ui, s),
        Tab::About => about::tab(ui, &mut s.updates, live.updates, out),
        Tab::Panes => panes(ui, s, cx),
        Tab::Shortcuts => shortcuts::tab(ui, &mut s.chrome, cx, live.platform, out),
        #[cfg(debug_assertions)]
        Tab::Debug => debug::tab(ui),
    }
    let _ = live.ai;
}

fn layout(ui: &mut Ui, s: &mut Settings, cx: &Scope) {
    rows(ui, cx, Applies::Always, "Reader chrome", |r| {
        let c = &mut s.chrome;
        r.always(|ui| {
            let hint = "Pin the title bar so it never hides";
            switch_row(ui, "Keep title bar shown", hint, &mut c.titlebar_pinned);
        });
        r.always(|ui| {
            let hint = "Blur the page behind the title bar and page bar; off makes both solid";
            switch_row(ui, "Frosted glass", hint, &mut c.glass);
        });
        r.always(|ui| {
            let hint = "Blur reading pages behind modal dialogs when GPU rendering is available";
            switch_row(ui, "Blur modal background", hint, &mut c.modal_blur);
        });
    });
    rows(ui, cx, Applies::Always, "Modal & menus", |r| {
        let l = &mut s.layout;
        r.always(|ui| {
            let hint = "Blur modal dialog and popup menu card backgrounds";
            switch_row_with_accessible_label(
                ui,
                "Frosted glass",
                "Modal & menus · Frosted glass",
                hint,
                &mut l.frosted_glass,
            );
        });
    });
    rows(ui, cx, Applies::Always, "Page position", |r| {
        let l = &mut s.layout;
        r.always(|ui| {
            let hint = "A page counter in the corner of each pane";
            switch_row(ui, "Page indicator", hint, &mut l.page_indicator);
        });
        if l.page_indicator {
            r.always(|ui| {
                row(ui, "Indicator shows", "", |ui| {
                    let style = &mut l.page_indicator_style;
                    ui.selectable_value(style, PageIndicatorStyle::Percentage, "Percent");
                    ui.selectable_value(style, PageIndicatorStyle::PageNumber, "Pages");
                });
            });
        }
        r.always(|ui| {
            let hint = "A thin line along each pane's bottom edge";
            switch_row(ui, "Progress bar", hint, &mut l.progress_bar);
        });
    });
    rows(ui, cx, Applies::Always, "Scrollbars", |r| {
        let l = &mut s.layout;
        r.always(|ui| {
            switch_row(
                ui,
                "UI",
                "Interface scrollbar paint; wheel, touch and keyboard scrolling stay on",
                &mut l.scrollbars.ui,
            );
        });
        r.always(|ui| {
            switch_row(
                ui,
                "Modals",
                "Modal dialog scrollbar paint; scrolling stays on",
                &mut l.scrollbars.modals,
            );
        });
        r.always(|ui| {
            switch_row(
                ui,
                "Menus",
                "Popup menu scrollbar paint; scrolling stays on",
                &mut l.scrollbars.menus,
            );
        });
    });
    rows(ui, cx, Applies::Always, "Page label", |r| {
        label_rows(r, &mut s.layout)
    });
    rows(ui, cx, Applies::Always, "Pages", |r| {
        page_rows(r, &mut s.layout)
    });
}

/// The floating document label; its options show once it's on.
fn label_rows(r: &mut Rows<'_>, l: &mut LayoutSettings) {
    r.always(|ui| {
        let hint = "The document's name in each pane's corner while the title bar hides";
        switch_row(ui, "Floating label", hint, &mut l.floating_label);
    });
    if !l.floating_label {
        return;
    }
    r.always(|ui| {
        row(ui, "Label shows", "", |ui| {
            let style = &mut l.floating_label_style;
            ui.selectable_value(style, FloatingLabelStyle::Chapter, "Chapter");
            ui.selectable_value(style, FloatingLabelStyle::FileName, "File name");
        });
    });
    r.always(|ui| {
        let hint = "Keep it while the title bar shows, however narrow the side";
        switch_row(ui, "Always show label", hint, &mut l.floating_label_persist);
    });
    if l.floating_label_persist {
        return;
    }
    r.always(|ui| {
        let hint = "How much of the room beside the page the label may take";
        row(ui, "Label width limit", hint, |ui| {
            let pct = &mut l.floating_label_max_pct;
            let show = |v: f32| format!("{v:.0}%");
            crate::shared::stepper(ui, pct, 10.0..=100.0, 10.0, show, "label width");
        });
    });
}

/// How pages sit: the fit they open at, their spacing and shadow.
fn page_rows(r: &mut Rows<'_>, l: &mut LayoutSettings) {
    let sideways = r.cx.sideways;
    r.always(|ui| {
        row(ui, "Default fit", "How a document opens", |ui| {
            ui.selectable_value(&mut l.startup_fit, StartupFit::Width, "Width");
            ui.selectable_value(&mut l.startup_fit, StartupFit::Page, "Page");
        });
    });
    // A book's vertical stream has neither gaps nor shadows.
    r.add(Applies::Pages, |ui| {
        let hint = "Pages in the scrolling views touch";
        switch_row(ui, "No gap", hint, &mut l.no_gap);
    });
    r.always(|ui| {
        let hint = if sideways {
            "Pages scrolling sideways have no margin"
        } else {
            "Space beside the pages"
        };
        row(ui, "Page margin", hint, |ui| {
            ui.add_enabled_ui(!sideways, |ui| {
                let show = |v: f32| {
                    if v <= 0.0 {
                        "Off".to_owned()
                    } else {
                        format!("{v:.0} px")
                    }
                };
                let margin = &mut l.page_margin;
                crate::shared::stepper(ui, margin, 0.0..=64.0, 4.0, show, "page margin");
            });
        });
    });
    // A book's pages are all one size.
    r.add(Applies::NotBook, |ui| {
        let hint = "A zoom set by hand shrinks with the pane, like a fit, never past itself";
        switch_row(ui, "Scale my zoom with the pane", hint, &mut l.auto_resize);
    });
    r.add(Applies::Pages, |ui| {
        switch_row(ui, "Page shadow", "", &mut l.page_shadow);
    });
}

fn motion(ui: &mut Ui, s: &mut Settings, cx: &Scope) {
    let m = &mut s.motion;
    rows(ui, cx, Applies::Always, "All motion", |r| {
        r.always(|ui| {
            let hint = "Everything that moves. Off, a change lands as its end frame.";
            switch_row(ui, "Animations", hint, &mut m.enabled);
        });
    });
    if !m.enabled {
        note(ui, "Turn Animations on to choose each motion.");
        return;
    }
    rows(ui, cx, Applies::Always, "Each motion", |r| {
        r.always(|ui| {
            let hint = "Icons move when controls are reached or pressed";
            switch_row(ui, "Icon animations", hint, &mut m.icon_animations);
        });
        r.always(|ui| {
            let hint = "The sidebar slides in and out, docked or floating";
            switch_row(ui, "Sidebar animation", hint, &mut m.sidebar_slide);
        });
        r.always(|ui| {
            let hint = "Re-fit the page while the window is dragged; off, once the drag ends";
            switch_row(ui, "Canvas follows window", hint, &mut m.canvas_resize);
        });
        r.always(|ui| {
            let hint = "Ease a zoom to its new scale; off, it lands on the first frame";
            switch_row(ui, "Zoom in and out", hint, &mut m.zoom);
        });
        r.always(|ui| {
            let hint = "Glide to a page, and with the arrow and page keys; off, land there";
            switch_row(ui, "Scroll to page", hint, &mut m.scroll_jumps);
        });
    });
    note(ui, "Anything switched off still changes, in one frame.");
}

/// The row that swaps this window for the Appearance popover.
pub(super) fn colours_row(ui: &mut Ui, out: &mut Commands) {
    let hint = "Opens over the page, so each change shows as you make it";
    row(ui, "Mode, tint, overlays and presets", hint, |ui| {
        let t = Tokens::get(ui.ctx());
        let text = RichText::new("Open Appearance").color(t.accent);
        if ui.add(Button::new(text).fill(t.accent_soft)).clicked() {
            out.push(Sent::Ui(UiCommand::CloseSettings));
            out.push(Sent::Ui(UiCommand::ShowAppearance));
        }
    });
}

/// Chooses between the classic Appearance list and the tabbed Dial deck.
pub(super) fn appearance_menu_row(ui: &mut Ui, style: &mut AppearanceMenuStyle) {
    let hint = "Compact tabs with a colour wheel and rotary dials, or the classic list";
    row(ui, "Appearance menu", hint, |ui| {
        // Right to left: Classic lands on the left, Dial deck on the right.
        for v in [AppearanceMenuStyle::DialDeck, AppearanceMenuStyle::Classic] {
            ui.selectable_value(style, v, v.label());
        }
    });
}

fn epub_visibility(
    cx: &Scope,
    formats: crate::documents::Formats,
    choice: Option<bool>,
) -> (bool, bool) {
    let book = cx.applies(Applies::Book);
    let available = formats.epub || book;
    let toggle = cx.split && available;
    let shown = if toggle { choice.unwrap_or(book) } else { book };
    (toggle, shown)
}

/// Keep a Backdrop control beside its label when there is room, and stack it
/// only when the label and the control's full width cannot both fit.
fn backdrop_row(
    ui: &mut Ui,
    label: &str,
    hint: &str,
    control_width: f32,
    control: impl FnOnce(&mut Ui, f32),
) {
    let t = Tokens::get(ui.ctx());
    let label_width = ui
        .painter()
        .layout_no_wrap(label.to_owned(), FontId::proportional(t.text), t.ink)
        .size()
        .x;
    let gap = 8.0;
    let needed = label_width + gap + control_width;
    let previous_gap = ui.spacing().item_spacing.x;
    ui.spacing_mut().item_spacing.x = gap;
    if ui.available_width() < needed {
        stacked_row(ui, label, hint, |ui| {
            let width = ui.available_width();
            control(ui, width);
        });
    } else {
        row(ui, label, hint, |ui| {
            control(ui, control_width.min(ui.available_width()));
        });
    }
    ui.spacing_mut().item_spacing.x = previous_gap;
}

fn settings_dim_colour_row(ui: &mut Ui, appearance: &mut Appearance) {
    backdrop_row(
        ui,
        "Dim colour",
        "A tint over every backdrop picture",
        76.0,
        |ui, _| crate::shared::dim_colour_button_owned(ui, settings_popup_owner(), appearance),
    );
}

fn settings_colour_row(ui: &mut Ui, label: &str, hint: &str, value: &mut Rgb) {
    backdrop_row(ui, label, hint, 30.0, |ui, _| {
        crate::shared::custom_color_button_labeled_in(ui, value, label, settings_popup_owner());
    });
}

/// Colours stay in the popover, where the page shows each change.
fn appearance(
    ui: &mut Ui,
    s: &mut Settings,
    cx: &Scope,
    out: &mut Commands,
    pics: &[crate::backdrops::MenuPic],
    formats: crate::documents::Formats,
    show_epub: &mut bool,
) {
    use crate::shared::picture_scope as scope;

    let (show_toggle, book) = epub_visibility(cx, formats, Some(*show_epub));
    let pdf_mode2 = formats.pdf
        && cx.focused == Shown::Pdf
        && s.paper.blend
        && s.paper.mode == PaperMode::Transparent;
    let ink_enabled = s.appearance.ink_enabled(pdf_mode2);
    // One colour group in every format, including a single-pane EPUB.
    rows(ui, cx, Applies::Always, "Colours", |r| {
        r.always(|ui| colours_row(ui, out));
        r.always(|ui| appearance_menu_row(ui, &mut s.chrome.appearance_menu));
        if book {
            r.always(|ui| fonts::colour_rows(ui, &mut s.text, ink_enabled));
        } else if pdf_mode2 {
            r.always(|ui| fonts::ink_row(ui, &mut s.text.ink_contrast, ink_enabled));
        }
    });
    if show_toggle {
        rows(ui, cx, Applies::Always, "EPUB settings", |r| {
            r.always(|ui| {
                let hint = "Show EPUB, Markdown and text settings while split";
                switch_row(ui, "Show epub settings", hint, show_epub);
            });
        });
    }
    rows(ui, cx, Applies::Always, "Paper", |r| paper(r, s));
    cutout_images(ui, cx, s, formats);
    if book {
        fonts::tab(ui, &mut s.text, cx, out);
    } else if cx.applies(Applies::AiPages) {
        fonts::ai_tab(ui, &mut s.text);
    } else {
        section(ui, "Text");
        let text = "Open an EPUB, Markdown or text file to set its type. \
            A PDF takes type while one of its AI pages shows.";
        note(ui, text);
    }
    section(ui, "Backdrop");
    padded_group(ui, |ui| {
        crate::backdrops::picker(ui, pics, &mut s.appearance.backdrop, out, 4, true);
        divider(ui);
        ui.add_space(8.0);
        if !s.appearance.backdrop.is_some() {
            s.workspace.independent_backdrops = false;
        }
        let pic_on = s.appearance.backdrop.is_some();
        let scope_labels = scope::PictureScope::ALL.map(|value| value.label());
        let scope_width = crate::shared::segments_width(ui, &scope_labels);
        backdrop_row(ui, scope::TITLE, scope::HINT, scope_width, |ui, width| {
            ui.allocate_ui_with_layout(
                vec2(width, 24.0),
                Layout::left_to_right(Align::Center),
                |ui| {
                    scope::control(
                        ui,
                        &mut s.workspace.independent_backdrops,
                        &mut s.workspace.backdrop_window,
                        pic_on,
                    );
                },
            );
        });
        let hint = "The picture also sits behind bars and panels";
        ui.add_enabled_ui(pic_on, |ui| {
            switch_row(
                ui,
                "Picture behind the interface",
                hint,
                &mut s.appearance.backdrop_ui,
            );
        });
        divider(ui);
        let transparent = s.paper.blend && s.paper.mode == PaperMode::Transparent;
        ui.add_enabled_ui(pic_on, |ui| {
            settings_dim_colour_row(ui, &mut s.appearance);
        });
        divider(ui);
        ui.add_enabled_ui(pic_on, |ui| {
            backdrop_row(
                ui,
                "Dim strength",
                "Zero leaves pictures undimmed",
                160.0,
                |ui, width| {
                    ui.allocate_ui_with_layout(
                        vec2(width, 20.0),
                        Layout::left_to_right(Align::Center),
                        |ui| {
                            let gap = ui.spacing().item_spacing.x;
                            let slider_width = (width - 44.0 - gap).max(40.0);
                            let mut dim = s.appearance.backdrop_dim_strength;
                            crate::shared::dim_strength_slider(ui, &mut dim, slider_width);
                            s.appearance.backdrop_dim_strength = dim;
                            crate::shared::percent_readout(ui, f64::from(dim));
                        },
                    );
                },
            );
        });
        divider(ui);
        ui.add_enabled_ui(pic_on || transparent, |ui| {
            backdrop_row(
                ui,
                "Readability",
                "How glyphs stay readable over the backdrop",
                360.0,
                |ui, width| {
                    ui.allocate_ui_with_layout(
                        vec2(width, 28.0),
                        Layout::left_to_right(Align::Center),
                        |ui| {
                            ui.set_width(width);
                            crate::shared::readability_choices(
                                ui,
                                &mut s.appearance.backdrop_readability,
                                pic_on,
                                4,
                            );
                        },
                    );
                },
            );
            if s.appearance.backdrop_readability == BackdropReadability::Shadow {
                divider(ui);
                settings_colour_row(
                    ui,
                    "Shadow colour",
                    "Any shade under the glyphs",
                    &mut s.appearance.backdrop_shadow_color,
                );
            }
            if s.appearance.backdrop_readability == BackdropReadability::Stroke {
                divider(ui);
                settings_colour_row(
                    ui,
                    "Stroke colour",
                    "Any shade around the glyphs",
                    &mut s.appearance.backdrop_stroke_color,
                );
                divider(ui);
                backdrop_row(
                    ui,
                    "Stroke size",
                    "Outline width in pixels",
                    144.0,
                    |ui, _| {
                        crate::shared::stroke_size_chips(
                            ui,
                            &mut s.appearance.backdrop_stroke_size,
                            crate::shared::ColourStyle::Settings,
                        );
                    },
                );
            }
        });
    });
    note(
        ui,
        "Applies behind every page. Split view can share one backdrop or set each pane separately.",
    );
}

fn cutout_images(ui: &mut Ui, cx: &Scope, s: &mut Settings, formats: crate::documents::Formats) {
    let cutout = s.paper.blend
        && s.paper.mode == PaperMode::Transparent
        && (formats.pdf || formats.epub || formats.comic);
    if cutout {
        rows(ui, cx, Applies::Always, "Cutout images", |r| {
            crate::shared::cutout_rows(formats, &mut s.appearance, |label, hint, value| {
                r.always(|ui| {
                    row(ui, label, hint, |ui| {
                        crate::shared::cutout_chips(ui, value, label);
                    });
                });
            });
        });
    }
}

fn paper(r: &mut Rows<'_>, s: &mut Settings) {
    let p = &mut s.paper;
    r.always(|ui| {
        let hint = "Blend pages with the theme; off draws them as printed";
        switch_row(ui, "Blend mode", hint, &mut p.blend);
    });
    r.always(|ui| {
        let hint = "Mode 1 blends pages with their paper; Mode 2 floats text on the backdrop";
        row(ui, "Mode", hint, |ui| {
            ui.add_enabled_ui(p.blend, |ui| {
                // Right to left: the last option is drawn first.
                let modes = [
                    (PaperMode::Transparent, "Mode 2"),
                    (PaperMode::Immerse, "Mode 1"),
                ];
                for (mode, label) in modes {
                    ui.selectable_value(&mut p.mode, mode, label);
                }
            });
        });
    });
    r.always(|ui| {
        row(ui, "Detection", "Where the paper colour is read", |ui| {
            ui.add_enabled_ui(p.blend && p.mode == PaperMode::Immerse, |ui| {
                // Right to left: the last option is drawn first.
                let options = [
                    (PaperArea::Edges, "Edges"),
                    (PaperArea::WholePage, "Whole page"),
                ];
                for (area, label) in options {
                    ui.selectable_value(&mut p.area, area, label);
                }
            });
        });
    });
}

/// Touching panes hide corners and shadows, so picking one opens a gap.
const EDGE_HINT: &str = "Shows between panes; picking it opens a gap if they touch";

fn pane_look(r: &mut Rows<'_>, w: &mut PaneLook) {
    r.always(|ui| {
        row(ui, "Outline thickness", "Zero hides the outline", |ui| {
            ui.spacing_mut().slider_width = 140.0;
            ui.add(
                egui::Slider::new(&mut w.outline_width, 0.0..=8.0)
                    .step_by(1.0)
                    .fixed_decimals(0)
                    .suffix(" px"),
            );
        });
    });
    r.always(|ui| {
        row(ui, "Outline colour", "The focused pane's outline", |ui| {
            outline_colours(ui, &mut w.outline_color, &mut w.outline_custom);
        });
    });
    r.always(|ui| {
        row(ui, "Space around and between panes", "", |ui| {
            ui.spacing_mut().slider_width = 140.0;
            ui.add(
                egui::Slider::new(&mut w.gap, 0.0..=24.0)
                    .step_by(1.0)
                    .fixed_decimals(0)
                    .suffix(" px"),
            );
        });
    });
    r.always(|ui| {
        row(ui, "Corners", EDGE_HINT, |ui| {
            // Right to left: the last option is drawn first.
            for (corners, label) in [(Corners::Rounded, "Rounded"), (Corners::Square, "Square")] {
                if ui
                    .add(Button::selectable(w.corners == corners, label))
                    .clicked()
                {
                    w.corners = corners;
                    if w.rounded() {
                        w.make_room();
                    }
                }
            }
        });
    });
    r.always(|ui| {
        let was = w.shadow;
        switch_row(ui, "Pane drop shadow", EDGE_HINT, &mut w.shadow);
        if w.shadow && !was {
            w.make_room();
        }
    });
}

/// Laid out right to left: the custom picker, then the palette.
fn outline_colours(ui: &mut Ui, choice: &mut Swatch, custom: &mut Rgb) {
    let t = Tokens::get(ui.ctx());
    ui.spacing_mut().item_spacing.x = 6.0;
    if crate::shared::custom_color_button_labeled_in(
        ui,
        custom,
        "Outline colour",
        settings_popup_owner(),
    ) {
        *choice = Swatch::Custom;
    }
    for c in Swatch::PALETTE.into_iter().rev() {
        let fill = c.rgb(*custom).map_or(t.accent, theme::color);
        let label = c.label();
        if crate::shared::swatch_dot(ui, fill, *choice == c, true, label, label) {
            *choice = c;
        }
    }
}

/// The Library panel's click choices, in the tab's order.
const LIBRARY_CLICKS: [(LibraryClick, &str, &str); 3] = [
    (
        LibraryClick::Replace,
        "Open in focused pane",
        "The book replaces what the focused pane shows.",
    ),
    (
        LibraryClick::Split,
        "Open as a new split",
        "The book opens in a new pane beside the focused one.",
    ),
    (
        LibraryClick::DragOnly,
        "Do nothing",
        "Books open by dragging them onto a pane, or with Enter.",
    ),
];

/// The History steps switcher's choices, in the tab's order.
const HISTORY_REACH: [(HistoryReach, &str); 2] = [
    (HistoryReach::RoutesAndBooks, "Routes and books"),
    (HistoryReach::Routes, "Routes only"),
];

fn panes(ui: &mut Ui, s: &mut Settings, cx: &Scope) {
    let w = &mut s.workspace;
    section(ui, "Pane focus");
    group(ui, |ui| {
        let hint = "Hover: the pointer over a pane focuses it; Click: only a press does";
        row(ui, "Focus a pane by", hint, |ui| {
            ui.set_max_width(crate::shared::segments_width(ui, &["Click", "Hover"]));
            crate::shared::segments(
                ui,
                &mut w.pane_focus,
                &[PaneFocus::Click, PaneFocus::Hover],
                2,
                |focus| {
                    let name = match focus {
                        PaneFocus::Click => "Click",
                        PaneFocus::Hover => "Hover",
                    };
                    (None, name)
                },
            );
        });
    });
    section(ui, "Library panel");
    group(ui, |ui| {
        for (i, (choice, title, detail)) in LIBRARY_CLICKS.into_iter().enumerate() {
            if i > 0 {
                divider(ui);
            }
            if choice_row(ui, title, detail, w.library_click == choice) {
                w.library_click = choice;
            }
        }
    });
    let page = "The Library page follows this too; with Do nothing it opens in the focused pane.";
    note(ui, page);
    section(ui, "Library page");
    group(ui, |ui| {
        let hint = "Pin single- and multi-book sessions at the front of the Library";
        row(ui, "Recent sessions", hint, |ui| {
            let mut count = f32::from(w.recent_sessions);
            let max = f32::from(mareader_settings::MAX_PINNED_SESSIONS);
            let show = |v: f32| match v.round() as u8 {
                0 => "Off".to_owned(),
                n => n.to_string(),
            };
            crate::shared::stepper(ui, &mut count, 0.0..=max, 1.0, show, "recent sessions");
            w.recent_sessions = count.round().clamp(0.0, max) as u8;
        });
    });
    section(ui, "Back and forward");
    group(ui, |ui| {
        let hint = "Routes only: Back and forward move between Library, Dictionary and Space";
        row(ui, "History steps", hint, |ui| {
            // Right to left, so the choices read in the tab's order.
            let mut reach = w.history_reach;
            for (choice, name) in HISTORY_REACH.into_iter().rev() {
                ui.selectable_value(&mut reach, choice, name);
            }
            w.history_reach = reach;
        });
    });
    section(ui, "Floating windows at the edge");
    group(ui, |ui| {
        for (i, (choice, title, detail)) in [
            (EdgeParking::Off, "Off", "Keep floating windows on screen"),
            (
                EdgeParking::Sliver,
                "Window edge",
                "Leave part of the window visible",
            ),
            (
                EdgeParking::Tab,
                "Edge tab",
                "Show a labeled tab at the edge",
            ),
        ]
        .into_iter()
        .enumerate()
        {
            if i > 0 {
                divider(ui);
            }
            if choice_row(ui, title, detail, w.edge_parking == choice) {
                w.edge_parking = choice;
            }
        }
    });
    let title = "Split pane appearance";
    rows(ui, cx, Applies::Split, title, |r| pane_look(r, &mut w.look));
    rows(ui, cx, Applies::Always, "Pane themes", |r| {
        r.always(|ui| {
            let hint = "While split, each pane keeps its own colour; grain stays shared";
            let label = "Independent theme for each pane";
            switch_row(ui, label, hint, &mut w.independent_themes);
        });
        // Only means something once each pane has its own theme.
        if w.independent_themes {
            r.always(|ui| {
                let hint = "Off: each pane keeps its own mode too";
                let label = "Light, Dark and Dim change every pane";
                switch_row(ui, label, hint, &mut w.shared_base_mode);
            });
        }
        r.always(|ui| {
            let hint = "While split, each pane keeps its own overlay and dials";
            let label = "Independent overlays for each pane";
            switch_row(ui, label, hint, &mut w.independent_overlays);
        });
    });
    // Text settings reach books and AI pages; other PDFs don't need it.
    rows(ui, cx, Applies::SplitWithText, "Pane text", |r| {
        r.always(|ui| {
            let hint = "While split, the Fonts tab changes only the focused pane";
            let label = "Independent text for each pane";
            switch_row(ui, label, hint, &mut w.independent_text);
        });
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use mareader_engine::scope::Shown;
    use mareader_engine::settings::Tab;

    #[test]
    fn epub_visibility_follows_focus_and_manual_split_choice() {
        let formats = crate::documents::Formats {
            epub: true,
            ..Default::default()
        };
        let pdf = Scope {
            focused: Shown::Pdf,
            split: true,
            ..Scope::default()
        };
        assert_eq!(epub_visibility(&pdf, formats, None), (true, false));
        assert_eq!(epub_visibility(&pdf, formats, Some(true)), (true, true));
        let book = Scope {
            focused: Shown::Book { stream: true },
            ..pdf
        };
        assert_eq!(epub_visibility(&book, formats, None), (true, true));
        assert_eq!(epub_visibility(&book, formats, Some(false)), (true, false));
        let alone = Scope {
            split: false,
            ..pdf
        };
        assert_eq!(epub_visibility(&alone, formats, Some(true)), (false, false));
        let alone_book = Scope {
            split: false,
            ..book
        };
        assert_eq!(
            epub_visibility(&alone_book, formats, Some(false)),
            (false, true)
        );
        assert_eq!(
            epub_visibility(&pdf, crate::documents::Formats::default(), Some(true)),
            (false, false)
        );
    }

    #[test]
    fn the_window_grows_with_the_app_past_mareader_s_640() {
        let tall = window_size(vec2(1600.0, 1100.0));
        assert!(tall.y > 900.0 && tall.x > 700.0, "{tall:?}");
        assert_eq!(window_size(vec2(5000.0, 5000.0)), MAX_SIZE);
        let small = window_size(vec2(500.0, 400.0));
        assert!(small.x < 500.0 && small.y < 400.0, "{small:?}: it fits");
    }

    #[test]
    fn backdrop_thumbnails_follow_the_visible_settings_page() {
        let mut window = SettingsWindow::default();
        assert!(!window.backdrop_picker_visible());
        window.open = true;
        window.tab = Tab::Appearance;
        assert!(window.backdrop_picker_visible());
        window.query = "lake".to_owned();
        assert!(!window.backdrop_picker_visible());
        window.query.clear();
        window.tab = Tab::ReadAloud;
        assert!(!window.backdrop_picker_visible());
    }
}
