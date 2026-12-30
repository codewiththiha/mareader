//! The auto-hiding title bar, kept open by the pin or its popups.

use crate::shared::drag_gate::DragGate;
mod page_menu;

use egui::text::{LayoutJob, TextWrapping};
use egui::{
    Align, Button, Context, Id, Layout, Rect, RichText, Sense, Ui, UiBuilder, Vec2, pos2, vec2,
};
use mareader_appearance::{Appearance, Preset};
use mareader_library::{ShelfId, View};
use mareader_settings::{AppearanceMenuStyle, Catalog};

use crate::backdrop::Backdrop;
use crate::gpu::{Gpu, Look, Reach};
use crate::icons::Icon;
use crate::keymap;
use crate::library::menu as library_menu;
use crate::library::{add, crumbs, search};
use crate::motion;
use crate::platform::Platform;
use crate::shared::engine;
use crate::shared::{self, CaptionStyle};
use crate::theme::{self, TITLE_BAR_H, Tokens};
use crate::ui_command::{Commands, Sent, UiCommand, WindowCommand};
use crate::view_menu::{self, MenuContext, Tool};
use crate::z_order::{self, Tier};
use crate::zoom::ZoomState;
use mareader_engine::command::{Command, Independence};
use mareader_engine::library::{Crumb, Field};
use mareader_engine::opds::Action as OpdsAction;
use mareader_engine::opds::Crumb as OpdsCrumb;
use mareader_engine::pane::ViewMode;
use mareader_engine::route::Route;

/// How long the bar stays after the pointer leaves the band.
pub const HIDE_GRACE: f64 = 0.4;
pub const FADE: f32 = 0.2;
/// Appearance flyout inset from the window's right edge.
pub const FLYOUT_MARGIN: f32 = 8.0;
pub const APPEARANCE_POPOVER: &str = "appearance-popover";
pub const DICTIONARY_MENU: &str = "dictionary-page-menu";
/// A toolbar button and the gap after it.
const TOOL_W: f32 = 40.0;
/// Width the title keeps before tools fold into the menu.
const TITLE_ROOM: f32 = 160.0;
/// The library's search field: its widest and its narrowest.
const SEARCH_W: f32 = 380.0;
const SEARCH_MIN: f32 = 140.0;

/// What the bar needs from the app this frame.
pub struct BarContext<'a> {
    pub title: &'a str,
    /// Whether this page's bar is pinned. The settings own it.
    pub pinned: bool,
    pub platform: Platform,
    /// The sidebar's width: the band starts after it.
    pub left_inset: f32,
    pub maximized: bool,
    /// No captions or traffic lights in full screen.
    pub fullscreen: bool,
    /// The row starts after the platform's leading room (macOS's lights).
    pub gutter: bool,
    /// The look the popover edits: the active pane's, or the window's.
    pub appearance: &'a Appearance,
    /// Which layout the Appearance popover opens in.
    pub appearance_menu: AppearanceMenuStyle,
    /// Every preset, built-ins first, and the user's own among them.
    pub presets: &'a [Preset],
    pub user_presets: &'a [Preset],
    /// Lets the popover draw preset cards as real pages.
    pub gpu: Option<&'a Gpu>,
    /// What shows behind the bar: glass, a tint or a solid fill.
    pub backdrop: &'a Backdrop,
    /// Backdrop pictures for the Appearance popover.
    pub pics: &'a [crate::backdrops::MenuPic],
    /// Which formats stand open, for the popover's cutout rows.
    pub formats: crate::documents::Formats,
    /// PDF colours is Transparent, for the popover's PDF-pages row.
    pub transparent: bool,
    pub can_go_back: bool,
    pub can_go_forward: bool,
    /// The route's own controls.
    pub page: BarPage<'a>,
}

/// What sets each route's bar apart.
pub enum BarPage<'a> {
    Reader(ReaderBar),
    Library(LibraryBar<'a>),
    Dictionary,
    /// Space's bar: the library, the dictionary, and Space itself.
    Space(SpaceBar),
    /// One online catalog's shelves.
    Opds(OpdsBar),
}

/// What Space's bar carries: its rail's state and filter state.
pub struct SpaceBar {
    /// The hub has no rail, so no toggle.
    pub hub: bool,
    /// The sidebar stands beside the bar: open, or kept open.
    pub open: bool,
    /// A non-default filter narrows the room.
    pub filtered: bool,
}

