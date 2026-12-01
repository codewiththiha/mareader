# Shared code

> **Index:** [`AGENTS.md`](../AGENTS.md) · [`Docs map`](README.md) · **Related:** [`guides/shape-and-tests.md`](guides/shape-and-tests.md) · [`guides/ui-and-resources.md`](guides/ui-and-resources.md) · [`architecture.md`](architecture.md) · [`design.md`](design.md) · [`ui-layers.md`](ui-layers.md)

Search this index and the code before introducing a new helper. Every new
cross-module helper or test fixture belongs in the lowest owning module below
and gets a line here in the same commit:

- **Tier 1 (`crates/ui-egui/src/shared/`):** toolkit-level egui controls, menus,
  popovers, pickers, folds, chips, scroll fades, text truncation and motion
  primitives (never naming feature state).
- **Tier 2 (`crates/ui-egui/src/<feature>/shared/`):** helpers shared inside one
  feature, composing strictly downward onto `crate::shared` (never imported
  sideways by sibling features; promote to `crate::shared` on the second feature
  caller).
- **Test fixtures & harnesses:** keep a module's unit tests inline in
  `#[cfg(test)] mod tests` inside that `.rs` file (never split across inline and
  external files, and never `*_tests.rs`); put unit-test helpers in
  `src/test_support.rs` (or `testing::ui_harness` for headless egui widgets) and
  public-API integration fixtures in `tests/common/mod.rs` or
  `tests/support/mod.rs` under single-binary `autotests = false`
  (`tests/main.rs`) suites.

