//! Searchable bundled and installed font choices for Settings.

use std::sync::Arc;

use egui::{CornerRadius, Id, Ui};
use mareader_session::{FACES, Kind, bundled, families, has_family};
use mareader_settings::{FontChoice, FontFamily, SystemFont};

use super::super::row;
use crate::shared::{self, ComboSpec};
use crate::side_list::{self, Spec};
use crate::theme::Tokens;

const FONT_W: f32 = 180.0;
/// The machine's own list is wider, so a long family name still fits.
const SYSTEM_W: f32 = 230.0;

/// The row the machine's faces hide behind, and the list's own title.
const ON_THIS_COMPUTER: &str = "On this computer";

/// One row of the font list; the machine's faces fold into a submenu.
#[derive(Clone)]
enum Pick {
    Face(FontChoice),
    /// The row that opens every installed family beside itself.
    OnThisComputer,
}

pub(in crate::settings_window) fn font_picker(
    ui: &mut Ui,
    name: &str,
    hint: &str,
    choice: &mut FontChoice,
    only: Option<FontFamily>,
) {
    row(ui, name, hint, |ui| {
        let shown = label_of(choice);
        let mut items = vec![(Pick::Face(FontChoice::Default), "Default".to_owned())];
        items.extend(
            FACES
                .iter()
                .filter(|f| only.is_none_or(|o| kind(o) == f.kind))
                .map(|face| {
                    (
                        Pick::Face(FontChoice::Bundled(face.id.to_owned())),
                        face.name.to_owned(),
                    )
                }),
        );
        items.push((Pick::OnThisComputer, ON_THIS_COMPUTER.to_owned()));
        // A face picked in the submenu reads as a pick of this list.
        let mut under = None;
        let spec = ComboSpec::new(&items, "Find a font", "No fonts match", FONT_W);
        let (picked, combo) = shared::select_with(
            ui,
            name,
            shown,
            spec,
            &|_| true,
            |ui, pick, label| match pick {
                Pick::OnThisComputer => {
                    under = system_list(ui, choice, only);
                    under.is_some()
                }
                Pick::Face(face) => {
                    let t = Tokens::get(ui.ctx());
                    shared::picker_option_row(ui, *choice == *face, label, &t).clicked()
                }
            },
        );
        // A combo reads as its role; its row names it.
        combo.widget_info(|| egui::WidgetInfo::labeled(egui::Role::ComboBox, true, name));
        let face = under.or(match picked {
            Some(Pick::Face(face)) => Some(face),
            _ => None,
        });
        if let Some(face) = face {
            *choice = face;
        }
    });
}

/// Every family this machine has, on the row's right, on hover.
fn system_list(ui: &mut Ui, choice: &FontChoice, only: Option<FontFamily>) -> Option<FontChoice> {
    let items = system_items(ui, only);
    let spec = Spec {
        items: &items,
        find: "Find an installed font",
        none: "No installed font matches",
        width: SYSTEM_W,
        corners: CornerRadius::same(6),
    };
    // Beside the menu's card: the frame is wider than the row inside it.
    let card = ui
        .ctx()
        .memory(|m| m.area_rect(ui.layer_id().id))
        .filter(|card| card.is_positive());
    let shown = side_list::show_beside(
        ui,
        spec,
        card,
        |ui| {
            let t = Tokens::get(ui.ctx());
            shared::picker_option_submenu(ui, ON_THIS_COMPUTER, &t)
        },
        |ui, font, label| {
            let t = Tokens::get(ui.ctx());
            shared::picker_option_row(ui, *choice == *font, label, &t).clicked()
        },
    );
    shown.picked
}

/// The familiar faces first, by name, then everything else by name.
fn system_items(ui: &Ui, only: Option<FontFamily>) -> Vec<(FontChoice, String)> {
    let shelf = shelf(ui);
    let (known, all) = (&shelf.0, &shelf.1);
    let mut items: Vec<(FontChoice, String)> = known
        .iter()
        .filter(|f| only.is_none_or(|o| o == f.family()))
        .map(|&font| (FontChoice::System(font), font.label().to_owned()))
        .collect();
    items.extend(
        all.iter()
            .filter(|name| !known.iter().any(|f| names_font(f, name.as_str())))
            .map(|name| {
                let name = name.as_str().to_owned();
                (FontChoice::Installed(name.clone()), name)
            }),
    );
    items
}

/// Whether `font` already stands for the family called `name`.
fn names_font(font: &SystemFont, name: &str) -> bool {
    font.names()
        .iter()
        .any(|own| own.eq_ignore_ascii_case(name))
}

/// The faces named in the list, and every family the machine has.
type Shelf = Arc<(Vec<SystemFont>, Vec<String>)>;

/// What this machine has: asked once, and kept for the session.
fn shelf(ui: &Ui) -> Shelf {
    let id = Id::unique("installed-system-fonts");
    if let Some(known) = ui.data(|d| d.get_temp::<Shelf>(id)) {
        return known;
    }
    let generic = |n: &str| matches!(n, "serif" | "sans-serif" | "monospace");
    let known: Vec<SystemFont> = SystemFont::ALL
        .iter()
        .copied()
        .filter(|f| f.names().iter().any(|n| generic(n) || has_family(n)))
        .collect();
    let shelf: Shelf = Arc::new((known, families()));
    ui.data_mut(|d| d.insert_temp(id, Arc::clone(&shelf)));
    shelf
}

fn label_of(choice: &FontChoice) -> String {
    match choice {
        FontChoice::Default => "Default".to_owned(),
        FontChoice::System(f) => f.label().to_owned(),
        FontChoice::Installed(name) => name.clone(),
        FontChoice::Bundled(id) => bundled(id).map_or("Default", |f| f.name).to_owned(),
    }
}

fn kind(family: FontFamily) -> Kind {
    match family {
        FontFamily::Serif => Kind::Serif,
        FontFamily::Sans => Kind::Sans,
        FontFamily::Mono => Kind::Mono,
    }
}
