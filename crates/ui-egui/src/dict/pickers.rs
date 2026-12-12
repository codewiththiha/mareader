//! The Dictionary page's pickers: which dictionary, or which two languages.

use egui::{Ui, WidgetInfo, WidgetType, vec2};
use mareader_dict::{AI_PACK, HUB, Pack, ai_language, ai_only, language, languages_with};
use mareader_settings::DictionarySettings;

use super::look;
use super::page::{CONTROL, SWAP_W};
use crate::icons::Icon;
use crate::shared;
use crate::shared::pickers::ComboSpec;
use crate::theme::Tokens;

/// The AI dictionary's name among the packs.
pub const AI_LABEL: &str = "AI dictionary";
/// What the dictionary list says when nothing matches.
const NO_PACK: &str = "No dictionary matches";
/// The dictionary list's search field, which slides in when typed in.
const FIND_PACK: &str = "Find a dictionary";
/// The language lists' search field.
const FIND_LANG: &str = "Find a language";

/// One language the AI dictionary keeps, as its side menu names it.
pub fn ai_pair(lang: &str) -> String {
    format!("{} → {}", language(HUB), language(lang))
}

/// What the page can search: the packs, then the AI dictionary's languages.
#[derive(Clone, Copy)]
pub struct Shelf<'a> {
    pub packs: &'a [&'static Pack],
    pub ai: &'a [String],
}

impl<'a> Shelf<'a> {
    /// How many dictionaries answer; the AI dictionary counts as one.
    pub fn count(&self) -> usize {
        self.packs.len() + usize::from(!self.ai.is_empty())
    }

    /// Every language to pick, the AI dictionary's after the packs'.
    pub fn languages(&self) -> Vec<&'a str> {
        languages_with(self.packs, self.ai)
    }

    /// The one dictionary `s` searches, by label; none for every one.
    pub fn chosen(&self, s: &DictionarySettings) -> Option<String> {
        let id = s.langs.first()?;
        let pack = self.packs.iter().find(|p| p.id == id);
        let kept = |l: &str| self.ai.iter().any(|a| a == l);
        let ai = match ai_language(id) {
            Some(l) => kept(l).then(|| format!("AI · {}", ai_pair(l))),
            None => (id == AI_PACK && !self.ai.is_empty()).then(|| AI_LABEL.to_owned()),
        };
        pack.map(|p| p.label()).or(ai)
    }

    /// Each dictionary, by id and label, the AI dictionary last.
    pub fn each(&self) -> Vec<(&'static str, String)> {
        let ai = (!self.ai.is_empty()).then(|| (AI_PACK, AI_LABEL.to_owned()));
        let packs = self.packs.iter().map(|p| (p.id, p.label()));
        packs.chain(ai).collect()
    }
}

pub fn pack_box(
    ui: &mut Ui,
    s: &mut DictionarySettings,
    shelf: Shelf<'_>,
    width: f32,
    _t: &Tokens,
) {
    let chosen = shelf.chosen(s);
    let every = "Every dictionary";
    let shown = chosen.clone().unwrap_or_else(|| every.to_owned());
    let mut items: Vec<(String, String)> = vec![(String::new(), every.to_owned())];
    items.extend(
        shelf
            .each()
            .into_iter()
            .map(|(id, label)| (id.to_owned(), label)),
    );
    items.extend(shelf.ai.iter().map(|l| (ai_only(l), ai_pair(l))));
    let current = s.langs.first().cloned().unwrap_or_default();
    let spec = ComboSpec::new(&items, FIND_PACK, NO_PACK, width).least_height(CONTROL);
    let box_id = ui.make_persistent_id(("dict-pack", "Dictionary to search"));
    let cell = |ui: &mut Ui, pick: &String, name: &str| {
        let t = Tokens::get(ui.ctx());
        look::option(ui, current == *pick, name, &t)
    };
    let (picked, row) = shared::select_with(ui, box_id, shown, spec, &|_| true, cell);
    let name = || WidgetInfo::labeled(WidgetType::ComboBox, true, "Dictionary to search");
    row.widget_info(name);
    let Some(id) = picked else {
        return;
    };
    s.langs = match id.is_empty() {
        true => Vec::new(),
        false => vec![id],
    };
}

pub fn languages_row(
    ui: &mut Ui,
    s: &mut DictionarySettings,
    shelf: Shelf<'_>,
    width: f32,
    t: &Tokens,
) {
    let langs = shelf.languages();
    let names = ("dict-from", "Translate from");
    language_box(ui, names, width, (&mut s.from, &langs), t);
    let swap = look::icon(ui, Icon::Swap, "Swap languages", vec2(SWAP_W, CONTROL));
    if swap.clicked() {
        std::mem::swap(&mut s.from, &mut s.to);
    }
    let names = ("dict-to", "Translate to");
    language_box(ui, names, width, (&mut s.to, &langs), t);
}

/// A language picker; `id` is its salt and its spoken name.
fn language_box(
    ui: &mut Ui,
    (salt, name): (&str, &str),
    width: f32,
    (value, langs): (&mut Option<String>, &[&str]),
    _t: &Tokens,
) {
    let shown = value.as_deref().map_or("Automatic".to_owned(), language);
    let mut items: Vec<(Option<String>, String)> = vec![(None, "Automatic".to_owned())];
    items.extend(langs.iter().map(|l| (Some((*l).to_owned()), language(l))));
    let current = value.clone();
    let no_match = "No language matches";
    let spec = ComboSpec::new(&items, FIND_LANG, no_match, width).least_height(CONTROL);
    let cell = |ui: &mut Ui, pick: &Option<String>, label: &str| {
        let t = Tokens::get(ui.ctx());
        look::option(ui, current == *pick, label, &t)
    };
    let box_id = ui.make_persistent_id((salt, name));
    let (picked, row) = shared::select_with(ui, box_id, shown, spec, &|_| true, cell);
    row.widget_info(|| WidgetInfo::labeled(WidgetType::ComboBox, true, name));
    if let Some(id) = picked {
        *value = id;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_ai_dictionary_is_one_more_dictionary_to_pick() {
        let my: Vec<&'static Pack> = mareader_dict::PACKS
            .iter()
            .filter(|p| p.id == "mcfnlp-en-my")
            .collect();
        let ai = ["ru".to_owned()];
        let shelf = Shelf {
            packs: &my,
            ai: &ai,
        };
        assert_eq!(shelf.count(), 2);
        assert_eq!(shelf.languages(), ["en", "my", "ru"]);
        let ids: Vec<&str> = shelf.each().into_iter().map(|(id, _)| id).collect();
        assert_eq!(ids, ["mcfnlp-en-my", AI_PACK]);
        let s = DictionarySettings {
            langs: vec![AI_PACK.to_owned()],
            ..DictionarySettings::default()
        };
        assert_eq!(shelf.chosen(&s).as_deref(), Some(AI_LABEL));
        let bare = Shelf {
            packs: &my,
            ai: &[],
        };
        assert_eq!(bare.chosen(&s), None, "no AI dictionary yet");
    }
}
