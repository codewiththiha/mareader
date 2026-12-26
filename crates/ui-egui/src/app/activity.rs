//! The corner stacks in the frame, after every visual of its own.

use super::*;
use crate::activity::ring::Look;
use crate::activity::stack::{self, At, Button, Line};
use crate::ui_command::UiCommand;
use egui::{Context, Id};
use mareader_engine::activity::place::Spot;
use mareader_engine::activity::{Activity, Key, News, Target};
use mareader_engine::command::Command;
use mareader_engine::dict::{Action as DictAction, Download};
use mareader_engine::library::Action;
use mareader_engine::opds::Action as OpdsAction;
use mareader_engine::page_ai::Action as PageAi;
use mareader_engine::settings::Tab;
use mareader_engine::skills::Action as Skill;
use mareader_engine::study::state::Key as Ask;
use mareader_engine::study_mode::{Action as StudyAction, Ask as RecallAsk};

impl MareaderApp {
    /// The stacks of the work going on, AI jobs and downloads alike.
    pub(super) fn show_activity(&mut self, ctx: &Context, out: &mut Commands) {
        let now = ctx.input(|i| i.time);
        if self.route() == Route::Library {
            // The library page shows its organizer's card and its plan.
            let organize = |key: Key| matches!(key, Key::Organize { .. });
            self.ui.activity.in_view_where(ctx, now, &organize);
        }
        // The word card open on a word says how its answer comes.
        if let Some((pane, ask)) = self.ui.study.shown_card() {
            crate::activity::seen::in_view(ctx, Key::Explain { pane, ask });
        }
        let jobs = self.session.activities(now);
        self.watch_downloads(ctx, &jobs);
        let session = &self.session;
        let ending = |key| session.activity_ending(key);
        let news = self.ui.activity.update(ctx, jobs, &ending);
        for news in news {
            let toast = match news {
                News::Failed(a) => Toast::error(a.failed_said()),
                // Stopped work is not a success: no check mark for it.
                News::Stopped(a) => Toast::warning(a.stopped_said()),
            };
            self.ui.toasts.push(toast);
        }
        let panes: Vec<PaneId> = self.ui.pane_rects.iter().map(|(p, _)| *p).collect();
        let out_of_view_only = self.session.settings().ai.progress_out_of_view;
        for (spot, lines) in self.ui.activity.stacks(ctx, &panes, out_of_view_only) {
            let Some(at) = self.stack_at(ctx, spot) else {
                continue;
            };
            self.show_stack(ctx, at, &lines, out);
        }
        // A fading line wants every frame; a waiting one, a tick now and then.
        if self.ui.activity.fading(now) {
            ctx.request_repaint();
        } else if self.ui.activity.lingering() {
            ctx.request_repaint_after_secs(0.1);
        }
    }

    /// Says a download's own row or page is showing, so its line needs no
    /// kept *View* once it lands: the library for books and imports, the
    /// book's own page for a catalogue book, its settings tab for the rest.
    fn watch_downloads(&self, ctx: &Context, jobs: &[Activity]) {
        let route = self.route();
        let open_book = (route == Route::Opds)
            .then(|| self.session.opds_open())
            .flatten();
        let window = &self.ui.settings_window;
        let tab = window.is_open().then(|| window.tab());
        for job in jobs {
            let Some(target) = &job.target else {
                continue;
            };
            let shown = match target {
                Target::Library => route == Route::Library,
                Target::Book { catalog, entry, .. } => {
                    route == Route::Library
                        || open_book
                            .as_ref()
                            .is_some_and(|(c, e)| c == catalog && e == entry)
                }
                Target::Dict(_) => tab == Some(Tab::Dictionary),
                Target::Voice(item) => match tab {
                    Some(Tab::ReadAloud) => true,
                    Some(Tab::Model(model)) => model.id == item.model(),
                    _ => false,
                },
                Target::Sounds | Target::Vocab => tab == Some(Tab::Vocabulary),
                Target::Update => tab == Some(Tab::Updates),
            };
            if shown {
                crate::activity::seen::in_view(ctx, job.key);
            }
        }
    }

    fn show_stack(&mut self, ctx: &Context, at: At, lines: &[Line], out: &mut Commands) {
        let now = ctx.input(|i| i.time);
        let shown = stack::show(ctx, at, lines);
        if shown.hovered {
            let keys: Vec<Key> = lines.iter().map(|l| l.key).collect();
            self.ui.activity.hold(&keys, now);
        }
        if let Some((button, line)) = shown.pressed {
            self.press_activity(button, &line, ctx, now, out);
        }
        if shown.cancel_all {
            for line in lines.iter().filter(|l| l.buttons.contains(&Button::Cancel)) {
                self.press_activity(Button::Cancel, line, ctx, now, out);
            }
        }
    }