/// What the Opds bar carries: its trail, its catalog, and its search.
pub struct OpdsBar {
    /// This catalog's stops in route history, oldest first.
    pub trail: Vec<OpdsCrumb>,
    /// The catalog being browsed, when it is still saved.
    pub catalog: Option<Catalog>,
    /// Its id, so the search draft clears between catalogs.
    pub catalog_id: String,
    /// Whether the open feed advertises search.
    pub can_search: bool,
}

/// Rail, folding tools and the overflow menu act on the panes.
pub struct ReaderBar {
    /// The open rail's header owns Back, Forward and the sidebar toggle.
    pub rail_open: bool,
    /// The per-pane modes; offered only while the workspace is split.
    pub independence: Option<Independence>,
    /// The active document's zoom, for the menu's zoom row.
    pub zoom: Option<ZoomState>,
    pub mode: Option<ViewMode>,
    /// Whether the active pane auto-scrolls, if it shows a document.
    pub auto_scroll: Option<bool>,
    /// Whether a book reads aloud, once the active pane shows one.
    pub aloud: Option<bool>,
    /// The ink dial, offered while the active pane shows a book.
    pub ink: Option<f32>,
    /// The popover's text dials, offered while the active pane shows a book.
    pub text: Option<mareader_engine::appearance_menu::QuickText>,
    /// The floating Dictionary shows, so its button is pressed.
    pub dictionary: bool,
}

/// The shelf has no rail, panes or page: View options and Appearance.
pub struct LibraryBar<'a> {
    pub view: &'a View,
    /// The grid's automatic column count, for the menu's stepper.
    pub auto_columns: u8,
    /// Number of recent reading sessions pinned at the front (`0` hides).
    pub recent_sessions: u8,
    /// The way up from the open shelf; empty at the top level.
    pub trail: Vec<Crumb>,
    pub renaming: Option<ShelfId>,
    /// The search field, centred where the reader's title sits.
    pub search: Field,
    /// Where the search bar's plus adds: the shelf open, if any.
    pub here: crate::library::add::Here<'a>,
    /// The AI is organizing: the menu can't start another run.
    pub organizing: bool,
    /// How far a stopped run got: the menu offers to resume it.
    pub paused: Option<String>,
}

/// Foldable tools, rightmost first; Settings and the pin live in the menu.
fn tools() -> [Tool; 1] {
    [Tool {
        icon: Icon::Search,
        label: "Search",
        command: Sent::Ui(UiCommand::ShowSearch),
    }]
}

/// Whether Dictionary keeps its button, then how many tools fit.
fn fitting(bar: &BarContext<'_>, reader: &ReaderBar, row_width: f32) -> (bool, usize) {
    let lead = if reader.rail_open {
        TOOL_W
    } else {
        4.0 * TOOL_W
    };
    let captions = match captions(bar) {
        Some(CaptionStyle::Windows) => 3.0 * 46.0 + 4.0,
        Some(CaptionStyle::Gnome) => 3.0 * 24.0 + 2.0 * 8.0 + 4.0,
        None => 0.0,
    };
    // Appearance and the menu never fold.
    let fixed = 2.0 * TOOL_W + 8.0;
    let room = row_width - lead - captions - fixed - TITLE_ROOM;
    // Dictionary, beside Library, folds last.
    let dictionary = room >= TOOL_W;
    let room = if dictionary { room - TOOL_W } else { room };
    let fit = ((room / TOOL_W).floor().max(0.0) as usize).min(tools().len());
    (dictionary, fit)
}

/// The reader's Dictionary, as the menu lists it once folded.
fn dictionary_tool() -> Tool {
    Tool {
        icon: Icon::Dictionary,
        label: "Dictionary",
        command: Sent::Ui(UiCommand::ShowDictionary),
    }
}

fn captions(bar: &BarContext<'_>) -> Option<CaptionStyle> {
    bar.platform.captions().filter(|_| !bar.fullscreen)
}

#[derive(Clone, Debug, Default)]
pub struct TitleBar {
    /// Never shows, hover or pin (distraction-free reading).
    pub chromeless: bool,
    /// Kept shown while set, as the find bar does, once shown.
    pub hold: bool,
    /// A page's own control in the band, which never calls the bar.
    pub quiet: Option<Rect>,
    shown: bool,
    left_at: Option<f64>,
    opacity: f32,
    /// The Opds search draft; it clears between catalogs.
    opds_search: String,
    opds_search_at: String,
}

impl TitleBar {
    /// Shows the bar as if hovered; it hides after the usual grace.
    pub fn reveal(&mut self) {
        self.shown = true;
    }

    /// How much of the bar showed last frame, 0 to 1; native buttons follow it.
    pub fn opacity(&self) -> f32 {
        self.opacity
    }

