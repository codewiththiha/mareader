//! `shot OUT.png [key=value ...]`: renders the app headlessly to look at.

use std::time::{Duration, Instant};

use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use mareader_cefr::{Part, State};
use mareader_engine::backup::Fields;
use mareader_engine::command::Command;
use mareader_engine::dict::Download;
use mareader_engine::library::BookAction;
use mareader_engine::pane::{Arrow, ViewMode};
use mareader_engine::pane::{Fit, Step, ZoomCommand};
use mareader_engine::settings::Tab;
use mareader_engine::space::Room;
use mareader_settings::Provider;
use mareader_ui_egui::MareaderApp;
use mareader_ui_egui::ai::Job;
use mareader_ui_egui::ui_command::{Sent, UiCommand};

#[path = "shot_parts/edit.rs"]
mod edit;
#[path = "shot_parts/opds.rs"]
mod opds_shot;
#[path = "shot_parts/packs.rs"]
mod packs;
#[path = "shot_parts/sessions.rs"]
mod sessions;
#[path = "shot_parts/stress.rs"]
mod stress;
#[path = "shot_parts/waits.rs"]
mod waits;

#[allow(clippy::cognitive_complexity)]
fn main() -> Result<(), String> {
    let mut args = std::env::args().skip(1);
    let out = args.next().ok_or("usage: shot OUT.png [key=value ...]")?;
    let args: Vec<String> = args.collect();
    let custom_state = if args.iter().any(|arg| arg == "custom_backdrop=true") {
        let dir = std::env::temp_dir().join(format!(
            "mareader-shot-backdrop-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        Some(dir)
    } else {
        None
    };
    let mut app = match &custom_state {
        Some(dir) => MareaderApp::kept(dir),
        None => MareaderApp::default(),
    };
    // The AI's folder, for `explain=live`: one per run, so keys are kept.
    let ai_root = std::env::temp_dir().join(format!("mareader-shot-ai-{}", std::process::id()));
    let mut hover = None;
    let mut size = egui::vec2(1200.0, 800.0);
    let mut zooms = Vec::new();
    let mut pane_views = Vec::new();
    let mut deferred = Vec::new();
    let mut queued = Vec::new();
    let mut scroll = 0.0;
    let mut drag = None;
    let mut carry = None;
    let mut nudge = None;
    let mut words = false;
    let mut sounds = false;
    let mut searched = false;
    let mut tabs = 0;
    let mut right = None;
    let mut wait = 0;
    let mut wait_after_clicks = 0;
    let mut wait_per_click = 8;
    let mut scroll_after = 0.0;
    let mut wait_for_opening = true;
    let mut recall_wait: Option<String> = None;
    let mut pause_read_aloud = false;
    let mut read_at = None;
    let mut read_target = None;
    let mut library_after_read_aloud = false;
    let mut library_route_frames = 8;
    let mut live_ai = false;
    let mut assistant_sample = false;
    let mut ai_key = None;
    let mut scripted = false;
    let mut book_details = false;
    let mut book_edit = false;
    // The backup sheet over the first seeded book: `backup_sheet=to`.
    let mut backup_sheet: Option<String> = None;
    // The clashes sheet: every seeded book, twice over: `backup_clash=to`.
    let mut backup_clash: Option<String> = None;
    let mut lookup_results = String::new();
    let mut book_locks: Vec<String> = Vec::new();
    let mut meta_edge = String::new();
    let mut presses: Vec<(bool, String)> = Vec::new();
    let mut word_clicks: Vec<(usize, String)> = Vec::new();
    let mut typed: Option<String> = None;
    let mut seed_space_after_open = false;
    let mut seed_space_masonry = false;
    let mut seed_recent_sessions = false;
    let mut recent_plan: Option<String> = None;
    let mut notes_stress = false;
    let mut thumb_menu = None;
    let mut table_question = false;
    let mut duplicate_question = false;
    let mut finish = edit::Finish::default();
    let mut film = 0usize;
    let mut film_click = None;
    let mut film_hover = None;
    let mut film_cmd = None;
    let mut film_key = None;
    let mut film_activity = false;
    let mut opds_shot: Option<String> = None;
    let mut carry_labels = None;
    for kv in args {
        let (k, v) = kv
            .split_once('=')
            .ok_or(format!("expected key=value, got {kv}"))?;
        if finish.take(k, v)? {
            continue;
        }
        match k {
            // Rest the pointer on a node: `hover_label=Fine-tunes`.
            "hover_label" => presses.push((true, v.replace('_', " "))),
            "hover" => {
                let (x, y) = v.split_once(',').ok_or("hover=x,y")?;
                hover = Some(egui::pos2(
                    x.parse().map_err(|_| "hover x")?,
                    y.parse().map_err(|_| "hover y")?,
                ));
            }
            // A press, move and release once open: `drag=x1,y1,x2,y2`.
            "drag" => {
                let n: Vec<f32> = v.split(',').filter_map(|n| n.parse().ok()).collect();
                let [x1, y1, x2, y2] = n.as_slice() else {
                    return Err("drag=x1,y1,x2,y2".into());
                };
                drag = Some((egui::pos2(*x1, *y1), egui::pos2(*x2, *y2)));
            }
            // A drag held, not let go: `carry=x1,y1,x2,y2`.
            "carry" => {
                let n: Vec<f32> = v.split(',').filter_map(|n| n.parse().ok()).collect();
                let [x1, y1, x2, y2] = n.as_slice() else {
                    return Err("carry=x1,y1,x2,y2".into());
                };
                carry = Some((egui::pos2(*x1, *y1), egui::pos2(*x2, *y2)));
            }
            // A held drag between two labelled cards: `carry_labels=From,To`.
            "carry_labels" => {
                let v = v.replace('_', " ");
                let (from, to) = v.split_once(',').ok_or("carry_labels=From,To")?;
                carry_labels = Some((from.to_owned(), to.to_owned()));
            }
            // The read-aloud pin, once open: `pin=page:char`.
            "pin" => {
                let (page, char) = v.split_once(':').ok_or("pin=page:char")?;
                let spot = mareader_speech::Spot {
                    page: page.parse().map_err(|_| "pin page")?,
                    char: char.parse().map_err(|_| "pin char")?,
                };
                let pane = app.active_pane();
                queued.push(Sent::Engine(Command::PlaceReadMarker { pane, spot }));
            }
            // The pin carried by this much, held: `nudge=dx,dy`.
            "nudge" => {
                let (x, y) = v.split_once(',').ok_or("nudge=dx,dy")?;
                let x: f32 = x.parse().map_err(|_| "nudge dx")?;
                nudge = Some(egui::vec2(x, y.parse().map_err(|_| "nudge dy")?));
            }
            // Applied once the document is open: `zoom=in,in,page`.
            "zoom" => {
                for z in v.split(',') {
                    zooms.push(match z {
                        "in" => ZoomCommand::Step(Step::In),
                        "out" => ZoomCommand::Step(Step::Out),
                        "width" => ZoomCommand::Fit(Fit::Width),
                        "page" => ZoomCommand::Fit(Fit::Page),
                        _ => return Err(format!("zoom: in, out, width or page, not {z}")),
                    });
                }
            }
            // Points to wheel the document down once open.
            "scroll" => scroll = v.parse().map_err(|_| "scroll=points")?,
            // Scrolled once the clicks are done: `scroll_after=620`.
            "scroll_after" => scroll_after = v.parse().map_err(|_| "scroll_after=points")?,
            // Also once open: `view=spread arrows=right,right`.
            "view" => queued.push(Sent::Engine(Command::View(match v {
                "single" => ViewMode::Single,
                "spread" => ViewMode::Spread,
                "vertical" => ViewMode::Vertical,
                "horizontal" => ViewMode::Horizontal,
                _ => {
                    return Err(format!(
                        "view: single, spread, vertical or horizontal, not {v}"
                    ));
                }
            }))),
            "pane_view" => {
                let mut fields = v.split(':');
                let pane: u32 = fields
                    .next()
                    .ok_or("pane_view=pane:mode:fit")?
                    .parse()
                    .map_err(|_| "pane_view: pane number")?;
                if pane == 0 {
                    return Err("pane_view: pane numbers start at 1".into());
                }
                let mode = match fields.next().ok_or("pane_view=pane:mode:fit")? {
                    "single" => ViewMode::Single,
                    "spread" => ViewMode::Spread,
                    "vertical" => ViewMode::Vertical,
                    "horizontal" => ViewMode::Horizontal,
                    _ => {
                        return Err(
                            "pane_view: mode is single, spread, vertical or horizontal".into()
                        );
                    }
                };
                let fit = match fields.next().ok_or("pane_view=pane:mode:fit")? {
                    "width" => Fit::Width,
                    "page" => Fit::Page,
                    _ => return Err("pane_view: fit is width or page".into()),
                };
                if fields.next().is_some() {
                    return Err("pane_view=pane:mode:fit".into());
                }
                pane_views.push((pane, mode, fit));
            }
            "arrows" => {
                for a in v.split(',') {
                    queued.push(Sent::Engine(Command::Arrow(match a {
                        "left" => Arrow::Left,
                        "right" => Arrow::Right,
                        "up" => Arrow::Up,
                        "down" => Arrow::Down,
                        _ => return Err(format!("arrows: left, right, up or down, not {a}")),
                    })));
                }
            }
            // 1-based, like the page entry: `goto=12`.
            "goto" => {
                let page: usize = v.parse().map_err(|_| "goto=page")?;
                queued.push(Sent::Engine(Command::GoTo {
                    pane: app.active_pane(),
                    page: page.saturating_sub(1),
                }));
            }
            // A real imported custom backdrop for picker shots: `custom_backdrop=true`.
            "custom_backdrop" if v == "true" => {
                let path = std::env::current_dir()
                    .map_err(|e| e.to_string())?
                    .join("assets/backdrops/lake-sunrise.jpg");
                queued.push(Sent::Ui(UiCommand::BackdropPicked(path)));
            }
            // The title bar's menus rest at the edge: `title_menu=view`.
            "title_menu" => match v {
                "view" => queued.push(Sent::Ui(UiCommand::ShowViewMenu)),
                "appearance" => queued.push(Sent::Ui(UiCommand::ShowAppearance)),
                _ => return Err("title_menu=view or appearance".into()),
            },
            // The online catalog fixture: `opds=nav` or `opds=books`.
            "opds" => opds_shot = Some(v.to_owned()),
            // Space, open on a room: `space=hub`, `words` or `notes`.
            "space" => {
                let room = Room::parse(v).ok_or("space=hub, words or notes")?;
                queued.push(Sent::Engine(Command::ShowSpace(room)));
            }
            // Settings, open on a tab: `settings=read_aloud`.
            "settings" => {
                // A tab's name, or a downloaded model's id for its own page.
                let model = mareader_speech::MODELS.iter().find(|m| m.id == v);
                let tab = Tab::parse(v).or(model.map(Tab::Model));
                let tab = tab.ok_or("settings=a tab name or a model id")?;
                queued.push(Sent::Engine(Command::OpenSettings(tab)));
            }
            // Debug builds: unlock the Debug tab's live tuning.
            "debug_anim" if v == "true" => {
                #[cfg(debug_assertions)]
                mareader_ui_egui::shared::popup_tuning::unlock();
            }
            // The library, and how many books fill it: `library=show books=3`.
            "library" | "books" => app.set_option(k, v)?,
            // The find bar, once open: `find=true`.
            "find" if v == "true" => queued.push(Sent::Ui(UiCommand::ShowFind)),
            // Searched, on the first hit from the page read: `find=fox`.
            "find" => {
                app.set_option(k, v)?;
                queued.push(Sent::Ui(UiCommand::ShowFind));
                searched = true;
            }
            // A book from the web, fetched first: `epub=https://…/a.epub`.
            "epub" | "pdf" | "cbz" | "cb7" | "cbr"
                if v.starts_with("https://") || v.starts_with("http://") =>
            {
                let path = download(v)?;
                app.set_option(k, &path.to_string_lossy())?;
            }
            // The real word levels, fetched into a temporary folder.
            "cefr" if v == "download" => {
                let dir = std::env::temp_dir().join("mareader-shot-cefr");
                app.set_option(k, &dir.to_string_lossy())?;
                words = true;
            }
            // The real pronunciation pack, fetched: `pronunciation=download`.
            "pronunciation" if v == "download" => {
                let dir = voice_models("absent")?;
                app.set_option("voice_models", &dir.to_string_lossy())?;
                sounds = true;
            }
            // Voice models none, all, or a tune alone: `voice_models=ready`.
            "voice_models" if v == "absent" || v == "ready" || v == "tune" => {
                let dir = voice_models(v)?;
                app.set_option(k, &dir.to_string_lossy())?;
            }
            // Test packs: `fixtures`, or `fixtures_ai` with AI meanings.
            "dictionaries" if v.starts_with("fixtures") => {
                let dir = packs::fixtures(v == "fixtures_ai")?;
                app.set_option(k, &dir.to_string_lossy())?;
            }
            // A real pack for a shot: `download`, or `download_ru`.
            "dictionaries" if v.starts_with("download") => {
                let id = match v {
                    "download" => "wiktionary-en-fr",
                    "download_ru" => "wiktionary-en-ru",
                    _ => return Err("dictionaries=download or download_ru".into()),
                };
                let dir = download_dictionary(id)?;
                app.set_option(k, &dir.to_string_lossy())?;
            }
            // Tab presses once open, so the focus ring shows: `tab=3`.
            "tab" => tabs = v.parse().map_err(|_| "tab=count")?,
            // A right-click once open, so its menu shows: `right=x,y`.
            "right" => {
                let (x, y) = v.split_once(',').ok_or("right=x,y")?;
                right = Some(egui::pos2(
                    x.parse().map_err(|_| "right x")?,
                    y.parse().map_err(|_| "right y")?,
                ));
            }
            // Frames to run before the shot, at 60 a second: `wait=90`.
            "wait" => wait = v.parse().map_err(|_| "wait=frames")?,
            "wait_after_clicks" => {
                wait_after_clicks = v.parse().map_err(|_| "wait_after_clicks=frames")?
            }
            "wait_for_opening" => match v {
                "true" => wait_for_opening = true,
                "false" => wait_for_opening = false,
                _ => return Err("wait_for_opening=true or false".into()),
            },
            "pause_read_aloud" => pause_read_aloud = v == "true",
            // Starts reading at a phrase on a 1-based page: `read_at=14:word`.
            "read_at" => {
                let (page, phrase) = v.split_once(':').ok_or("read_at=page:phrase")?;
                let page: usize = page.parse().map_err(|_| "read_at page")?;
                if page == 0 || phrase.is_empty() {
                    return Err("read_at needs a 1-based page and phrase".into());
                }
                read_at = Some((page - 1, phrase.replace('_', " ")));
            }
            // Pressed by its name, `_` for a space: `click=All_voices`.
            "click" => presses.push((false, v.replace('_', " "))),
            // A click on a word of the page: `word_click=1:quick`.
            "word_click" => {
                let (page, word) = v.split_once(':').ok_or("word_click=page:word")?;
                let page: usize = page.parse().map_err(|_| "word_click page")?;
                if page == 0 || word.is_empty() {
                    return Err("word_click needs a 1-based page and a word".into());
                }
                word_clicks.push((page - 1, word.replace('_', " ")));
            }
            // `recall_wait=writing` shoots while the recall's card is written.
            "recall_wait" => recall_wait = Some(v.to_owned()),
            // Typed into whatever holds the keys: `type=bur`.
            "type" => typed = Some(v.replace('_', " ")),
            // Frames to let each click settle: `click_wait=30`.
            "click_wait" => wait_per_click = v.parse().map_err(|_| "click_wait=frames")?,
            "seed_space_after_open" => seed_space_after_open = v == "true",
            "seed_space_masonry" => seed_space_masonry = v == "true",
            "recent_sessions_demo" => seed_recent_sessions = v == "true",
            "recent_plan" => recent_plan = Some(v.to_owned()),
            "notes_stress" => {
                notes_stress = v == "true";
                if notes_stress {
                    stress::enable(&mut app)?;
                }
            }
            "thumb_menu" => {
                let range = match v.split_once('-') {
                    Some((a, b)) => (
                        a.parse::<usize>().map_err(|_| "thumb_menu=page")?,
                        b.parse::<usize>().map_err(|_| "thumb_menu=start-end")?,
                    ),
                    None => {
                        let page = v.parse::<usize>().map_err(|_| "thumb_menu=page")?;
                        (page, page)
                    }
                };
                thumb_menu = Some(range);
            }
            // First key: a copy import needs a machine with a store.
            "duplicate_question" => {
                let dir = std::env::temp_dir().join("mareader-shot-library");
                let _ = std::fs::remove_dir_all(&dir);
                std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
                app = MareaderApp::wired(mareader_engine::host::Machine::library(dir));
                // The 8-sonnets sample, as one path to import twice.
                let path = std::env::temp_dir().join("a00e164a.epub");
                let bytes = mareader_epub::sample::epub(8, "Sonnets");
                std::fs::write(&path, bytes).map_err(|e| e.to_string())?;
                app.set_option("workers", "0")?;
                duplicate_question = true;
            }
            "table_question" => {
                if v == "book" {
                    let path = std::env::temp_dir().join("mareader-shot-question.epub");
                    let bytes = mareader_epub::sample::epub(8, "Sample");
                    std::fs::write(&path, bytes).map_err(|e| e.to_string())?;
                    app.set_option("epub", &path.to_string_lossy())?;
                }
                table_question = v == "true" || v == "book";
            }
            "scripted" => scripted = v == "true",
            "read_aloud" if v == "true" => queued.push(Sent::Engine(Command::ToggleReadAloud)),
            "explain" if v == "live" => {
                let key = std::env::var("OPENAI_API_KEY")
                    .map_err(|_| "explain=live needs OPENAI_API_KEY")?;
                if key.trim().is_empty() {
                    return Err("explain=live needs OPENAI_API_KEY".into());
                }
                app.set_option("provider", "openai")?;
                app.set_option("ai_dir", &ai_root.to_string_lossy())?;
                live_ai = true;
                ai_key = Some(key);
            }
            "explain" if v == "assistant" => {
                app.set_option(k, v)?;
                assistant_sample = true;
            }
            "library_after_read_aloud" => match v {
                "true" => library_after_read_aloud = true,
                _ => return Err("library_after_read_aloud=true".into()),
            },
            "library_after_read_aloud_frames" => {
                library_route_frames = v
                    .parse()
                    .map_err(|_| "library_after_read_aloud_frames=frames")?;
                if library_route_frames == 0 {
                    return Err("library_after_read_aloud_frames must be positive".into());
                }
            }
            "script" => {
                app.set_option(k, v)?;
                scripted = true;
            }
            // The metadata sheets over the first seeded book.
            "book_details" => book_details = v == "true",
            "book_edit" => book_edit = v == "true",
            "backup_sheet" => backup_sheet = Some(v.to_owned()),
            "backup_clash" => backup_clash = Some(v.to_owned()),
            // Seed states: lookup_results=exact|single|mixed|locked|multi.
            "lookup_results" => lookup_results = v.to_string(),
            // The look to shoot in: `theme=dark` or `theme=light`.
            "theme" => {
                let base = match v {
                    "dark" => mareader_appearance::BaseMode::Dark,
                    "light" => mareader_appearance::BaseMode::Light,
                    _ => return Err("theme=dark or light".into()),
                };
                queued.push(Sent::Engine(Command::SetAppearance(
                    mareader_appearance::Appearance {
                        base,
                        ..Default::default()
                    },
                )));
            }
            // Edge metadata first: `meta_edge=long` or `meta_edge=empty`.
            "meta_edge" => meta_edge = v.to_string(),
            // Locks clicked before the shot: `book_locks=Title,ISBN`.
            "book_locks" => {
                book_locks = v
                    .split(',')
                    .map(|label| label.trim().replace('_', " "))
                    .filter(|label| !label.is_empty())
                    .collect();
            }
            "size" => {
                let (w, h) = v.split_once('x').ok_or("size=WxH")?;
                size = egui::vec2(
                    w.parse().map_err(|_| "width")?,
                    h.parse().map_err(|_| "height")?,
                );
            }
            "selection" | "gloss" | "lookup" | "note" | "noted" | "highlight" | "bookmark"
            | "pick" | "page_ai" | "word_window" | "study_mode" | "study_gate" | "study_deck"
            | "recall" | "skill" | "page_skill" | "study_focus" => {
                deferred.push((k.to_owned(), v.to_owned()));
            }
            // A motion proof: dump N frames after a late trigger fires.
            "film" => film = v.parse().map_err(|_| "film=frames")?,
            "film_click" => film_click = Some(v.replace('_', " ")),
            "film_hover" => film_hover = Some(v.replace('_', " ")),
            "film_cmd" => film_cmd = Some(v.to_owned()),
            "film_key" => film_key = Some(v.to_owned()),
            "film_activity" => film_activity = v == "true",
            // Downloads standing in the stack: `activity=demo` or one kind.
            "activity" => seed_activity(&mut app, v)?,
            _ => app.set_option(k, v)?,
        }
    }
    let mut harness = Harness::builder()
        .allow_missing_glyphs()
        .with_size(size)
        .with_pixels_per_point(edit::SCALE)
        .with_step_dt(1.0 / 60.0)
        .wgpu()
        .with_max_steps(600)
        .build_eframe(|_| app);
    harness.run_steps(4);
    if let Some(key) = ai_key {
        harness
            .state_mut()
            .queue(Sent::Engine(Command::Ai(Job::AddKey(
                Provider::OpenAi,
                key,
            ))));
        for _ in 0..20 {
            harness.run_steps(1);
            std::thread::sleep(Duration::from_millis(50));
        }
    }
    if words {
        harness
            .state_mut()
            .queue(Sent::Engine(Command::Vocab(Download::Start)));
        wait_for_words(&mut harness)?;
    }
    if sounds {
        harness
            .state_mut()
            .queue(Sent::Engine(Command::Pronunciation(Download::Start)));
        wait_for_sounds(&mut harness)?;
    }
    if wait_for_opening {
        wait_for_ready(&mut harness, true, false, 45);
    }
    if notes_stress {
        stress::show(&mut harness);
    }
    if let Some(plan) = &recent_plan {
        sessions::seed_plan(&mut harness, plan)?;
    } else if seed_recent_sessions {
        sessions::seed(&mut harness)?;
    }
    if seed_space_masonry || seed_space_after_open {
        let action = if seed_space_masonry {
            mareader_engine::library::Action::SeedWordMasonry
        } else {
            mareader_engine::library::Action::SeedWords
        };
        harness
            .state_mut()
            .queue(Sent::Engine(Command::Library(action)));
        harness.run_steps(24);
        harness.state_mut().queue(Sent::Engine(Command::ShowSpace(
            mareader_engine::space::Room::Words,
        )));
        harness.run_steps(8);
    }
    if let Some(mode) = &opds_shot {
        opds_shot::seed(&mut harness, mode)?;
    }
    let mut library_shown = false;
    for c in queued {
        let mut from_text = false;
        let c = match c {
            Sent::Engine(Command::ToggleReadAloud) => match read_at.take() {
                Some((page, phrase)) => {
                    from_text = true;
                    let from = read_from_text(harness.state(), page, &phrase)?;
                    read_target = from.at;
                    let pane = harness.state().active_pane();
                    Sent::Engine(Command::ReadAloud { pane, from })
                }
                None => Sent::Engine(Command::ToggleReadAloud),
            },
            other => other,
        };
        harness.state_mut().queue(c);
        if from_text && library_after_read_aloud {
            harness.state_mut().queue(Sent::Ui(UiCommand::ShowLibrary));
            harness.run_steps(library_route_frames);
            library_shown = true;
        } else {
            harness.run_steps(8);
        }
    }
    if library_after_read_aloud && !library_shown {
        harness.state_mut().queue(Sent::Ui(UiCommand::ShowLibrary));
        harness.run_steps(library_route_frames);
    }
    if !meta_edge.is_empty() {
        harness.run_steps(4);
        let book = harness
            .state()
            .library()
            .books()
            .next()
            .map(|found| found.id)
            .ok_or("meta_edge: seed books first (books=N)")?;
        let (title, author, metadata) = match meta_edge.as_str() {
            "long" => {
                let long = "Extraordinary Curious Adventures".repeat(4);
                let metadata = mareader_library::CatalogMetadata {
                    subjects: (0..8)
                        .map(|n| format!("Subject of considerable length number {n}"))
                        .collect(),
                    tags: (0..6)
                        .map(|n| format!("a-very-long-tag-name-{n}"))
                        .collect(),
                    series: Some(long.clone()),
                    series_index: Some("12".into()),
                    description: Some(format!("{long} {long}")),
                    publisher: Some("A Publishing House With an Exceedingly Long Name".into()),
                    identifier: Some("code.google.com.epub-samples.really-long-identifier".into()),
                    ..mareader_library::CatalogMetadata::default()
                };
                (
                    long,
                    Some("An Author With an Exceptionally Long Name for Truncation".into()),
                    metadata,
                )
            }
            _ => (
                "Empty".into(),
                None,
                mareader_library::CatalogMetadata::default(),
            ),
        };
        let action = mareader_engine::library::Action::Book(BookAction::SaveMetaEdit {
            book,
            title,
            author,
            fields: Fields::default(),
            metadata: Box::new(metadata),
        });
        harness
            .state_mut()
            .queue(Sent::Engine(Command::Library(action)));
        harness.run_steps(12);
    }
    if book_details || book_edit {
        harness.run_steps(4);
        let book = harness
            .state()
            .library()
            .books()
            .next()
            .map(|found| found.id)
            .ok_or("book_details: seed books first (books=N)")?;
        let action = if book_edit {
            mareader_engine::library::Action::AskMetaEdit(book)
        } else {
            mareader_engine::library::Action::AskBookDetails(book)
        };
        harness
            .state_mut()
            .queue(Sent::Engine(Command::Library(action)));
        harness.run_steps(12);
    }
    if let Some(name) = backup_sheet {
        harness.run_steps(4);
        let book = harness
            .state()
            .library()
            .books()
            .next()
            .map(|found| found.id)
            .ok_or("backup_sheet: seed books first (books=N)")?;
        let to = std::env::temp_dir().join(name);
        let ask = mareader_engine::library::Action::AskBackupAt {
            books: vec![book],
            to,
        };
        harness
            .state_mut()
            .queue(Sent::Engine(Command::Library(ask)));
        harness.run_steps(12);
    }
    if let Some(name) = backup_clash {
        harness.run_steps(4);
        let once: Vec<_> = harness
            .state()
            .library()
            .books()
            .map(|found| found.id)
            .collect();
        if once.is_empty() {
            return Err("backup_clash: seed books first (books=N)".into());
        }
        // Each book twice: one name, two copies, and the sheet to settle it.
        let mut books = once.clone();
        books.extend(once);
        let to = std::env::temp_dir().join(name);
        let ask = mareader_engine::library::Action::AskBackupAt { books, to };
        harness
            .state_mut()
            .queue(Sent::Engine(Command::Library(ask)));
        harness.run_steps(12);
    }
    if duplicate_question {
        let path = std::env::temp_dir().join("a00e164a.epub");
        let import = || {
            Sent::Engine(Command::Library(mareader_engine::library::Action::Book(
                BookAction::Import {
                    paths: vec![path.clone()],
                    to: None,
                },
            )))
        };
        harness.state_mut().queue(import());
        harness.run_steps(60);
        if harness.query_by_label("Already in your library").is_none() {
            harness.state_mut().queue(import());
            harness.run_steps(60);
        }
        let until = Instant::now() + Duration::from_secs(30);
        while harness.query_by_label("Already in your library").is_none() && Instant::now() < until
        {
            harness.run_steps(3);
            std::thread::sleep(Duration::from_millis(10));
        }
        if harness.query_by_label("Already in your library").is_none() {
            let books = harness.state().library().books().count();
            let asked = harness.state().library_state().questions().count();
            return Err(format!(
                "duplicate question did not appear (books={books}, questions={asked})"
            ));
        }
        harness.run_steps(30);
    }
    // Locks land first so the click finds the row on screen.
    for label in &book_locks {
        let name = format!("Lock {label}");
        let node = harness
            .query_by_label(&name)
            .ok_or(format!("book_locks: no lock named {label}"))?;
        node.click();
        harness.run_steps(4);
    }
    if !lookup_results.is_empty() {
        harness.run_steps(4);
        let book = harness
            .state()
            .library()
            .books()
            .next()
            .map(|found| found.id)
            .ok_or("lookup_results: seed books first (books=N)")?;
        let found = harness
            .state()
            .library()
            .book(book)
            .ok_or("lookup_results: no such book")?;
        let meta = found.catalog_metadata();
        let query = mareader_engine::library::CatalogQuery {
            title: found.title.value.clone(),
            author: found.author.value.clone().unwrap_or_default(),
            isbn: meta.isbn.clone().unwrap_or_default(),
            language: meta.language.clone().unwrap_or_default(),
        };
        let applied = mareader_engine::library::CatalogCandidate {
            provider: "Open Library".into(),
            confidence: 100,
            title: found.title.value.clone(),
            author: found.author.value.clone(),
            metadata: Default::default(),
        };
        let update = mareader_engine::library::CatalogCandidate {
            provider: "Open Library".into(),
            confidence: 92,
            title: format!("{} (catalog edition)", found.title.value),
            author: found.author.value.clone(),
            metadata: mareader_library::CatalogMetadata {
                publisher: Some("Catalog Publishing House".into()),
                published: Some("2011-05-04".into()),
                isbn: Some("9780306406157".into()),
                ..Default::default()
            },
        };
        let abridged = mareader_engine::library::CatalogCandidate {
            provider: "Open Library".into(),
            confidence: 61,
            title: format!("{} (abridged)", found.title.value),
            author: found.author.value.clone(),
            metadata: mareader_library::CatalogMetadata {
                publisher: Some("Another Catalog Press".into()),
                ..Default::default()
            },
        };
        let candidates = match lookup_results.as_str() {
            "exact" => vec![applied],
            "single" => vec![update],
            "mixed" => vec![applied, update],
            "locked" => {
                let mut only_title = applied.clone();
                only_title.title = format!("{} (catalog edition)", found.title.value);
                vec![only_title]
            }
            "multi" | "true" => vec![update, abridged],
            _ => return Err("lookup_results=exact|single|mixed|locked|multi".into()),
        };
        harness
            .state_mut()
            .seed_library_lookup(book, query, candidates);
        harness.run_steps(16);
    }
    if let Some(target) = read_target {
        for _ in 0..64 {
            if read_at_visible(&harness, target) {
                break;
            }
            let after = harness
                .state()
                .read_aloud()
                .reading_spot()
                .is_some_and(|(page, chars)| {
                    page > target.page
                        || (page == target.page
                            && chars.is_some_and(|range| range.start > target.char))
                });
            if after && let Some(previous) = harness.query_by_label("Previous sentence") {
                previous.click();
            }
            harness.run_steps(1);
        }
        if !read_at_visible(&harness, target) {
            return Err(format!(
                "read_at: target {target:?}, current {:?}",
                harness.state().read_aloud().reading_spot()
            ));
        }
    }
    for (pane, mode, fit) in pane_views.iter().copied() {
        harness.state_mut().set_option("focus", &pane.to_string())?;
        harness.state_mut().queue(Sent::Engine(Command::View(mode)));
        harness.run_steps(8);
        harness
            .state_mut()
            .queue(Sent::Engine(Command::Zoom(ZoomCommand::Fit(fit))));
        harness.run_steps(16);
    }
    if !pane_views.is_empty() {
        harness.state_mut().set_option("focus", "1")?;
    }
    if pause_read_aloud {
        let pause = harness
            .query_by_label("Pause")
            .ok_or("no read-aloud player to pause")?;
        pause.click();
        harness.run_steps(8);
    }
    if searched {
        harness.run_steps(60);
    }
    for z in zooms {
        harness.state_mut().queue(Sent::Engine(Command::Zoom(z)));
        harness.run_steps(16);
    }
    if scroll != 0.0 {
        harness.hover_at((size / 2.0).to_pos2());
        harness.event(egui::Event::MouseWheel {
            unit: egui::MouseWheelUnit::Point,
            delta: egui::vec2(0.0, -scroll),
            phase: egui::TouchPhase::Move,
            modifiers: egui::Modifiers::NONE,
            source: egui::MouseWheelSource::Wheel,
        });
        harness.run_steps(40);
    }
    let lookup = deferred.iter().any(|(key, _)| key == "lookup");
    let studying = deferred.iter().any(|(key, _)| key.starts_with("study_"));
    let recall = deferred.iter().any(|(key, _)| key == "recall");
    let frames = deferred.len().saturating_mul(8);
    for (key, value) in deferred {
        harness.state_mut().set_option(&key, &value)?;
    }
    harness.run_steps(frames);
    if studying || recall {
        match recall_wait.as_deref() {
            Some("writing") => waits::writing(&mut harness),
            Some("deck") => waits::deck(&mut harness),
            Some(other) => return Err(format!("recall_wait: writing or deck, not {other}")),
            None => waits::study(&mut harness, recall),
        }
    }
    if live_ai {
        wait_for_ai_answer(&mut harness)?;
    }
    if assistant_sample {
        wait_for_assistant_answer(&mut harness)?;
    }
    if lookup {
        waits::dictionary(&mut harness)?;
    }
    if let Some(by) = nudge {
        let pin = harness.query_by_label(mareader_ui_egui::read_aloud::marker::LABEL);
        let from = pin.ok_or("no pin to nudge")?.rect().center();
        carry = Some((from, from + by));
    }
    if let Some((from_label, to_label)) = &carry_labels {
        let from = harness
            .query_by_label(from_label)
            .ok_or(format!("no card named {from_label}"))?
            .rect()
            .center();
        let to_rect = harness
            .query_by_label(to_label)
            .ok_or(format!("no card named {to_label}"))?
            .rect();
        // The card's edge moves the hole; its middle only asks to stack.
        let to = to_rect.left_center() + egui::vec2(to_rect.width() * 0.15, 0.0);
        carry = Some((from, to));
    }
    let held = carry.map(|c| (c, false));
    if let Some(((from, to), release)) = drag.map(|d| (d, true)).or(held) {
        let press = |pos, pressed| egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        harness.hover_at(from);
        harness.event(press(from, true));
        harness.run_steps(2);
        for k in 1..=8 {
            harness.hover_at(from + (to - from) * (k as f32 / 8.0));
            harness.run_steps(1);
        }
        if release {
            harness.event(press(to, false));
        }
        let settle = if release {
            4
        } else if film > 0 {
            0
        } else {
            50
        };
        harness.run_steps(settle);
    }
    if let Some((start, end)) = thumb_menu {
        for page in start..=end {
            let label = format!("Page {page}");
            harness
                .get_by_label(&label)
                .click_modifiers(egui::Modifiers::COMMAND);
            harness.run_steps(2);
        }
        let target = format!("Page {start}");
        harness.get_by_label(&target).click_secondary();
        harness.run_steps(4);
    }
    if table_question {
        let pane = harness.state().active_pane();
        let reading = harness
            .state()
            .documents()
            .reading(pane)
            .ok_or("table question needs a book")?;
        let at = (0..reading.document.page_count())
            .find_map(|page| {
                let layer = reading.document.text_layer(page).ok()?;
                layer.tables.first().map(|_| page)
            })
            .ok_or("no table in the book")?;
        let mut settings = harness.state().settings().clone();
        settings.read_aloud.skips.tables = mareader_settings::Skip {
            on: true,
            ask: true,
        };
        harness.state_mut().set_settings(settings);
        let from = mareader_engine::read_aloud::ReadFrom {
            anchor: None,
            at: Some(mareader_speech::Spot {
                page: at.saturating_sub(1),
                char: 0,
            }),
            until: None,
        };
        harness
            .state_mut()
            .queue(Sent::Engine(Command::ReadAloud { pane, from }));
        let until = Instant::now() + Duration::from_secs(30);
        while harness.query_by_label("Read the table").is_none() && Instant::now() < until {
            harness.run_steps(3);
            std::thread::sleep(Duration::from_millis(10));
        }
        if harness.query_by_label("Read the table").is_none() {
            return Err("table question did not appear".into());
        }
        harness.run_steps(30);
    }
    if let Some(pos) = right {
        harness.hover_at(pos);
        harness.run_steps(1);
        for pressed in [true, false] {
            harness.event(egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Secondary,
                pressed,
                modifiers: egui::Modifiers::NONE,
            });
            harness.run_steps(1);
        }
        harness.run_steps(4);
    }
    if scripted {
        wait_for_scripts(&mut harness)?;
    }
    wait_for_ready(&mut harness, wait_for_opening, true, 20);
    harness.run_steps(wait);
    for (hovered, label) in &presses {
        // `Name@2` clicks the second node named so, for words said twice.
        let (name, nth) = match label.rsplit_once('@') {
            Some((name, n)) => match n.parse::<usize>() {
                Ok(n) => (name, n),
                Err(_) => (label.as_str(), 1),
            },
            None => (label.as_str(), 1),
        };
        let node = harness
            .query_all_by_label(name)
            .nth(nth.saturating_sub(1))
            .ok_or(format!("nothing named {name}"))?;
        if *hovered {
            node.hover();
            harness.run_steps(30);
        } else {
            node.click();
            harness.run_steps(wait_per_click);
        }
    }
    for (page, word) in &word_clicks {
        let at = word_spot(harness.state(), *page, word)?;
        harness.hover_at(at);
        harness.run_steps(2);
        for pressed in [true, false] {
            harness.event(egui::Event::PointerButton {
                pos: at,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: egui::Modifiers::NONE,
            });
            harness.run_steps(1);
        }
        harness.run_steps(wait_per_click.max(8));
    }
    if let Some(text) = &typed {
        harness.event(egui::Event::Text(text.clone()));
        harness.run_steps(wait_per_click.max(20));
    }
    harness.run_steps(wait_after_clicks);
    if scroll_after != 0.0 {
        harness.hover_at((size / 2.0).to_pos2());
        harness.event(egui::Event::MouseWheel {
            unit: egui::MouseWheelUnit::Point,
            delta: egui::vec2(0.0, -scroll_after),
            phase: egui::TouchPhase::Move,
            modifiers: egui::Modifiers::NONE,
            source: egui::MouseWheelSource::Wheel,
        });
        harness.run_steps(40);
    }
    for _ in 0..tabs {
        harness.key_press(egui::Key::Tab);
        harness.run_steps(4);
    }
    if let Some(p) = hover {
        harness.hover_at(p);
        harness.run_steps(45);
    }
    finish.press(&mut harness)?;
    if film > 0 {
        if let Some(spec) = &film_cmd {
            let (key, value) = spec.split_once(':').unwrap_or((spec, "true"));
            harness.state_mut().set_option(key, value)?;
            harness.run_steps(1);
        }
        if let Some(name) = &film_key {
            let key = egui::Key::from_name(name).ok_or(format!("no key named {name}"))?;
            harness.key_press(key);
            harness.run_steps(1);
        }
        return capture_film(
            &mut harness,
            &finish,
            &out,
            film,
            film_click,
            film_hover,
            film_activity,
        );
    }
    let image = finish.touch(harness.render()?);
    image.save(&out).map_err(|e| e.to_string())?;
    println!("{out}");
    Ok(())
}

/// Fires one late trigger, then dumps `film` consecutive frames as OUT-###.png.
///
/// The page is settled first, so the only motion in the strip is the
/// trigger's own: the engine driving the surface, frame by frame.
fn capture_film(
    harness: &mut Harness<'_, MareaderApp>,
    finish: &edit::Finish,
    out: &str,
    film: usize,
    click: Option<String>,
    hover: Option<String>,
    activity: bool,
) -> Result<(), String> {
    if let Some(label) = click {
        let node = harness
            .query_by_label(&label)
            .ok_or(format!("nothing named {label}"))?;
        node.click();
        harness.run_steps(1);
    }
    if let Some(label) = hover {
        harness
            .query_by_label(&label)
            .ok_or(format!("nothing named {label}"))?
            .hover();
        harness.run_steps(1);
    }
    if activity {
        use mareader_engine::page_ai::{Action, How};
        use mareader_settings::PageTask;
        let pane = harness.state().active_pane();
        harness
            .state_mut()
            .queue(Sent::Engine(Command::PageAi(Action::Run {
                pane,
                page: 0,
                task: PageTask::Simplify,
                how: How::default(),
            })));
        harness.run_steps(1);
    }
    let stem = out.trim_end_matches(".png");
    for i in 0..film {
        let image = finish.touch(harness.render()?);
        let path = format!("{stem}-{i:03}.png");
        image.save(&path).map_err(|e| e.to_string())?;
        harness.run_steps(1);
    }
    println!("{out} film={film}");
    Ok(())
}

/// The middle of `phrase` on `page`, on screen: where a click there lands.
fn word_spot(app: &MareaderApp, page: usize, phrase: &str) -> Result<egui::Pos2, String> {
    let at = read_from_text(app, page, phrase)?
        .at
        .ok_or("word_click: no spot on the page")?;
    let pane = app.active_pane();
    let docs = app.documents();
    let layer = docs
        .reading(pane)
        .ok_or("word_click needs an open document")?
        .document
        .text_layer(page)
        .map_err(|_| format!("word_click: no text on page {}", page + 1))?;
    let glyph = layer
        .text
        .chars()
        .get(at.char)
        .ok_or("word_click: the word runs past the page")?;
    let sheet = docs
        .sheets(pane)
        .iter()
        .find(|s| s.page == page)
        .ok_or("word_click: the page is not on screen")?;
    Ok(sheet.to_screen(glyph.bounds).center())
}

fn read_from_text(
    app: &MareaderApp,
    page: usize,
    phrase: &str,
) -> Result<mareader_engine::read_aloud::ReadFrom, String> {
    let pane = app.active_pane();
    let reading = app
        .documents()
        .reading(pane)
        .ok_or("read_at needs an open document")?;
    let layer = reading
        .document
        .text_layer(page)
        .map_err(|_| format!("read_at: no text on page {}", page + 1))?;
    let chars: Vec<_> = layer
        .text
        .chars()
        .iter()
        .enumerate()
        .filter_map(|(i, c)| (!c.ch.is_whitespace()).then_some((c.ch.to_ascii_lowercase(), i)))
        .collect();
    let phrase: Vec<_> = phrase
        .chars()
        .filter(|c| !c.is_whitespace())
        .map(|c| c.to_ascii_lowercase())
        .collect();
    if phrase.is_empty() {
        return Err("read_at needs a phrase with letters".into());
    }
    let start = chars
        .windows(phrase.len())
        .position(|window| window.iter().map(|(c, _)| *c).eq(phrase.iter().copied()))
        .ok_or(format!("read_at: phrase not found on page {}", page + 1))?;
    let char = chars[start].1;
    Ok(mareader_engine::read_aloud::ReadFrom {
        anchor: None,
        at: Some(mareader_speech::Spot { page, char }),
        until: None,
    })
}

fn read_at_visible(harness: &Harness<'_, MareaderApp>, target: mareader_speech::Spot) -> bool {
    harness
        .state()
        .read_aloud()
        .reading_spot()
        .is_some_and(|(page, chars)| {
            page == target.page && chars.is_some_and(|range| range.contains(&target.char))
        })
}

/// Stands downloads mid-flight: `demo` is every kind, else one by name.
fn seed_activity(app: &mut MareaderApp, what: &str) -> Result<(), String> {
    let many = what
        .strip_prefix("many")
        .and_then(|n| n.parse::<usize>().ok());
    match what {
        "demo" | "import" | "book" | "dict" | "voice" | "sounds" | "vocab" => {}
        _ if many.is_some() => {}
        _ => {
            return Err("activity=demo, import, book, dict, voice, sounds, vocab or many12".into());
        }
    }
    if let Some(n) = many {
        for i in 0..n {
            let key = format!("Book {i}");
            app.seed_opds_downloading("Many Catalog", &key);
            app.seed_opds_progress("Many Catalog", &key, 50, 100);
        }
        return Ok(());
    }
    let each = |kind: &str| what == "demo" || what == kind;
    if each("import") {
        app.seed_walk("Books");
    }
    if each("book") {
        app.seed_opds_downloading("Demo Catalog", "A Demo Book");
        app.seed_opds_progress("Demo Catalog", "A Demo Book", 50, 100);
    }
    if each("dict") {
        let session = app.session();
        if let Some(pack) = mareader_dict::PACKS
            .iter()
            .find(|p| *session.dict().state(p) == mareader_dict::State::Absent)
        {
            app.seed_dict_fetching(pack);
        }
    }
    if each("voice") {
        let item = mareader_speech::Item::Model(mareader_speech::MODELS[0].id);
        app.seed_voice_fetching(item);
    }
    if each("sounds") {
        app.seed_sounds_fetching();
    }
    if each("vocab") {
        app.seed_vocab_fetching();
    }
    Ok(())
}

fn download(url: &str) -> Result<std::path::PathBuf, String> {
    let name = url.rsplit('/').next().filter(|n| !n.is_empty());
    let dir = std::env::temp_dir().join("mareader-shot-books");
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let path = dir.join(name.unwrap_or("book"));
    let ok = std::process::Command::new("curl")
        .args(["-sfL", "--retry", "2", "-o"])
        .arg(&path)
        .arg(url)
        .status()
        .map_err(|e| format!("curl: {e}"))?
        .success();
    match ok {
        true => Ok(path),
        false => Err(format!("couldn't fetch {url}")),
    }
}

fn download_dictionary(id: &str) -> Result<std::path::PathBuf, String> {
    let pack = mareader_dict::PACKS
        .iter()
        .find(|pack| pack.id == id)
        .ok_or(format!("no pack {id}"))?;
    let dir = std::env::temp_dir().join(format!("mareader-shot-dict-{}", std::process::id()));
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let db = mareader_dict::db_file(&dir, pack);
    let mut failures = Vec::new();
    for url in pack.urls() {
        let result = download(&url).and_then(|parquet| {
            mareader_dict::build(&parquet, &db)
                .map(|_| ())
                .map_err(|e| format!("dictionary convert: {e}"))
        });
        match result {
            Ok(()) => return Ok(dir),
            Err(error) => failures.push(error),
        }
    }
    Err(format!("dictionary pack: {}", failures.join("; ")))
}

/// Waits until the open word card has a completed hosted answer.
fn wait_for_ai_answer(harness: &mut Harness<'_, MareaderApp>) -> Result<(), String> {
    let until = Instant::now() + Duration::from_secs(60);
    loop {
        harness.run_steps(1);
        let by = {
            let study = harness.state().study();
            study
                .card_answer()
                .is_some()
                .then(|| study.card_by().unwrap_or_default().to_owned())
        };
        if let Some(by) = by {
            if !by.starts_with("OpenAI") {
                return Err("AI explanation: expected an OpenAI answer".into());
            }
            harness.run_steps(4);
            return Ok(());
        }
        if Instant::now() > until {
            return Err("AI explanation: timed out waiting for OpenAI".into());
        }
        std::thread::sleep(Duration::from_millis(100));
    }
}

/// Waits until the sample word has its complete assistant-generated answer.
fn wait_for_assistant_answer(harness: &mut Harness<'_, MareaderApp>) -> Result<(), String> {
    let until = Instant::now() + Duration::from_secs(10);
    loop {
        harness.run_steps(1);
        let by = {
            let study = harness.state().study();
            study
                .card_answer()
                .is_some()
                .then(|| study.card_by().unwrap_or_default().to_owned())
        };
        if let Some(by) = by {
            if by != "Assistant-generated sample" {
                return Err("AI sample: unexpected answer source".into());
            }
            harness.run_steps(4);
            return Ok(());
        }
        if Instant::now() > until {
            return Err("AI sample: timed out waiting for its answer".into());
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}

/// Steps until the scripts have answered every click, for a minute at most.
fn wait_for_scripts(harness: &mut Harness<'_, MareaderApp>) -> Result<(), String> {
    let (until, mut calm) = (Instant::now() + Duration::from_secs(60), 0);
    while calm < 10 {
        harness.run_steps(1);
        calm = usize::from(harness.state().scripts_settled()) * (calm + 1);
        if Instant::now() > until {
            let state = harness.state().scripts_state();
            return Err(format!("scripts: timed out ({state})"));
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    Ok(())
}

/// Frames until typesetting, scroll glides, and pending renders settle.
fn wait_for_ready(harness: &mut Harness<'_, MareaderApp>, settled: bool, renders: bool, secs: u64) {
    let (start, mut stable) = (Instant::now(), 0usize);
    while start.elapsed() < Duration::from_secs(secs) {
        let s = harness.state();
        let drift = s.documents().drifting(s.active_pane()).unwrap_or(false);
        let docs = s.session().documents();
        let ok = (!settled || docs.settled()) && (!renders || (!drift && docs.pending() == 0));
        stable = usize::from(ok) * (stable + 1);
        if stable >= 4 {
            break;
        }
        harness.run_steps(1);
        if !ok && !drift {
            std::thread::sleep(Duration::from_millis(20));
        }
    }
}

/// Steps until the pronunciation pack is in, for two minutes at most.
fn wait_for_sounds(harness: &mut Harness<'_, MareaderApp>) -> Result<(), String> {
    let until = Instant::now() + Duration::from_secs(120);
    while !harness.state().sounds().ready() {
        if let mareader_speech::Stage::Failed(why) = harness.state().sounds().stage() {
            return Err(format!("pronunciation: {why}"));
        }
        if Instant::now() > until {
            return Err("pronunciation: timed out".into());
        }
        harness.run_steps(1);
        std::thread::sleep(Duration::from_millis(100));
    }
    harness.run_steps(4);
    Ok(())
}

/// Steps until the word levels are in, for two minutes at most.
fn wait_for_words(harness: &mut Harness<'_, MareaderApp>) -> Result<(), String> {
    let until = Instant::now() + Duration::from_secs(120);
    loop {
        harness.run_steps(1);
        match harness.state().vocab().state(Part::Dataset) {
            State::Ready => break,
            State::Failed(why) => return Err(format!("word levels: {why}")),
            _ if Instant::now() > until => return Err("word levels: timed out".into()),
            _ => std::thread::sleep(Duration::from_millis(100)),
        }
    }
    harness.run_steps(12);
    Ok(())
}

fn voice_models(which: &str) -> Result<std::path::PathBuf, String> {
    let dir = std::env::temp_dir().join("mareader-shot-voice-models");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let models: Vec<_> = match which {
        "ready" => mareader_speech::MODELS.iter().collect(),
        "tune" => vec![&mareader_speech::CANORA_TR],
        _ => return Ok(dir),
    };
    for model in models {
        let extra = model.voices.iter().take(4).flat_map(|v| v.files());
        let builds = [model.builds.first(), model.builds.last()];
        let builds = builds.into_iter().flatten().flat_map(|b| b.files());
        for f in model.core().into_iter().chain(builds).chain(extra) {
            let path = dir.join(model.id).join(f.path);
            if let Some(parent) = path.parent() {
                std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
            }
            let file = std::fs::File::create(&path).map_err(|e| e.to_string())?;
            file.set_len(f.bytes).map_err(|e| e.to_string())?;
        }
    }
    Ok(dir)
}