    /// Whether `pane`'s page bar is up, which the stack rises over.
    fn bar_up(&self, pane: PaneId) -> bool {
        !self.ui.chromeless && self.ui.page_bars.get(&pane).is_some_and(|b| b.shown())
    }

    /// Where `spot`'s stack stands: a pane's corner, or the workspace's,
    /// the bottom left pane's while the panes show.
    fn stack_at(&self, ctx: &Context, spot: Spot) -> Option<At> {
        let pane_at = |pane: PaneId, rect: Rect| At {
            id: stack::id(pane),
            rect,
            bar: self.bar_up(pane),
            taken: crate::activity::seen::taken(ctx, pane),
        };
        let rects = &self.ui.pane_rects;
        match spot {
            Spot::Pane(pane) => {
                let (_, rect) = rects.iter().find(|(p, _)| *p == pane)?;
                Some(pane_at(pane, *rect))
            }
            Spot::Workspace => {
                let whole = rects.iter().map(|(_, r)| *r).reduce(|a, b| a.union(b));
                let Some(whole) = whole else {
                    return Some(workspace_at(ctx));
                };
                let corner = whole.left_bottom() + egui::vec2(24.0, -24.0);
                let (pane, _) = rects.iter().find(|(_, r)| r.contains(corner))?;
                Some(At {
                    rect: whole,
                    ..pane_at(*pane, whole)
                })
            }
        }
    }

    fn press_activity(
        &mut self,
        button: Button,
        line: &Line,
        ctx: &Context,
        now: f64,
        out: &mut Commands,
    ) {
        let key = line.key;
        match (button, key) {
            (Button::View, Key::Cards { pane, .. } | Key::Page { pane, .. })
            | (Button::View, Key::Pages { pane, .. } | Key::Follow { pane, .. }) => {
                if let Some(page) = self.ui.activity.view(key, now) {
                    out.push(Sent::Engine(Command::GoTo { pane, page }));
                }
            }
            // The field opens on the verdict, so its line has been read.
            (Button::View, Key::Judge { pane, page, at }) => {
                self.ui.activity.view(key, now);
                self.recall_view(pane, page, at, out);
            }
            (Button::View, Key::Organize { .. }) => {
                self.ui.activity.view(key, now);
                out.push(Sent::Ui(UiCommand::ShowLibrary));
            }
            (Button::Cancel, Key::Cards { pane, .. } | Key::Judge { pane, .. }) => {
                self.ui.study_mode.ask_off(pane);
            }
            (Button::View, Key::Explain { pane, ask }) => {
                let page = self.ui.activity.view(key, now);
                if let (Some(page), Ask::Mark(mark)) = (page, ask) {
                    out.push(Sent::Engine(Command::GoTo { pane, page }));
                    self.ui.study.reopen(&mut self.session, pane, mark);
                }
            }
            (Button::Cancel, Key::Organize { .. }) => {
                let stop = Command::Library(Action::StopOrganizing);
                out.push(Sent::Engine(stop));
            }
            (Button::Cancel, Key::Explain { ask, .. }) => {
                self.session.study_cancel(ask);
            }
            // A corner stop keeps the keyboard: the press was the ring's.
            (Button::Cancel, Key::Warm { pane, page, at }) => {
                self.ui.activity.stop(key);
                self.ui.study_mode.recall.refocus();
                self.recall_ask(pane, RecallAsk::StopCard { page, at }, out);
            }
            (Button::View, Key::Skill { ask, .. }) => {
                self.ui.activity.view(key, now);
                out.push(Sent::Engine(Command::Skill(Skill::Show(ask))));
            }
            (Button::Cancel, Key::Skill { ask, .. }) => {
                out.push(Sent::Engine(Command::Skill(Skill::Cancel(ask))));
            }
            (Button::Cancel, Key::Page { run, .. }) => page_ai(out, PageAi::StopRun(run)),
            (Button::Cancel, Key::Pages { pane, .. }) => page_ai(out, PageAi::StopPages(pane)),
            (Button::Cancel, Key::Follow { pane, .. }) => page_ai(out, PageAi::StopFollow(pane)),
            (Button::Continue, Key::Follow { pane, .. }) => {
                if let Some(page) = self.session.documents().current(pane) {
                    self.session.page_ai_resume(pane, page, &self.ui.ai, now);
                }
            }
            (
                Button::View,
                Key::Book { .. }
                | Key::Dict { .. }
                | Key::Voice { .. }
                | Key::Sounds
                | Key::Vocab
                | Key::Update
                | Key::Import { .. },
            ) => self.download_view(ctx, line, now, out),
            (Button::Cancel, Key::Book { .. }) => self.cancel_book(line, out),
            (Button::Cancel, Key::Dict { pack }) => {
                let action = match line.look {
                    Look::Paused(_) => DictAction::Remove(pack),
                    _ => DictAction::Pause(pack),
                };
                out.push(Sent::Engine(Command::Dict(action)));
            }
            (Button::Cancel, Key::Voice { item }) => {
                out.push(Sent::Engine(Command::VoiceModel(item, held(line))));
            }
            (Button::Cancel, Key::Sounds) => {
                out.push(Sent::Engine(Command::Pronunciation(held(line))));
            }
            (Button::Cancel, Key::Vocab) => {
                out.push(Sent::Engine(Command::Vocab(held(line))));
            }
            (Button::Continue, Key::Dict { pack }) => {
                out.push(Sent::Engine(Command::Dict(DictAction::Download(pack))));
            }
            (Button::Continue, Key::Voice { item }) => {
                out.push(Sent::Engine(Command::VoiceModel(item, Download::Start)));
            }
            (Button::Continue, Key::Sounds) => {
                out.push(Sent::Engine(Command::Pronunciation(Download::Start)));
            }
            (Button::Continue, Key::Vocab) => {
                out.push(Sent::Engine(Command::Vocab(Download::Start)));
            }
            // Imports and updates offer no stop to press.
            (Button::Cancel, Key::Import { .. } | Key::Update) => {}
            (Button::Continue, _) => {}
            // A helper's line offers no *View*; the arm keeps the match total.
            (Button::View, Key::Warm { .. }) => {}
            (Button::Dismiss, _) => self.ui.activity.dismiss(key, now),
        }
    }
}