| Name | Path | Contract |
| --- | --- | --- |
| ByteLruCache | `crates/engine/src/lru.rs` | Byte- and entry-bounded icon cache; eviction and capacity live here. |
| PackKey | `crates/ui-egui/src/icons/mod.rs` | One pack/size cache key for animated atlases and resting glyphs. |
| shared UI (root) | `crates/ui-egui/src/shared/mod.rs` | Re-exports all Tier 1 `ui-egui` primitives (`backdrop`, `buttons`, `cascade`, `checkbox`, `chrome`, `control`, `crossfade`, `dropdown`, `feedback`, `floating_label`, `fold`, `forms`, `help_dot`, `hover_guard`, `input_field`, `lift`, `loading_mark`, `menus`, `motion`, `pickers`, `popovers`, `scroll`, `segmented`, `selection`, `side_list`, `tab_bar`, `text`). |
| buttons / forms / checkbox | `crates/ui-egui/src/shared/{buttons,forms,checkbox,chrome}.rs` | `icon_button*`, `small_icon_button`, `primary_button`, `checkbox`, `checkbox_labeled`, `switch`, `stepper`, `choices`, `combo`, `vrule`, `panel_empty` and `CaptionStyle`. |
| input_field | `crates/ui-egui/src/shared/input_field.rs` | `InputField`, `input` and `input_multiline` with lead/clear icons, placeholder, AccessKit labels, focus ring and `InputResponse`. |
| segmented / tab_bar | `crates/ui-egui/src/shared/{segmented,tab_bar}.rs` | Animated pill `segments` / `segments_of` / `segments_width`, `tab_bar` / `tab_bar_badged` and hairline `underline_tabs` (all driven by `motion::slide`). |
| menus / popovers | `crates/ui-egui/src/shared/{menus,popovers}.rs` | `menu_row*`, `menu_check_row`, `menu_switch*`, `menu_rule`, `menu_section`, `submenu_row`, `context_menu*` (`POPOVER` z-tier), `close_on_key` and `MENU_W` / `GROUPED_MENU_W`. |
| fold | `crates/ui-egui/src/shared/fold.rs` | `Fold`, `is_open`, `paint_chevron_turn` and `crossfade_body` for animated disclosure sections. |
| scroll / text | `crates/ui-egui/src/shared/{scroll,text}.rs` | `scroll_fades`, `edge_fade_shapes` and `vertical_fade_mesh` for scroll-area fades; `elided`, `one_line` and `wrap_elided` for single- and multi-line ellipsis truncation. |
| backdrop / lift / transitions | `crates/ui-egui/src/shared/{backdrop,lift,hover_guard,crossfade,floating_label,loading_mark}.rs` | `Backdrop` scrims, `Lift` card morph/return overlay, `hover_guard` edge dwell protection, `crossfade` live look/pane snapshots, `floating_label` reading pill chrome and `loading_mark`. |
| chrome / reading UI | `crates/ui-egui/src/chrome/`, `crates/ui-egui/src/reading/` | Top-level menus, command palette, shortcuts, keymap and platform helpers (`chrome/`) and in-book overlays, selection bubble, footnotes, image viewer, outline, reach, sights, vocab shading and word cards (`reading/`), re-exported at crate root. |
| domain shared UI | `crates/ui-egui/src/{space,settings_window,dict,library,study_mode}/shared/` | Feature-scoped shared helpers (`space/shared/selection`, `settings_window/shared/{rows,folds,pickers}`, `dict/shared/{entry,look,sense}`, `library/shared/missing`, `study_mode/shared/controls`) kept private to their domain until two features share them. |
| modal / ConfirmAlert | `crates/ui-egui/src/modal.rs` | `Dialog` (`MODAL` z-tier, scrim, Escape/outside-click dismiss), `ConfirmAlert` (two-button confirmation alerts, optional icon/tint, destructive confirm), `header_bar` (search + Esc header), and `buttons`. |
| cascade / pickers | `crates/ui-egui/src/shared/{cascade,pickers,dropdown}.rs` | Hover-corridor nested submenu popups (`CascadeSpec`) and searchable/branching dropdown pickers (`ComboSpec`, `picker_box`, `picker_option`, `picker_branch`, `select_with`). |
| feedback / MultiSelect | `crates/ui-egui/src/shared/{feedback,selection}.rs` | Keycap pills (`paint_keycap`, `keycap_pill`, `keycap_legend`), status/CEFR chips (`pill_tag`, `accent_chip`, `muted_chip`, `count_pill`, `cefr_chip*`), colour swatches (`custom_color_button`, `swatch_dot`), and ordered `MultiSelect<K, V>`. |
| resize | `crates/ui-egui/src/resize.rs` | Frameless window and floating-card edge/corner resize hit-testing (`edges`, `rect_edges`, `band`, `cursor_for`). |
| nn-core | `crates/nn-core` | Dependency-free L0 SIMD, protobuf wire, ordered-token seed derivation, and SplitMix64 stepping; Box-Muller uniform draws are shared by Kokoro, VITS, and Phonon. |
| parity-kit | `tools/parity-kit/src/lib.rs` | Float input, correlation, envelope, edit distance and rounded PCM WAV output for Kitten, Piper, Phonon and Kokoro parity tools. |
| testing::ui_harness | `crates/ui-egui/src/lib.rs` | Headless `egui_kittest::Harness` builder with workspace fonts installed and animations disabled for isolated widget and view unit tests. |
| tests/common | `crates/ui-egui/tests/common/mod.rs`; `crates/epub/tests/common/mod.rs` | Shared integration drivers, pixel luma, and page-zero text selection; suite-specific fixtures and reader aliases retain their original settings. |
| engine registry fixtures | `crates/engine/tests/registry/` | Shared scripted `Session`, temp library/book builders, and command round-trip helpers under `crates/engine/tests/main.rs`. |
| assist test support | `crates/assist/tests/support/mod.rs` | Scripted server runtime, bounded polling, keyless `Assist`/`AiSettings` builders, and structured JSON task answers shared by assist integration suites. |
| dict test support | `crates/dict/tests/common/mod.rs` | One inline `ask` helper consumes and verifies a ticket response; pack fixtures remain suite-owned. |
| Space test support | `crates/engine/src/space/test_support.rs` | Synthetic book creation shared by Space row and tally tests. |
| library test support | `crates/library/src/tests/support.rs` | cfg(test)-only opened-book, page, unsent-book and measurement fixtures for library tests. |
| masonry packing | `crates/engine/src/layout/masonry.rs` | `pack(items, columns, gap, height)` returns ordered item indices per shortest-height column. Callers measure and draw their own cards. |
| Space card grid | `crates/ui-egui/src/space/card_grid.rs` | Shared 320-point minimum, 12-point gutter and four-column cap for Notes and saved AI note cards; uses the common masonry packer. |
| help_dot | `crates/ui-egui/src/shared/help_dot.rs` | The "?" beside a heading: hover shows its card, a click pins it; paragraphs are (bold lead, words). Settings uses it through `section_help`. |
| counted | `crates/engine/src/library/mod.rs` | Sole counted-book label helper shared across library views. |
| preset labels | `crates/ui-egui/src/dial_deck/presets.rs` | Shared `mode_icon`, `noise_label` and `strength_percent` formatting for appearance and dial widgets. |
| motion | `crates/ui-egui/src/shared/motion.rs` | Shared entrance easing, cubic `ease_out`, `slide` pill indicator state, motion timing, and clamped smoothstep for UI transitions; callers pass their own duration. |
| off_thread | `crates/engine/src/word_marks.rs` | One result from a named thread, or in the frame when inline or on wasm; wakes once sent. Word lists, study decks and study page sizes. |
| stable_hash | `crates/engine/src/lib.rs` | Deterministic hash helper shared by Page AI, transcripts and triggers; unrelated direct `DefaultHasher` uses remain local. |
| Pending | `crates/study/src/pending.rs` | Every AI job as the engine sees it: `news()` gives `Partial`, then `Done`; `take()` skips to the end; `queued()` says it waits in line for a model; drop cancels. `Writing`, `CardJob` and `JudgeJob` are aliases; assist's `Running` and the scripted `Once<T>` implement it. `Answerers` is the engine's one port. |
| CardWriter | `crates/study/src/mode/cards.rs` | Who writes a deck's backs: `write` hands back a `CardJob` (a `Pending`), cancelled by drop. Assist's `Assist::cards`, its `SampleCards` (a model's long JSON answer, for shots) and the scripted `Practice` implement it, so the engine never names assist. |
| Backs | `crates/engine/src/study_mode/backs.rs` | Backs written per word, sentence hash and writer id for the session, shared by every deck through `Writer`; a deck asks only for the misses. |
| Judge | `crates/study/src/mode/judge.rs` | Who judges a recall's answer: `judge` hands back a `JudgeJob` (a `Pending`), cancelled by drop. Assist's `Assist::judge` and `Practice` implement it. `Once<T>` in `cards.rs` is the scripted job for both traits. |
| Dispatcher | `crates/assist/src/dispatch.rs` | What every AI job starts from: the runtime, the queue and the settings followed, swapped as one `Arc`. Ports hold a clone and read the route when a job starts. `jobs()` lists what is queued and running, as `JobInfo`, for Settings. |
| Asker / Backups | `crates/assist/src/slots.rs`, `crates/settings/src/ai_backups.rs` | `Asker` is a task and the class it queues as; `Followed::asker` reads the reader's pick, and `From<TaskId>` gives the usual class. `Backups` is the global ordered fallback list: `ids()` resolves automatic or arranged, `AiSettings::backups()` the presets. |
| Recalling | `crates/engine/src/study_mode/recalling.rs` | The open recall: its word, the back asked through `Writer`, the judge's job; `step` takes both in and says when a correct answer ends it. |
| spot / click | `crates/ui-egui/tests/common/levels.rs` | Kittest: the screen point of a word on page 0, and a click on it. |
| word_band | `crates/cefr/src/levels.rs` | A word's CEFR band as the book's shading reads it. `plan_chars` and Proactive decks (`Read::band`) both use it, so a card is always a shaded word. |
| Ahead | `crates/engine/src/study_mode/run.rs` | A deck made past the gate (making, ready or failed); `Run::take_ahead` hands it to the gate, `trim_ahead` drops those no longer coming. |
| space::view | `crates/engine/src/space.rs` | Studied words as rows for one filter: scope, tabs, groups, sorts, counts and stats. Space's page and its CSV read only this. |
| space::notes | `crates/engine/src/space/notes.rs` | Every book's highlights, notes and bookmarks for one `NotesFilter`: a group per book, chip counts and the rail's shelves. Space's Notes page reads only this; `Room` says which Space page shows. |
| space::tally | `crates/engine/src/space/tally.rs` | Each book's notes and words, counted as Space's rooms count them (`notes::kept`, `query::met`). Library cards and rows read it once a frame (`library/view/tally.rs`). |
| reading_order | `crates/engine/src/notes_panel/mod.rs` | Where a `Spot` falls in its book, so notes list as the book runs; the notes panel and Space's notes sort by it. |
| Library::every_mark | `crates/library/src/marks.rs` | Every book's living marks, unordered; `marks(book)` gives one book's, oldest first. |
| space rail / tabs | `crates/ui-egui/src/space/rail.rs`, `top.rs` | `rail::books` lists All books then each `Shelf`; `top::tab_row` draws tabs with counts over a hairline. Both Space pages use them. |
| thumbnails::small | `crates/ui-egui/src/thumbnails.rs` | One page drawn small at a rect in a given look, as the thumbnail grid draws it, pictures kept; the caller adds the quads with `PagesCallback`. A link's peek (`pdf_view/overlay/peek.rs`) uses it. |
| read_aloud::tab | `crates/ui-egui/src/read_aloud/tab.rs` | A toast's words grown out of the player's top as one body: same fill and edge, concave feet, shadow cast under the pill. `toast::island_note` hands it the words each frame. |
| settings pickers & folds | `crates/ui-egui/src/settings_window/shared/{pickers,folds.rs}`, `highlights.rs` | `model_row`, `placed`, `language_picker`, `font_picker`, and `font_list`, shared across Appearance, AI, Dictionary, Read Aloud and Study mode tabs; `disclosure` / `disclosure_with` + `folded` for inline settings disclosure rows; `reserved_rows` (`ReservedKind`) for reserved `Mark` + `Colour` rows across Highlights (`Notes`), AI (`AI Dictionary`), and Vocabulary (`Shading look`). |
| Settled | `crates/ui-egui/src/reading/vocab.rs` | A recalled word by page and first character, skipped by `vocab::place` so vocabulary shading steps aside without adding page highlights. |
| keep_under | `crates/ui-egui/src/z_order.rs` | An area newly shown stays under its tier's layers already open; they are lifted back the pass after egui raises it. Study mode's veil uses it. |
| Pos / Classes | `crates/study/src/class.rs`; `crates/engine/src/word_card.rs` | The one word-class rule. `Pos::read` takes any cell or answer, short or long ("adj", "Adjective."); `Pos::of_tag` a Penn tag; `Classes{tagger, ai, dictionary}.class()` takes the AI's, else the tagger's, else the dictionary's. Word cards call `word_card::class`; decks settle in `deck_job/classes.rs`; a recall uses `Recalling::class`. A new front end asks these, never a source alone. |
| language table | `crates/dict/src/lang.rs` | `LANGUAGES` is the one table of languages: BCP-47 tag (what AI tasks and settings keep), English name, the code packs and the AI dictionary keep it under (a pack's, as `jp` and `zh`, else the tag) and scripts. `language(code)` names a code, `language_code(name)` gives one; `settings::language_name(tag)` names a tag. The AI dictionary moves names kept before codes to their code on open. |
| dictionary languages | `crates/dict/src/route.rs`; `crates/engine/src/session/services.rs` | `targets(packs, ai)` is the one list of languages an English word is looked up in (packs', then the AI dictionary's); `DictService::languages()` serves it, and the settings picker, word list, "Try X" and decks read it. `languages_with` adds English for the page's pair. `answer_in(chosen, langs)` is the one Automatic rule. A card's lookup goes through `Session::dict_look_up`. |
| Known | `crates/engine/src/study_mode/known.rs` | Memorized words as a deck skips them; a key without a class matches every class. The library's and a run's own are merged per deck. |
| skill_card | `crates/ui-egui/src/skill_card.rs` | A temporary plain-text answer card pointing at its text: `width_for(chars)` sizes it by the text's length; `in_view` says whether an ask's place is on screen; `show` stamps its stack key while drawn. |
| study::offer_skills | `crates/ui-egui/src/study/bar.rs` | Hands the frame's custom skills to the selection bar's Ask AI list through context data, so the bar's signature stays as it is. |
| study::words::between | `crates/engine/src/study/words.rs` | Resolves a saved block-and-byte span to characters on a reflowed page. Highlights use it; other selection features can share it. |
| Ask::asked_chars / Anchor | `crates/engine/src/skills.rs` | A skill's ask: its anchor (selected spans or a page spot) and `reveal()`, the page and characters to scroll back to. |
| side_list | `crates/ui-egui/src/shared/side_list.rs` | A row with a list beside it: hover opens it (a short grace), a click pins it, typing slides a search field in on top and finds, the first match lit; the arrows move the light and Enter picks it. Escape clears and folds first. The caller draws the row and each item (`show(ui, Spec, row, cell)`) and gets the row's response and the item picked. `holds_escape`/`owns` let the host menu leave Escape and presses to it. Custom skills and the Dictionary picker's AI languages use it. |
| skill_menu | `crates/ui-egui/src/skill_menu.rs` | Skills in any menu: `builtins` (three side by side) and `custom` (the reader's skills as a `side_list` row). |
| glow | `crates/ui-egui/src/glow.rs` | The AI glow round any outline while the AI works: `state(ctx, id, working)` fades it in, flares and fades it out; `paint(ctx, painter, tokens, rect, radius, glow)` draws it in the look's `Tokens::glow` (from `Appearance::glow_palette`) and books its own next frame; `spill` says how far it reaches. AI marks use it (`study::marks::glow`), and so do thumbnails the AI writes for. `glow::selection` samples the same flare around a text selection without joined mesh strips. |
| activity (engine) | `crates/engine/src/activity.rs` | One AI job as the corner stack lists it: `Key` (stable from start to end), its `Kind` without ids (`Kind::ALL` lists every one), `Activity` with its words (`done_said`, `failed_said`, `stopped_said`), the owners' readers (`of_study`, `of_library`, `of_skills`, `explain`, `skill`) and `ending`, which asks the owners how a job gone from the list ended. |
| activity::pages | `crates/engine/src/activity/pages.rs` | The page AI's jobs as stack lines: `of_pages` (runs, groups, continuous runs) and `key_of`, the job a drawn run's bubble belongs to (a continuous run's page: the continuous run). |
| activity::Ledger | `crates/engine/src/activity/ledger.rs` | How each job ended, across frames: `update` takes the frame's jobs and says what to toast; `land` adds a job that ended between frames; `seen`, `dismiss`, `hold` for done and failed lines. |
| activity::place | `crates/engine/src/activity/place.rs` | Which corners show which lines: one workspace stack for global jobs alone, else each pane's corner with the global lines behind its own. |
| activity::seen | `crates/ui-egui/src/activity/seen.rs` | A job's own visual stamps its key as it paints: `watch` and `watch_glow` for one in a page, while its rect is in sight; `in_view` for one on screen whenever drawn; `deck`, `page_runs`. `shown` says whether it was stamped this pass or the last, so the stack leaves it out. |
| sight | `crates/ui-egui/src/reading/sight.rs` | Whether a rect is in the reader's sight in a pane (`visible`), and a pane's room above the page bar (`reading_room`); shared by the AI stack's visuals and the read-aloud player. |
| activity::stack | `crates/ui-egui/src/activity/stack.rs` | Draws one corner stack from its lines and says which button was pressed; `toast_lift` says how far toasts rise to clear the stacks. |
| activity::ring | `crates/ui-egui/src/activity/ring.rs` | The stack's ring in each look (queued, busy with a share, done, failed), eased and pulsing. |
| page_ai::Ledger::gone | `crates/engine/src/page_ai/ledger.rs` | How a page run, a pane's groups or a continuous run ended when stopped or failed (`note_gone`, the last 32). |
| test layout & dedup | `clippy.toml`; `tools/shape_check.py`; `xtask/src/trapped.rs` | Unit tests stay inline in `#[cfg(test)] mod tests` inside their owning `.rs` file (`*_tests.rs` and multi-binary `tests/` crates are rejected by `cargo xtask trapped`); `clippy` enforces `cognitive_complexity` and `too_many_arguments`, and `shape_check.py --dups` enforces zero duplicate 5+-line function bodies across production and test code. |