    pub fn visible(&self, pinned: bool) -> bool {
        !self.chromeless && (pinned || self.shown)
    }

    /// Where a page under the bar starts: below it only while pinned.
    pub fn page_top(&self, ctx: &Context, page: mareader_settings::Bar, pinned: bool) -> f32 {
        let top = ctx.content_rect().top();
        let under = pinned && !self.chromeless;
        let id = Id::unique(("titlebar-page-top", page));
        top + engine::follow_bool(ctx, id, under, motion::secs(ctx, FADE)) * TITLE_BAR_H
    }

    /// Where the hover band ends; nothing interactive should sit above it.
    pub fn band_bottom(&self, ctx: &Context) -> f32 {
        let top = ctx.content_rect().top();
        if self.chromeless {
            top
        } else {
            top + TITLE_BAR_H
        }
    }

    fn update_hover(&mut self, ctx: &Context, band: Rect) {
        let now = ctx.input(|i| i.time);
        let own = z_order::layer(Tier::WindowChrome, Id::unique("titlebar"));
        let at = crate::shared::bare_pointer(ctx, own);
        let calm = at.is_some_and(|p| self.quiet.is_some_and(|q| q.contains(p)));
        let inside = !calm && at.is_some_and(|p| band.contains(p));
        let held = self.hold
            || egui::Popup::is_any_open(ctx)
            || (self.shown && ctx.input(|i| i.pointer.any_down()));
        if inside {
            self.shown = true;
            self.left_at = None;
        } else if calm && !held {
            // On the page's own control the bar steps aside at once.
            self.shown = false;
            self.left_at = None;
        } else if self.shown && !held {
            let waited = now - *self.left_at.get_or_insert(now);
            if waited >= HIDE_GRACE {
                self.shown = false;
                self.left_at = None;
            } else {
                ctx.request_repaint_after(std::time::Duration::from_secs_f64(HIDE_GRACE - waited));
            }
        }
    }

    pub fn show(&mut self, ctx: &Context, bar: &BarContext<'_>, out: &mut Commands) {
        self.opacity = 0.0;
        if self.chromeless {
            return;
        }
        let screen = ctx.content_rect();
        // A window narrower than the rail leaves the bar no room.
        let left = (screen.left() + bar.left_inset).min(screen.right());
        let band = Rect::from_min_max(
            pos2(left, screen.top()),
            pos2(screen.right(), screen.top() + TITLE_BAR_H),
        );
        if band.width() <= 0.0 {
            return;
        }
        self.update_hover(ctx, band);
        let visible = self.visible(bar.pinned);
        let fade = engine::follow_bool(
            ctx,
            Id::unique("titlebar"),
            visible,
            motion::secs(ctx, FADE),
        );
        self.opacity = fade;
        if fade <= 0.0 {
            return;
        }
        // Our own fade below; egui's would stack on it.
        z_order::area(ctx, Tier::WindowChrome, Id::unique("titlebar"))
            .fade_in(false)
            .fixed_pos(band.min)
            .constrain(false)
            .interactable(visible)
            .show(ctx, |ui| {
                ui.set_opacity(fade);
                ui.set_min_size(band.size());
                let look = Look {
                    slot: 0,
                    reach: Reach::Below,
                    opacity: fade,
                };
                bar.backdrop.paint(ui, band, look);
                // Registered before the buttons so they win the pointer.
                let drag = ui.interact(
                    band,
                    Id::unique("titlebar-drag"),
                    Sense::CLICK | Sense::DRAG,
                );
                if visible && drag.double_clicked() {
                    out.push(Sent::Ui(UiCommand::Window(WindowCommand::ToggleMaximize)));
                } else if visible && drag.drag_started_primary() {
                    out.push(Sent::Ui(UiCommand::Window(WindowCommand::StartDrag)));
                }
                let live = visible;
                let mut row = band;
                // A docked rail hosts the lights instead.
                row.min.x += if bar.gutter {
                    bar.platform.leading_inset()
                } else {
                    8.0
                };
                if captions(bar) != Some(CaptionStyle::Windows) {
                    row.max.x -= 8.0;
                }
                row.max.x = row.max.x.max(row.min.x);
                let builder = UiBuilder::new()
                    .max_rect(row)
                    .layout(Layout::left_to_right(Align::Center));
                let mid = band.center().x;
                ui.scope_builder(builder, |ui| self.contents(ui, bar, live, mid, out));
            });
    }