impl MareaderApp {
    /// *View* on a verdict's line: back to the word, its field opened again,
    /// so the reader reads what the judge said.
    fn recall_view(&mut self, pane: PaneId, page: usize, at: usize, out: &mut Commands) {
        out.push(Sent::Engine(Command::GoTo { pane, page }));
        let ask = RecallAsk::Resume { page, start: at };
        self.recall_ask(pane, ask, out);
    }

    /// One ask of a recall's field, for a button on a line of its work.
    fn recall_ask(&mut self, pane: PaneId, ask: RecallAsk, out: &mut Commands) {
        let action = StudyAction::Recall { pane, ask };
        out.push(Sent::Engine(Command::StudyMode(action)));
    }

    /// *View* on a download's line: to where the thing now sits, rung.
    fn download_view(&mut self, ctx: &Context, line: &Line, now: f64, out: &mut Commands) {
        self.ui.activity.view(line.key, now);
        match &line.target {
            Some(Target::Book { catalog, entry, .. }) => {
                let book = self.session.library().opds.placed_book(catalog, entry);
                match book {
                    Some(book) => super::opds::reveal_book(out, book),
                    None => out.push(Sent::Engine(Command::ShowRoute(Route::Library))),
                }
            }
            Some(Target::Dict(pack)) => {
                self.open_settings(Some(Tab::Dictionary));
                let ready = mareader_dict::PACKS
                    .iter()
                    .find(|p| p.id == *pack)
                    .is_some_and(|p| *self.session.dict().state(p) == mareader_dict::State::Ready);
                if ready {
                    let fold = Id::unique("dict-downloaded-languages");
                    crate::settings_window::reveal(ctx, fold);
                }
            }
            Some(Target::Voice(_)) => self.open_settings(Some(Tab::ReadAloud)),
            Some(Target::Sounds) | Some(Target::Vocab) => {
                self.open_settings(Some(Tab::Vocabulary));
            }
            Some(Target::Update) => self.open_settings(Some(Tab::Updates)),
            Some(Target::Library) | None => {
                out.push(Sent::Engine(Command::ShowRoute(Route::Library)));
            }
        }
    }

    /// *Cancel* on a book's line: its flight stops where it streams.
    fn cancel_book(&self, line: &Line, out: &mut Commands) {
        if let Some(Target::Book { catalog, entry, .. }) = &line.target {
            let cancel = OpdsAction::CancelDownload {
                id: catalog.clone(),
                key: entry.clone(),
            };
            out.push(Sent::Engine(Command::Opds(cancel)));
        }
    }
}

/// What *Cancel* asks of a held download: a going one pauses, and a held
/// one is let go entirely.
fn held(line: &Line) -> Download {
    match line.look {
        Look::Paused(_) => Download::Remove,
        _ => Download::Pause,
    }
}

fn page_ai(out: &mut Commands, action: PageAi) {
    out.push(Sent::Engine(Command::PageAi(action)));
}

/// The workspace's corner away from the reader: the window's, under the bar.
fn workspace_at(ctx: &Context) -> At {
    let mut rect = ctx.content_rect();
    rect.min.y += theme::TITLE_BAR_H;
    At {
        id: Id::unique("activity-stack-workspace"),
        rect,
        bar: false,
        taken: None,
    }
}
