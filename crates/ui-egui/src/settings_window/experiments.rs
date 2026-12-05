//! The Experiments tab: pick a preset layout the real menu also uses.
//!
//! Debug builds only. The choice persists, so the menu opens with it.

use egui::Ui;
use mareader_appearance::{Preset, builtin_presets};
use mareader_engine::command::Command;
use mareader_settings::Settings;

use crate::preset_presentation::{self, Variant};
use crate::shared::segmented;
use crate::theme::Tokens;
use crate::ui_command::{Commands, Sent};

use super::shared::{note, section};

/// The whole tab: pick a variant, then the presets drawn that way.
pub(super) fn tab(ui: &mut Ui, s: &mut Settings, out: &mut Commands) {
    let t = Tokens::get(ui.ctx());
    section(ui, "Preset presentation");
    note(
        ui,
        "Preview is the shipped cards. The others restyle the real menu. Debug only.",
    );
    let mut variant = preset_presentation::chosen(ui);
    segmented::segments(ui, &mut variant, &Variant::ALL, 2, |v| (None, v.label()));
    preset_presentation::set_chosen(ui, variant);
    ui.add_space(10.0);
    let presets = roster(s);
    let refs: Vec<&Preset> = presets.iter().collect();
    let current = s.appearance;
    let mut pick = |look| out.push(Sent::Engine(Command::SetAppearance(look)));
    if variant == Variant::Preview {
        crate::preset_cards::preview_grid(ui, &refs, current, &t, &mut pick);
    } else {
        preset_presentation::present(ui, &refs, current, variant, &t, &mut pick);
    }
}

/// Built-ins first, then the user's own, as the appearance menu shows them.
fn roster(s: &Settings) -> Vec<Preset> {
    builtin_presets()
        .into_iter()
        .chain(s.user_presets.iter().cloned())
        .collect()
}
