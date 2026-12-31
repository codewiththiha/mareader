//! Self-contained commands that mutate [`Session`] settings, panes, and route.

use crate::command::Command;

use super::{Done, Session};

impl Session {
    /// Carries out a command that needs no controller: panes, route, and dials.
    ///
    /// `execute` routes those here; the rest answer quiet, untouched.
    pub(crate) fn apply(&mut self, intent: Command) -> Done {
        match intent {
            Command::FocusPane(id) => {
                self.focus(id);
                Done::changed()
            }
            Command::ClosePane(id) => match self.close(id) {
                true => Done::changed(),
                false => Done::quiet(),
            },
            Command::SetRatio(path, ratio) => {
                self.tree.set_ratio(&path, ratio);
                Done::changed()
            }
            Command::SwapPanes { pane, other } => self.swap(pane, other),
            Command::MovePane {
                pane,
                other,
                edge,
                area,
            } => self.move_to(pane, other, edge, area),
            Command::ShowRoute(route) => {
                self.show(route);
                Done::changed()
            }
            Command::ShowSpace(room) => {
                self.show_space_room(room);
                Done::changed()
            }
            Command::SetAppearance(look) => {
                self.set_appearance(look);
                Done::changed()
            }
            Command::ClearCustomBackdrop(id) => {
                if self.clear_custom_backdrop(id) {
                    Done::changed()
                } else {
                    Done::quiet()
                }
            }
            Command::Vocab(action) => {
                self.vocab_act(action);
                Done::changed()
            }
            #[cfg(not(target_arch = "wasm32"))]
            Command::AttachVocab(root) => {
                self.attach_vocab(root);
                Done::changed()
            }
            Command::Pronunciation(action) => {
                self.pronunciation_act(action);
                Done::changed()
            }
            Command::RestoreShortcuts { slots, adds } => {
                let chrome = &mut self.settings.chrome;
                if chrome.shortcuts != slots || chrome.shortcut_adds != adds {
                    chrome.shortcuts = slots;
                    chrome.shortcut_adds = adds;
                    self.settings.sanitize();
                    self.save.touch();
                }
                Done::changed()
            }
            Command::SetSettings(settings) => {
                let mut settings = *settings;
                settings.sanitize();
                if self.settings != settings {
                    self.settings = settings;
                    self.save.touch();
                }
                Done::changed()
            }
            Command::SetField { path, value } => self.put(&path, Ok(value)),
            other => self.dial(other),
        }
    }

    /// The dials a command names outright, each written as its path is.
    fn dial(&mut self, intent: Command) -> Done {
        match intent {
            Command::SetSidebarOverlay(on) => {
                if self.settings.chrome.sidebar_overlay != on {
                    self.settings.chrome.sidebar_overlay = on;
                    self.save.touch();
                }
                Done::changed()
            }
            Command::SetTitlebarPinned(on) => {
                let bar = self.route.bar();
                if self.settings.chrome.pinned(bar) != on {
                    self.settings.chrome.pin(bar, on);
                    self.save.touch();
                }
                Done::changed()
            }
            Command::SetInkContrast(ink) => {
                self.put("text.ink_contrast", serde_json::to_string(&ink))
            }
            Command::SetQuickText(quick) => {
                let mut text = self.settings.text.clone();
                quick.apply(&mut text);
                self.put("text", serde_json::to_string(&text))
            }
            Command::SetIndependence(own) => {
                // Both flags land together, or sanitize undoes the first.
                let mut next = self.settings.clone();
                next.workspace.independent_themes = own.themes;
                next.workspace.independent_overlays = own.overlays;
                next.workspace.independent_backdrops = own.backdrops && !own.backdrop_window;
                next.workspace.backdrop_window = own.backdrop_window;
                next.sanitize();
                if next != self.settings {
                    self.settings = next;
                    self.save.touch();
                }
                Done::changed()
            }
            Command::SavePreset { name, group, look } => {
                self.settings.save_preset(&name, &group, look);
                self.settings.sanitize();
                self.save.touch();
                Done::changed()
            }
            Command::DeletePreset(id) => {
                self.settings.delete_preset(&id);
                self.settings.sanitize();
                self.save.touch();
                Done::changed()
            }
            Command::SetDictionary(dictionary) => {
                self.put("dictionary", serde_json::to_string(&*dictionary))
            }
            Command::SetLibraryView(view) => self.put("library", serde_json::to_string(&view)),
            _ => Done::quiet(),
        }
    }

