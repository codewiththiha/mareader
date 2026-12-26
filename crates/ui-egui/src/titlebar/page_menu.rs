//! The pages beside the library: Space's button, and their shared menu.

use egui::Id;
use mareader_engine::command::Command;
use mareader_engine::route::Route;
use mareader_engine::space::Room;

use super::{BarContext, BarPage, DICTIONARY_MENU};
use crate::icons::Icon;
use crate::shared;
use crate::ui_command::{Commands, Sent};
use crate::view_menu;

/// The library bar's way into Space, and Space's active indicator.
pub(super) const SPACE: &str = "Space";
const MENU_W: f32 = 248.0;

/// Space's button: a click shows `to`, which `label` names; Space opens at
/// its hub.
pub(super) fn space(ui: &mut egui::Ui, label: &str, on: bool, to: Route) -> Option<Sent> {
    let r = shared::icon_button(ui, Icon::Space, label, on);
    let go = match to {
        Route::Space => Command::ShowSpace(Room::Hub),
        other => Command::ShowRoute(other),
    };
    r.clicked().then_some(Sent::Engine(go))
}

/// The page's menu: the pin and the shortcuts; its choices sit on the page.
pub(super) fn show(ui: &mut egui::Ui, bar: &BarContext<'_>, out: &mut Commands) {
    let id = Id::unique(DICTIONARY_MENU);
    let open = egui::Popup::is_id_open(ui.ctx(), id);
    let label = match bar.page {
        BarPage::Space(_) => "Space options",
        BarPage::Opds(_) => "Online Library options",
        _ => "Dictionary options",
    };
    let r = shared::icon_button(ui, Icon::Menu, label, open);
    // Rests at the window's edge beside Appearance, opening from its icon.
    let popup = super::edge_menu(ui, &r, id).width(MENU_W);
    shared::popup::show_title_menu_from(popup, r.interact_rect, |ui| {
        ui.set_width(MENU_W);
        ui.spacing_mut().item_spacing.y = 2.0;
        view_menu::pin_row(ui, bar.pinned, out);
        view_menu::shortcuts_row(ui, bar.platform, out);
    });
}