    fn contents(
        &mut self,
        ui: &mut egui::Ui,
        bar: &BarContext<'_>,
        live: bool,
        mid: f32,
        out: &mut Commands,
    ) {
        // Window furniture animates before a click can move or close it.
        let _act = crate::icons::anim::announce(ui, crate::icons::anim::Act::Hover);
        let pinned = bar.pinned;
        let width = ui.max_rect().width();
        let ends = Id::unique("titlebar-trail-start");
        let end = ui.data(|d| d.get_temp::<f32>(ends));
        let ((lead_end, lead), (trail_start, trail)) =
            egui::Sides::new().height(TITLE_BAR_H).spacing(8.0).show(
                ui,
                |ui| leading(ui, bar, end, width),
                |ui| trailing(ui, bar, pinned, width),
            );
        ui.data_mut(|d| d.insert_temp(ends, trail_start));
        let mut field = Commands::new();
        match &bar.page {
            BarPage::Library(library) => {
                search_field(ui, library, (lead_end, trail_start), mid, &mut field)
            }
            BarPage::Opds(opds) => {
                if self.opds_search_at != opds.catalog_id {
                    self.opds_search_at = opds.catalog_id.clone();
                    self.opds_search.clear();
                }
                if opds.can_search {
                    opds_search_field(
                        ui,
                        &mut self.opds_search,
                        (lead_end, trail_start),
                        mid,
                        &mut field,
                    );
                } else {
                    title(ui, bar.title, lead_end, trail_start, mid)
                }
            }
            BarPage::Reader(_) | BarPage::Dictionary | BarPage::Space(_) => {
                title(ui, bar.title, lead_end, trail_start, mid)
            }
        }
        for c in lead.into_iter().chain(trail).chain(field).filter(|_| live) {
            out.push(c);
        }
    }
}

fn clicked(r: egui::Response, c: Sent) -> Option<Sent> {
    r.clicked().then_some(c)
}

/// Its right edge and clicks; `end` is last frame's trailing edge.
fn leading(
    ui: &mut egui::Ui,
    bar: &BarContext<'_>,
    end: Option<f32>,
    width: f32,
) -> (f32, Commands) {
    ui.spacing_mut().item_spacing.x = 4.0;
    let mut out = Commands::new();
    let rail_open = match &bar.page {
        BarPage::Reader(reader) => reader.rail_open,
        BarPage::Space(space) => space.open,
        _ => false,
    };
    if !rail_open {
        // Chevrons act on press, not hover.
        let back_keys = keymap::hint(ui.ctx(), bar.platform, &Sent::Engine(Command::NavigateBack));
        let r = shared::icon_button_on_press(
            ui,
            Icon::ChevronLeft,
            "Back",
            bar.can_go_back,
            back_keys.as_deref(),
        );
        out.extend(clicked(r, Sent::Engine(Command::NavigateBack)));
        let fwd_keys = keymap::hint(
            ui.ctx(),
            bar.platform,
            &Sent::Engine(Command::NavigateForward),
        );
        let r = shared::icon_button_on_press(
            ui,
            Icon::ChevronRight,
            "Forward",
            bar.can_go_forward,
            fwd_keys.as_deref(),
        );
        out.extend(clicked(r, Sent::Engine(Command::NavigateForward)));
    }
    let keys = keymap::hint(ui.ctx(), bar.platform, &Sent::Ui(UiCommand::ShowDictionary));
    let dictionary = |ui: &mut egui::Ui, label: &str, on: bool| {
        let r = shared::icon_button_keyed(ui, Icon::Dictionary, label, on, keys.as_deref());
        clicked(r, Sent::Ui(UiCommand::ShowDictionary))
    };
    match &bar.page {
        BarPage::Reader(reader) => {
            if !reader.rail_open {
                let r = shared::icon_button(ui, Icon::Sidebar, "Toggle sidebar", false);
                out.extend(clicked(r, Sent::Ui(UiCommand::ToggleSidebar)));
            }
            let r = shared::icon_button(ui, Icon::Library, "Library", false);
            out.extend(clicked(r, Sent::Ui(UiCommand::ShowLibrary)));
            if fitting(bar, reader, width).0 {
                out.extend(dictionary(ui, "Dictionary", reader.dictionary));
            }
        }
        BarPage::Dictionary => {
            let r = shared::icon_button(ui, Icon::Library, "Library", false);
            out.extend(clicked(r, Sent::Ui(UiCommand::ShowLibrary)));
            out.extend(dictionary(ui, "Dictionary", true));
        }
        BarPage::Opds(opds) => {
            let r = shared::icon_button(ui, Icon::Library, "Library", false);
            out.extend(clicked(r, Sent::Ui(UiCommand::ShowLibrary)));
            out.extend(dictionary(ui, "Dictionary", false));
            opds_crumbs(ui, opds, &mut out);
        }
        BarPage::Space(space) => {
            if !space.open && !space.hub {
                let r = shared::icon_button(ui, Icon::Sidebar, "Toggle sidebar", false);
                if space.filtered {
                    let t = Tokens::get(ui.ctx());
                    ui.painter().circle_filled(
                        egui::pos2(r.rect.right() - 5.0, r.rect.top() + 5.0),
                        3.0,
                        t.accent,
                    );
                }
                out.extend(clicked(r, Sent::Ui(UiCommand::ToggleSidebar)));
            }
            let r = shared::icon_button(ui, Icon::Library, "Library", false);
            out.extend(clicked(r, Sent::Ui(UiCommand::ShowLibrary)));
            out.extend(dictionary(ui, "Dictionary", false));
            out.extend(page_menu::space(ui, page_menu::SPACE, true, Route::Space));
        }
        BarPage::Library(library) => {
            out.extend(dictionary(ui, "Dictionary", false));
            out.extend(page_menu::space(ui, page_menu::SPACE, false, Route::Space));
            // At the root, Home yields before colliding with trailing icons.
            let fit =
                library.trail.len() > 1 || end.is_none_or(|end| end - ui.cursor().min.x >= 52.0);
            if fit {
                let room = end.map(|end| end - ui.cursor().min.x - SEARCH_MIN - 24.0);
                crumbs::show(ui, &library.trail, library.renaming, room, &mut out);
            }
        }
    }
    (ui.min_rect().right(), out)
}

