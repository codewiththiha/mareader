//! Shared command fixture table for registry and script parameter suites.

use std::path::PathBuf;

use mareader_appearance::{Appearance, Rgb};
use mareader_engine::appearance_menu::QuickText;
use mareader_engine::command::{Command, Independence};
use mareader_engine::dict::{Action as DictAction, Download};
use mareader_engine::documents::{OpenRequest, Placement};
use mareader_engine::export::Format;
use mareader_engine::library::Action as LibraryAction;
use mareader_engine::page_ai::Action as PageAiAction;
use mareader_engine::pane::{Arrow, Fit, ViewMode, ZoomCommand};
use mareader_engine::read_aloud::ReadFrom;
use mareader_engine::read_aloud::player::Act as ReadAct;
use mareader_engine::route::Route;
use mareader_engine::session::Session;
use mareader_engine::settings::Tab;
use mareader_engine::skills::{Action as SkillAction, AskId};
use mareader_engine::space::Action as SpaceAction;
use mareader_engine::study::Action as StudyAction;
use mareader_engine::study_mode::{Action as ModeAction, Ask};
use mareader_engine::updates::Action as UpdateAction;
use mareader_library::{BookId, MarkId, Options, Pen, View, WordId};
use mareader_session::Anchor;
use mareader_settings::{PageTask, Skill, SkillId};
use mareader_speech::{Item, KOKORO, Model, Spot};
use mareader_study::mode::{Key, Mode, Pos};
use mareader_workspace::{Bounds, Edge, PaneId, SplitAxis};