    /// One setting by its dotted path; a bad path or value is refused.
    fn put(&mut self, path: &str, json: serde_json::Result<String>) -> Done {
        let had_pic = self.settings.appearance.backdrop.is_some();
        let mut next = self.settings.clone();
        let set = json
            .map_err(|e| e.to_string())
            .and_then(|value| next.set_path(path, &value));
        match set {
            Ok(()) => {
                if next != self.settings {
                    self.settings = next;
                    self.save.touch();
                }
                if had_pic
                    && !self.settings.appearance.backdrop.is_some()
                    && self.settings.workspace.independent_backdrops
                {
                    self.settings.workspace.independent_backdrops = false;
                    self.save.touch();
                }
                Done::changed()
            }
            Err(why) => Done {
                dirty: false,
                refused: Some(why),
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::command::Independence;
    use crate::host::Fake;
    use mareader_appearance::BackdropChoice;
    use std::sync::Arc;

    fn session() -> Session {
        let mut s = Session::headless(Arc::new(Fake::default()));
        s.settings.appearance.backdrop = BackdropChoice::Builtin(0);
        s
    }

    fn flags(s: &Session) -> (bool, bool) {
        let w = &s.settings.workspace;
        (w.independent_backdrops, w.backdrop_window)
    }

    fn independence(backdrops: bool, backdrop_window: bool) -> Independence {
        Independence {
            themes: false,
            overlays: false,
            backdrops,
            backdrop_window,
        }
    }

    #[test]
    fn clearing_a_deleted_picture_dirties_save_only_when_it_changes_a_look() {
        let mut changed = session();
        changed.settings.appearance.backdrop = BackdropChoice::Custom(7);
        assert!(!changed.save.dirty());
        let done = changed.apply(Command::ClearCustomBackdrop(7));
        assert!(done.dirty);
        assert_eq!(changed.settings.appearance.backdrop, BackdropChoice::None);
        assert!(changed.save.dirty(), "the changed look owes one save");

        let mut quiet = session();
        let done = quiet.apply(Command::ClearCustomBackdrop(7));
        assert!(!done.dirty, "an absent choice does not redraw");
        assert!(!quiet.save.dirty(), "an absent choice does not dirty save");
    }

    #[test]
    fn clearing_a_deleted_picture_reaches_a_non_active_pane() {
        let mut s = session();
        s.apply(Command::SetIndependence(independence(true, false)));
        s.execute(
            Command::Split(mareader_workspace::SplitAxis::Horizontal),
            0.0,
        );
        s.reconcile_looks(0.0);
        let crown = s.active();
        let other = s
            .tree()
            .panes()
            .into_iter()
            .find(|pane| *pane != crown)
            .expect("a split has another pane");
        s.execute(Command::FocusPane(other), 1.0);
        let mut look = s.look(other);
        look.backdrop = BackdropChoice::Custom(7);
        s.execute(Command::SetAppearance(look), 2.0);
        assert_eq!(s.look(other).backdrop, BackdropChoice::Custom(7));
        assert_ne!(s.settings.appearance.backdrop, BackdropChoice::Custom(7));
        assert_ne!(s.look(crown).backdrop, BackdropChoice::Custom(7));
        s.execute(Command::FocusPane(crown), 2.5);

        let done = s.execute(Command::ClearCustomBackdrop(7), 3.0);
        assert!(done.dirty);
        assert_eq!(s.look(other).backdrop, BackdropChoice::None);
        assert_eq!(s.settings.appearance.backdrop, BackdropChoice::Builtin(0));
        assert_eq!(s.look(crown).backdrop, BackdropChoice::Builtin(0));
        assert!(!s.execute(Command::ClearCustomBackdrop(7), 4.0).dirty);
    }

    #[test]
    fn picture_per_pane_takes_over_from_one_picture_for_all_in_one_click() {
        let mut s = session();
        s.apply(Command::SetIndependence(independence(false, true)));
        assert_eq!(flags(&s), (false, true));
        s.apply(Command::SetIndependence(independence(true, false)));
        assert_eq!(
            flags(&s),
            (true, false),
            "one click takes over, not both off"
        );
        s.apply(Command::SetIndependence(independence(false, true)));
        assert_eq!(flags(&s), (false, true));
    }
}