/// Laid out right to left. Returns its left edge and what was clicked.
fn trailing(ui: &mut egui::Ui, bar: &BarContext<'_>, pinned: bool, width: f32) -> (f32, Commands) {
    ui.spacing_mut().item_spacing.x = 4.0;
    let mut out = Commands::new();
    if let Some(style) = captions(bar) {
        let (w, gap) = match style {
            CaptionStyle::Windows => (3.0 * 46.0, 0.0),
            CaptionStyle::Gnome => (3.0 * 24.0 + 2.0 * 8.0, 8.0),
        };
        let size = vec2(w, ui.available_height());
        let caption =
            ui.allocate_ui_with_layout(size, Layout::left_to_right(Align::Center), |ui| {
                ui.spacing_mut().item_spacing.x = gap;
                shared::captions(ui, style, bar.maximized)
            });
        out.extend(caption.inner.map(|w| Sent::Ui(UiCommand::Window(w))));
        ui.add_space(4.0);
    }
    let tools = tools();
    // Search stays in the title bar with a docked rail.
    let tools: &[Tool] = match &bar.page {
        BarPage::Reader(_) => &tools,
        _ => &[],
    };
    let (dictionary, fit) = match &bar.page {
        BarPage::Reader(reader) => fitting(bar, reader, width),
        BarPage::Library(_) | BarPage::Dictionary | BarPage::Space(_) | BarPage::Opds(_) => {
            (true, 0)
        }
    };
    let (shown, folded) = tools.split_at(fit.min(tools.len()));
    let mut folded = folded.to_vec();
    if !dictionary {
        folded.push(dictionary_tool());
    }
    // The end slot is the route's menu; Appearance stays put.
    match &bar.page {
        BarPage::Reader(reader) => {
            let menu = MenuContext {
                folded: &folded,
                fullscreen: bar.fullscreen,
                platform: bar.platform,
                zoom: reader.zoom,
                mode: reader.mode,
                auto_scroll: reader.auto_scroll,
                aloud: reader.aloud,
                pinned,
            };
            view_menu::button(ui, &menu, &mut out);
        }
        BarPage::Library(library) => {
            library_menu::button(ui, library, pinned, bar.platform, &mut out);
        }
        // The page's own choices sit on it; the menu keeps the pin.
        BarPage::Dictionary | BarPage::Space(_) | BarPage::Opds(_) => {
            page_menu::show(ui, bar, &mut out)
        }
    }
    appearance_button(ui, bar, &mut out);
    if !matches!(bar.page, BarPage::Reader(_)) {
        // The reader's sits in its menu; these pages have no other way.
        let keys = keymap::hint(ui.ctx(), bar.platform, &Sent::Ui(UiCommand::ShowSettings));
        let r = shared::icon_button_keyed(ui, Icon::Settings, "Settings", false, keys.as_deref());
        out.extend(clicked(r, Sent::Ui(UiCommand::ShowSettings)));
        return (ui.min_rect().left(), out);
    }
    for tool in shown {
        let keys = keymap::hint(ui.ctx(), bar.platform, &tool.command);
        let r = shared::icon_button_keyed(ui, tool.icon, tool.label, false, keys.as_deref());
        out.extend(clicked(r, tool.command.clone()));
    }
    (ui.min_rect().left(), out)
}