pub(super) fn cases(at: &Session) -> Vec<(&'static str, &'static str, Command)> {
    let pane = at.active();
    let model: &'static Model = &KOKORO;
    let mut dials = QuickText::of(&at.settings().text);
    dials.size_pct = 120.0;
    let mut opened = OpenRequest::path(PathBuf::from("/a.pdf"));
    opened.page = 2;
    vec![
        (
            "pane.split",
            r#"{"axis":"vertical"}"#,
            Command::Split(SplitAxis::Vertical),
        ),
        ("pane.focus", r#"{"pane":4}"#, Command::FocusPane(PaneId(4))),
        (
            "pane.cycle",
            r#"{"forward":false}"#,
            Command::CyclePane { forward: false },
        ),
        (
            "pane.swap",
            r#"{"other":2}"#,
            Command::SwapPanes {
                pane,
                other: PaneId(2),
            },
        ),
        (
            "pane.move",
            r#"{"other":2,"edge":"top","area":{"x":1.0,"y":2.0,"w":3.0,"h":4.0}}"#,
            Command::MovePane {
                pane,
                other: PaneId(2),
                edge: Edge::Top,
                area: Bounds::new(1.0, 2.0, 3.0, 4.0),
            },
        ),
        (
            "pane.ratio",
            r#"{"path":[true,false],"ratio":0.25}"#,
            Command::SetRatio(vec![true, false], 0.25),
        ),
        (
            "pane.view",
            r#"{"mode":"spread"}"#,
            Command::View(ViewMode::Spread),
        ),
        (
            "pane.zoom",
            r#"{"zoom":"fit-page"}"#,
            Command::Zoom(ZoomCommand::Fit(Fit::Page)),
        ),
        ("page.arrow", r#"{"arrow":"up"}"#, Command::Arrow(Arrow::Up)),
        ("page.go", r#"{"page":3}"#, Command::GoTo { pane, page: 3 }),
        (
            "page.turn",
            r#"{"forward":true}"#,
            Command::Turn {
                pane,
                forward: true,
            },
        ),
        (
            "page.copy",
            r#"{"pages":[1,2]}"#,
            Command::CopyPages {
                pane,
                pages: vec![1, 2],
            },
        ),
        ("page.first", "{}", Command::FirstPage),
        (
            "word.list-window",
            "{}",
            Command::WordListWindow {
                pane,
                pages: vec![],
            },
        ),
        (
            "reader.open",
            r#"{"path":"/a.pdf","page":2}"#,
            Command::Open(opened),
        ),
        (
            "reader.open",
            r#"{"bytes":[1,2],"name":"a.pdf"}"#,
            Command::Open(OpenRequest::bytes(vec![1, 2], "a.pdf")),
        ),
        (
            "reader.open-book",
            r#"{"book":7}"#,
            Command::OpenBook(BookId(7)),
        ),
        (
            "reader.open-mark",
            r#"{"mark":9}"#,
            Command::OpenMark(mareader_library::MarkId(9)),
        ),
        (
            "space.show",
            r#"{"room":"notes"}"#,
            Command::ShowSpace(mareader_engine::space::Room::Notes),
        ),
        (
            "reader.place-book",
            r#"{"book":7,"placement":"beside"}"#,
            Command::PlaceBook {
                book: BookId(7),
                pane: Some(pane),
                placement: Placement::Beside,
            },
        ),
        (
            "library.forget",
            r#"{"books":[7],"paths":["/a"]}"#,
            Command::ForgetPositions {
                books: vec![BookId(7)],
                paths: vec![PathBuf::from("/a")],
            },
        ),
        ("mark.bookmark", "{}", Command::Bookmark(None)),
        (
            "mark.highlight",
            r#"{"pen":"underline","color":[1,2,3]}"#,
            Command::Highlight {
                pane,
                pen: Pen::Underline,
                color: Some(Rgb(1, 2, 3)),
            },
        ),
        (
            "mark.select",
            r#"{"page":2,"text":"a"}"#,
            Command::SelectText {
                pane,
                page: 2,
                text: "a".into(),
            },
        ),
        (
            "read.marker",
            r#"{"at":{"page":4,"char":9}}"#,
            Command::PlaceReadMarker {
                pane,
                spot: Spot { page: 4, char: 9 },
            },
        ),
        (
            "read.start",
            r#"{"from":{"block":1,"offset":2},"until":{"page":3,"char":4}}"#,
            Command::ReadAloud {
                pane,
                from: ReadFrom {
                    anchor: Some(Anchor {
                        block: 1,
                        offset: 2,
                    }),
                    at: None,
                    until: Some(Spot { page: 3, char: 4 }),
                },
            },
        ),
        (
            "word.say-with",
            r#"{"word":"a","voice":"v"}"#,
            Command::SayWordWith {
                word: "a".into(),
                voice: "v".into(),
            },
        ),
        (
            "voice.model",
            r#"{"model":"kokoro","act":"start"}"#,
            Command::VoiceModel(Item::Model("kokoro"), Download::Start),
        ),
        (
            "voice.model",
            r#"{"model":"kokoro","voice":"af_alloy","act":"remove"}"#,
            Command::VoiceModel(Item::Voice("kokoro", "af_alloy"), Download::Remove),
        ),
        (
            "voice.reveal",
            r#"{"model":"kokoro","language":"en-US"}"#,
            Command::RevealVoice(model, "en-US"),
        ),
        (
            "vocab.download",
            r#"{"act":"pause"}"#,
            Command::Vocab(Download::Pause),
        ),
        (
            "settings.open",
            r#"{"tab":"panes"}"#,
            Command::OpenSettings(Tab::Panes),
        ),
        (
            "settings.open",
            r#"{"model":"kokoro"}"#,
            Command::OpenSettings(Tab::Model(model)),
        ),
        (
            "settings.set",
            r#"{"path":"chrome.glass","value":true}"#,
            Command::SetField {
                path: "chrome.glass".into(),
                value: "true".into(),
            },
        ),
        (
            "settings.ink",
            r#"{"ink":80}"#,
            Command::SetInkContrast(80.0),
        ),
        (
            "settings.independence",
            r#"{"themes":true}"#,
            Command::SetIndependence(Independence {
                themes: true,
                textures: false,
            }),
        ),
        (
            "settings.sidebar-overlay",
            r#"{"overlay":true}"#,
            Command::SetSidebarOverlay(true),
        ),
        (
            "route.show",
            r#"{"route":"library"}"#,
            Command::ShowRoute(Route::Library),
        ),
        (
            "settings.preset-delete",
            r#"{"name":"Night"}"#,
            Command::DeletePreset("Night".into()),
        ),
        (
            "settings.quick-text",
            r#"{"size_pct":120}"#,
            Command::SetQuickText(dials),
        ),
        (
            "export.write",
            r#"{"name":"notes","format":"text","contents":"a"}"#,
            Command::Export {
                name: "notes".into(),
                format: Format::Text,
                contents: "a".into(),
            },
        ),
        (
            "dict.act",
            r#"{"action":"pursue","word":"a"}"#,
            Command::Dict(DictAction::Pursue("a".into())),
        ),
        (
            "study.act",
            r#"{"action":"pick_all"}"#,
            Command::Study(StudyAction::PickAll),
        ),
        (
            "study.act",
            r#"{"action":"set_note","mark":42,"text":"key passage"}"#,
            Command::Study(StudyAction::SetNote(MarkId(42), "key passage".into())),
        ),
        (
            "study.mode",
            r#"{"action":"toggle","pane":1,"mode":"proactive"}"#,
            Command::StudyMode(ModeAction::Toggle {
                pane: PaneId(1),
                mode: Mode::Proactive,
                source: None,
            }),
        ),
        (
            "study.mode",
            r#"{"action":"reopen","pane":1}"#,
            Command::StudyMode(ModeAction::Reopen(PaneId(1))),
        ),
        (
            "study.mode",
            r#"{"action":"known","pane":1,"word":"arcane|adjective"}"#,
            Command::StudyMode(ModeAction::Known {
                pane: PaneId(1),
                key: Key::new("arcane", Some(Pos::Adjective)),
            }),
        ),
        (
            "study.mode",
            r#"{"action":"recall","pane":1,"ask":"open","page":2,"from":4,"to":9}"#,
            Command::StudyMode(ModeAction::Recall {
                pane: PaneId(1),
                ask: Ask::Open {
                    page: 2,
                    chars: 4..9,
                },
            }),
        ),
        (
            "space.word",
            r#"{"action":"forget","word":"lintel|noun"}"#,
            Command::Space(SpaceAction::Forget(vec![WordId::of(
                "lintel",
                Some("noun"),
            )])),
        ),
        (
            "library.act",
            r#"{"action":"rescan"}"#,
            Command::Library(LibraryAction::Rescan),
        ),
        (
            "library.act",
            r#"{"action":"import_folder","root":"/books","min_size":0,"groups":false}"#,
            Command::Library(LibraryAction::ImportFolder {
                root: PathBuf::from("/books"),
                opts: Options {
                    min_size: 0,
                    groups: false,
                    ..Options::default()
                },
            }),
        ),
        (
            "ai.page",
            r#"{"action":"stop_pages"}"#,
            Command::PageAi(PageAiAction::StopPages(pane)),
        ),
        (
            "ai.skill",
            r#"{"action":"run","skill":"custom-3"}"#,
            Command::Skill(SkillAction::Run {
                pane,
                skill: Skill::Custom(SkillId(3)),
            }),
        ),
        (
            "ai.skill",
            r#"{"action":"run_page","page":2,"x":10,"skill":"summarize"}"#,
            Command::Skill(SkillAction::RunPage {
                pane,
                page: 2,
                x: 10.0,
                y: 0.0,
                skill: Skill::Builtin(PageTask::Summarize),
            }),
        ),
        (
            "ai.skill",
            r#"{"action":"close","ask":4}"#,
            Command::Skill(SkillAction::Close(AskId(4))),
        ),
        ("mark.clear", r#"{}"#, Command::ClearSelection(pane)),
        (
            "page.search",
            r#"{"query":"fox"}"#,
            Command::Search {
                pane,
                query: "fox".into(),
                case_sensitive: false,
            },
        ),
        (
            "read.act",
            r#"{"action":"seek","share":0.5}"#,
            Command::ReadAloudAct(ReadAct::Seek(0.5)),
        ),
        ("route.back", "{}", Command::NavigateBack),
        ("route.forward", "{}", Command::NavigateForward),
        (
            "session.open-recent",
            r#"{"index":2}"#,
            Command::OpenRecentSession(2),
        ),
        (
            "session.remove-recent",
            r#"{"index":1}"#,
            Command::RemoveRecentSession(1),
        ),
    ]
}

pub(super) fn unscripted_variants() -> Vec<Command> {
    let pane = PaneId(1);
    vec![
        Command::ClosePane(pane),
        Command::Page { forward: true },
        Command::AutoScroll,
        Command::LastPage,
        Command::WordList {
            pane,
            pages: vec![],
        },
        Command::Note(pane),
        Command::Explain(pane),
        Command::LookUp(pane),
        #[cfg(not(target_arch = "wasm32"))]
        Command::AttachVocab(std::path::PathBuf::from("words")),
        Command::Pronunciation(Download::Start),
        Command::ToggleReadAloud,
        Command::StopReadAloud,
        Command::SayWord(String::new()),
        Command::StopSaying,
        Command::TryVoice,
        Command::TryVoiceOf(String::new()),
        Command::StopVoiceTry,
        Command::Batch(Vec::new()),
        Command::SetSettings(Box::default()),
        Command::SetAppearance(Appearance::default()),
        Command::SavePreset {
            name: String::new(),
            group: String::new(),
            look: Appearance::default(),
        },
        Command::SetDictionary(Box::default()),
        Command::SetLibraryView(View::default()),
        Command::SetTitlebarPinned(false),
        Command::Update(UpdateAction::Check { manual: true }),
        #[cfg(not(target_arch = "wasm32"))]
        Command::Ai(mareader_settings::Job::Probe),
    ]
}
