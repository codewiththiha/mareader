//! The work going on in every owner, gathered for the corner stack.

use super::Session;
use crate::activity::{self, Activity, Ending, Key, Owners};
use crate::notes_panel::page_of;
use crate::study::state::Key as Ask;

impl Session {
    /// Every job going on at `now`: the panes', then the library's, then
    /// the imports and downloads running behind them all.
    pub fn activities(&self, now: f64) -> Vec<Activity> {
        let helpers = self.settings().ai.progress_helpers;
        let mut all = activity::of_study(self.study_mode(), helpers);
        all.extend(self.explains());
        all.extend(activity::of_skills(&self.skills));
        let page_of = |pane, own| {
            let place = self.documents.place(pane);
            let document = place.and_then(|p| self.documents.document(p.doc));
            document.map_or(own, |d| d.from_base(own))
        };
        all.extend(activity::of_pages(&self.page_ai, &page_of, now));
        all.extend(activity::of_library(&self.library));
        all.extend(activity::of_imports(&self.library, now));
        all.extend(activity::of_books(&self.library.opds));
        all.extend(activity::of_dict(&self.dict));
        all.extend(activity::of_voices(&self.read_aloud.shelf));
        all.extend(activity::of_sounds(&self.sounds));
        all.extend(activity::of_vocab(&self.vocab));
        all.extend(activity::of_update(&self.updates));
        all
    }

    /// How the job `key` names, now gone, ended.
    pub fn activity_ending(&self, key: Key) -> Ending {
        let owners = Owners {
            study: self.study_mode(),
            library: &self.library,
            words: &self.study,
            skills: &self.skills,
            pages: &self.page_ai,
            opds: &self.library.opds,
            dict: &self.dict,
            voices: &self.read_aloud.shelf,
            sounds: &self.sounds,
            vocab: &self.vocab,
            updates: &self.updates,
        };
        activity::ending(owners, &Activity::bare(key))
    }

    /// The words the AI Dictionary explains, each at its mark's page.
    fn explains(&self) -> Vec<Activity> {
        let page = |pane, ask: Ask| {
            let Ask::Mark(id) = ask else {
                return None;
            };
            let mark = self.study.mark(&self.library.model, id)?;
            let place = self.documents.place(pane)?;
            page_of(self.documents.document(place.doc)?, mark.spot)
        };
        let asked = self.study.askers();
        let explain = |(ask, by): (Ask, &crate::study::state::Asker)| {
            activity::explain(by.pane, ask, &by.word, page(by.pane, ask))
        };
        let mut all: Vec<Activity> = asked.map(explain).collect();
        all.sort_by_key(|a| a.key);
        all
    }
}