/// A title bar menu that rests at the window's edge, as Appearance does: no gap
/// under the bar, [`FLYOUT_MARGIN`] in from the side, and no shadow.
///
/// Pair it with [`shared::popup::show_title_menu_from`] and the button's rect.
pub fn edge_menu<'a>(ui: &egui::Ui, r: &egui::Response, id: Id) -> egui::Popup<'a> {
    let screen = ui.ctx().content_rect();
    let hang = pos2(screen.right() - FLYOUT_MARGIN, screen.top() + TITLE_BAR_H);
    let mut frame = egui::Frame::popup(ui.style());
    frame.shadow = egui::Shadow::NONE;
    egui::Popup::from_toggle_button_response(r)
        .id(id)
        .sense(crate::shared::POPUP_SENSE)
        .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
        .at_position(hang)
        .align(egui::RectAlign::BOTTOM_END)
        // An edge flyout never changes sides.
        .align_alternatives(&[])
        .gap(0.0)
        .frame(frame)
}

/// Toggles the Appearance popover, which edits the look live.
fn appearance_button(ui: &mut egui::Ui, bar: &BarContext<'_>, out: &mut Commands) {
    let id = Id::unique(APPEARANCE_POPOVER);
    let open = egui::Popup::is_id_open(ui.ctx(), id);
    let r = shared::icon_button(ui, Icon::Appearance, "Appearance", open);
    eprintln!(
        "appearance toggle clicked={} id={:?} response={:?}",
        r.clicked(),
        id,
        r.id
    );
    // Opens animating from the icon, rests at the side. Nested popups own their
    // clicks; the flyout closes only for a click outside every popup surface.
    let popup = edge_menu(ui, &r, id).close_behavior(egui::PopupCloseBehavior::IgnoreClicks);
    let shown = shared::popup::show_title_menu_from(popup, r.interact_rect, |ui| {
        let reader = match &bar.page {
            BarPage::Reader(reader) => Some(reader),
            BarPage::Library(_) | BarPage::Dictionary | BarPage::Space(_) | BarPage::Opds(_) => {
                None
            }
        };
        let cx = crate::appearance_menu::MenuContext {
            current: bar.appearance,
            independence: reader.and_then(|r| r.independence),
            presets: bar.presets,
            user: bar.user_presets,
            gpu: bar.gpu,
            ink: reader.and_then(|r| r.ink),
            text: reader.and_then(|r| r.text),
            // The shelf has no page to texture.
            overlay: reader.is_some(),
            pics: bar.pics,
            formats: bar.formats,
            transparent: bar.transparent,
        };
        match bar.appearance_menu {
            AppearanceMenuStyle::Classic => crate::appearance_menu::show(ui, &cx, out),
            AppearanceMenuStyle::DialDeck => crate::dial_deck::show(ui, &cx, out),
        }
    });
    eprintln!(
        "appearance shown={} open={} colour={}",
        shown.is_some(),
        egui::Popup::is_id_open(ui.ctx(), id),
        crate::shared::feedback::custom_color_popup_open(ui.ctx())
    );
    if let Some(inner) = shown {
        let on_popup = ui.ctx().pointer_interact_pos().is_some_and(|pos| {
            ui.ctx().layer_id_at(pos).is_some_and(|layer| {
                layer.order == egui::Order::Tooltip || egui::Popup::is_id_open(ui.ctx(), layer.id)
            })
        });
        eprintln!(
            "appearance click elsewhere={} on_popup={} pointer={:?}",
            inner.response.clicked_elsewhere(),
            on_popup,
            ui.ctx().pointer_interact_pos()
        );
        if inner.response.clicked_elsewhere() && !on_popup {
            egui::Popup::close_id(ui.ctx(), id);
        }
    }
    if !open && !egui::Popup::is_id_open(ui.ctx(), id) {
        crate::appearance_menu::forget_draft(ui.ctx());
        crate::dial_deck::forget_draft(ui.ctx());
    }
}

/// Centred in its bar like a title, narrowed to the gap.
fn search_field(
    ui: &mut egui::Ui,
    library: &LibraryBar<'_>,
    (lead_end, trail_start): (f32, f32),
    mid: f32,
    out: &mut Commands,
) {
    const PAD: f32 = 12.0;
    let gap = trail_start - lead_end - 2.0 * PAD;
    if gap < SEARCH_MIN {
        return;
    }
    // The plus and its two gaps, so the field leaves the room it needs.
    let seat = Tokens::get(ui.ctx()).control + 20.0;
    let room = gap - seat;
    let w = gap
        .min(SEARCH_W)
        .min(if room >= SEARCH_MIN { room } else { gap });
    let centred = mid - w / 2.0;
    let lo = lead_end + PAD;
    let hi = (trail_start - seat - w).max(lo);
    let x = centred.min(hi).max(lo);
    let y = ui.max_rect().center().y;
    let rect = Rect::from_min_size(pos2(x, y - 15.0), vec2(w, 30.0));
    search::field(ui, rect, &library.search, out);
    add_button(ui, library.here, rect, trail_start, out);
}

/// The plus beside the search field: the shelf's add menu, always in reach.
fn add_button(
    ui: &mut egui::Ui,
    here: add::Here<'_>,
    field: Rect,
    trail_start: f32,
    out: &mut Commands,
) {
    let t = Tokens::get(ui.ctx());
    let size = Vec2::splat(t.control);
    let left = field.right() + 8.0;
    if left + size.x > trail_start - 12.0 {
        return;
    }
    let rect = Rect::from_min_size(pos2(left, field.center().y - size.y / 2.0), size);
    let builder = UiBuilder::new()
        .max_rect(rect)
        .layout(Layout::left_to_right(Align::Center));
    let mut child = ui.new_child(builder);
    let id = Id::unique(add::ADD_MENU).with("search-bar");
    let open = egui::Popup::is_id_open(ui.ctx(), id);
    let _act = crate::icons::anim::announce(&child, crate::icons::anim::Act::Click);
    let resp = shared::icon_button(&mut child, Icon::Plus, "Add books…", open);
    add::menu(&resp, id, here, &t, out);
}

/// The catalog trail: the catalog's name down to the open feed.
fn opds_crumbs(ui: &mut Ui, opds: &OpdsBar, out: &mut Commands) {
    let trail = &opds.trail;
    if trail.is_empty() {
        return;
    }
    ui.spacing_mut().item_spacing.x = 2.0;
    let t = Tokens::get(ui.ctx());
    let last = trail.len() - 1;
    let folded = trail.len() > 4;
    let shown: Vec<usize> = if folded {
        vec![0, last - 1, last]
    } else {
        (0..trail.len()).collect()
    };
    for (n, &at) in shown.iter().enumerate() {
        if n > 0 {
            if folded && n == 1 {
                ui.label(RichText::new("…").color(t.muted));
                ui.add(Icon::ChevronRight.image(ui, 14.0).tint(t.muted));
            } else {
                ui.add(Icon::ChevronRight.image(ui, 14.0).tint(t.muted));
            }
        }
        let crumb = &trail[at];
        if at == last {
            opds_current_crumb(ui, opds, crumb, out);
        } else {
            let label = crumb_label(crumb);
            let r = opds_crumb_button(ui, &label, false).on_hover_text(&crumb.title);
            shared::name(&r, &format!("Go back to {}", crumb.title));
            if r.clicked() {
                for _ in 0..crumb.back {
                    out.push(Sent::Engine(Command::NavigateBack));
                }
            }
        }
    }
}

/// A crumb's words, with its page when the feed numbers pages.
fn crumb_label(crumb: &OpdsCrumb) -> String {
    if crumb.page > 0 {
        format!("{} \u{00b7} Page {}", crumb.title, crumb.page)
    } else {
        crumb.title.clone()
    }
}

/// One crumb in the trail; the open feed reads strong.
fn opds_crumb_button(ui: &mut Ui, name: &str, current: bool) -> egui::Response {
    let t = Tokens::get(ui.ctx());
    let text = match current {
        true => RichText::new(name).font(theme::medium(13.0)).color(t.ink),
        false => RichText::new(name).color(t.muted),
    };
    ui.scope(|ui| {
        ui.set_max_width(150.0);
        ui.add(Button::new(text).truncate().frame_when_inactive(false))
    })
    .inner
}

/// The open feed's crumb: a menu to reload, change catalog, or leave.
fn opds_current_crumb(ui: &mut Ui, opds: &OpdsBar, crumb: &OpdsCrumb, out: &mut Commands) {
    let menu = Id::unique("opds-crumb-menu");
    let t = Tokens::get(ui.ctx());
    let open = egui::Popup::is_id_open(ui.ctx(), menu);
    let name = RichText::new(crumb_label(crumb))
        .font(theme::medium(13.0))
        .color(t.ink);
    let mark = Icon::ChevronDown.image(ui, 11.0).tint(t.muted);
    let r = ui
        .scope(|ui| {
            ui.set_max_width(166.0);
            let button = Button::new((name, mark)).truncate();
            ui.add(button.frame_when_inactive(open).selected(open))
        })
        .inner
        .on_hover_text(&crumb.title);
    shared::name(&r, &format!("{} options", crumb.title));
    let popup = egui::Popup::from_toggle_button_response(&r)
        .id(menu)
        .sense(shared::POPUP_SENSE)
        .close_behavior(egui::PopupCloseBehavior::CloseOnClick)
        .align(egui::RectAlign::BOTTOM_START)
        .gap(6.0)
        .width(200.0);
    shared::popup::show(popup, |ui| {
        shared::menu_style(ui, 200.0);
        if shared::menu_row(ui, Icon::Rescan, "Reload", None, false).clicked()
            && let Some(catalog) = &opds.catalog
        {
            let url = if crumb.url.is_empty() {
                catalog.url.clone()
            } else {
                crumb.url.clone()
            };
            out.push(Sent::Engine(Command::Opds(OpdsAction::FetchFeed {
                catalog: catalog.clone(),
                url,
            })));
        }
        if shared::menu_row(ui, Icon::Download, "Online catalogs", None, false).clicked() {
            out.push(Sent::Engine(Command::Opds(OpdsAction::ShowCatalogs)));
        }
        if shared::menu_row(ui, Icon::Library, "Back to library", None, false).clicked() {
            out.push(Sent::Engine(Command::ShowRoute(Route::Library)));
        }
        crate::shared::close_on_key(ui);
    });
}

/// The catalog search field, centred where the library's sits.
fn opds_search_field(
    ui: &mut Ui,
    draft: &mut String,
    (lead_end, trail_start): (f32, f32),
    mid: f32,
    out: &mut Commands,
) {
    const PAD: f32 = 12.0;
    let gap = trail_start - lead_end - 2.0 * PAD;
    if gap < SEARCH_MIN {
        return;
    }
    let w = gap.min(SEARCH_W);
    let x = (mid - w / 2.0).clamp(lead_end + PAD, (trail_start - PAD - w).max(lead_end + PAD));
    let y = ui.max_rect().center().y;
    let rect = Rect::from_min_size(pos2(x, y - 15.0), vec2(w, 30.0));
    let id = Id::unique("opds-search");
    // Enter fires before the field draws, or focus surrender hides it.
    if ui.memory(|m| m.has_focus(id))
        && ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Enter))
    {
        let query = draft.trim().to_owned();
        if !query.is_empty() {
            out.push(Sent::Engine(Command::Opds(OpdsAction::Search(query))));
        }
    }
    ui.scope_builder(UiBuilder::new().max_rect(rect), |ui| {
        shared::input(draft)
            .id(id)
            .icon(Icon::Search)
            .hint("Search in OPDS Catalog\u{2026}")
            .label("Search in OPDS Catalog")
            .clearable(true)
            .pill()
            .width(rect.width())
            .height(rect.height())
            .text_size(13.0)
            .show(ui)
    });
}

/// Centred on the bar it sits in, which starts after the rail, else in the
/// gap, truncated.
fn title(ui: &egui::Ui, text: &str, lead_end: f32, trail_start: f32, mid: f32) {
    const PAD: f32 = 12.0;
    let gap = (trail_start - lead_end - 2.0 * PAD).max(0.0);
    if gap < 48.0 || text.is_empty() {
        return;
    }
    let t = Tokens::get(ui.ctx());
    let mut job = LayoutJob::simple_singleline(text.to_owned(), theme::medium(13.0), t.ink);
    job.wrap = TextWrapping::truncate_at_width(gap);
    let galley = ui.painter().layout_job(job);
    let rect = ui.max_rect();
    let w = galley.size().x;
    let centred = mid - w / 2.0;
    let x = centred.clamp(lead_end + PAD, (trail_start - PAD - w).max(lead_end + PAD));
    let y = rect.center().y - galley.size().y / 2.0;
    let size = galley.size();
    ui.painter().galley(pos2(x, y), galley, t.ink);
    // Named in full for screen readers; hover only, so drags pass through.
    let at = Rect::from_min_size(pos2(x, y), size);
    let node = ui.interact(at, Id::unique("titlebar-title"), Sense::hover());
    node.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, text));
}
