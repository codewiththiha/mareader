# Study: Selection Bar, AI Dictionary, Translations, and Pronunciation

> **Index:** [`AGENTS.md`](../../AGENTS.md) · [`Docs map`](../README.md) · **Parent:** [`docs/study.md`](../study.md) · **Related:** [`marks-and-notes.md`](marks-and-notes.md) · [`../study-mode.md`](../study-mode.md) · [`../assist.md`](../assist.md)

## Selection bar and marks

- **The bar** sits under the selection's last line, centred on it, or above
  its first line when there's no room below. It shows once the button is
  up, for any non-empty selection in the focused pane, and goes with the
  selection. Copy writes the clipboard and toasts "Copied".
- **Explain** checks the one-word rule (surrounding punctuation trimmed),
  marks the word unless the same word in the same spot is marked, clears
  the selection and opens the card. With no library (a browser build),
  the card opens without a mark.
- **The card** opens under the mark (above when there's no room), 320
  points wide, and closes on Escape or a press outside it. A mark's answer
  is asked once, then saved with it; a failed answer is asked again next
  time.
- **Marks** paint as rounded fills under the word in the gloss colour at
  the gloss opacity. A click opens the card; a right-click opens a menu
  with Remove highlight; the toast offers Undo for six seconds.

## AI answers

The owner widened this slice (2026-10-16): answers come from Apple
Intelligence on a Mac or, on every desktop, from an OpenAI-compatible
server, with no `ai` feature to turn on. How tasks, prompts and providers
fit together is in `docs/assist.md`.

- **Settings › AI** (between Dictionary and AI models) picks who explains:
  Automatic, Apple Intelligence (Macs only), OpenAI, Gemini, OpenRouter,
  Ollama, LM Studio or a custom address. Off a Mac, Automatic reads None
  and Explain says to choose one. Apple Intelligence's line says whether
  the model is ready, downloading, switched off or missing.
- **A server** shows its model, with the preset's default as the hint and
  a Choose menu listing the server's models, and its address: in the main
  group for local and custom servers, under Advanced for the cloud
  presets. Try it explains a sample word and says how long it took, or why
  it failed.
- **Model list.** A refresh button beside Choose asks again; the old list
  stays shown meanwhile. Ollama and LM Studio are asked each time the tab
  opens. The chosen model is saved; one the server no longer lists is
  dimmed, with a note to choose another ("x" matches "x:latest").
- **API keys** (cloud presets; optional for Custom) are listed by their
  ends with their state: ready, resting after a rate limit, or set aside
  with the provider's reason. Each can be set aside, brought back or
  removed. A password field adds one on Add or Enter. Keys are encrypted
  on this computer and requests take turns among them.
- **The card fills as the answer streams**: the meaning appears while the
  synonyms and usages are still coming. A failure names the reason
  (no key, keys turned away, offline, a model to check, a locked
  keychain) with the provider's own words underneath, and Try again shows
  only where asking again can help.
- **Changing the AI settings** takes effect on the next new word; saved
  answers stay, and Ask again on a card reaches the new provider.
- The browser preview hides the AI tab; `Unavailable` still answers there.
- **AI Dictionary (2026-10-22).** Explain is now the AI Dictionary, on the
  selection bar and everywhere else. Its model, mark, colour and card
  spacing are set in Settings › AI; Highlights shows its mark with a link
  there. Models and keys live in Settings › AI models (`docs/assist.md`).

## The AI dictionary

The owner asked for this (2026-11-25): what an AI wrote of a word should
be kept on this machine and used again, beside the downloaded packs.

- **Where.** `ai.sqlite` in the dictionaries folder, opened by the
  dictionary worker (`crates/dict/src/ai_store.rs`). Desktop only; the web
  build keeps none. An entry is a word, its class and its meaning's
  language together, with the meaning, synonyms, usages, the model and
  when; "book" the noun and "book" the verb are two entries.
- **What goes in.** An AI deck's backs, quietly: a meaning kept before
  stays. An Explain answer too, but when a different meaning is kept for
  its word, class and language, the card shows it under *Your AI
  dictionary says* with *Replace with this answer*; nothing changes
  without that click. A word the AI marks book-only (a name, a made-up
  word), or one with no class, is never kept. Nor is an Explain word not
  written in Latin letters (`lang::latin`, the rule lookups use to read a
  word as English): its card still shows the answer, but every lookup
  starts from English, so a row under 速い would never be read (owner,
  T56).
- **Language.** The meaning's language is the writer's (Explain's or
  study's), as a code (`language_code`), English when none is set. A
  variant joins its language's pack: Chinese (Simplified) and Chinese
  (Traditional) both extend the Chinese pack, which holds both scripts.
- **Lookup cards.** The AI dictionary is one more dictionary (owner,
  2026-11-25). An English word's kept entries in the card's language
  follow the packs' rows, laid out as the AI card is (meaning, synonym
  chips, usages), with "AI" in the footer beside *1 of N* (the model in
  its tooltip). Other languages are never offered beside an entry.
  Settings › Dictionary › *AI dictionary first* (off) puts AI rows first;
  the lookup worker orders every reply by it (`Shelf::answer`), cards,
  the page, word lists and decks alike.
- **Its own languages.** A language only the AI dictionary keeps, English
  (English meanings of English words) or one no pack offers, such as
  Russian, is a dictionary language like a pack's. Settings › Dictionary ›
  *Default language* offers it, a card with no entry offers *Try* it, and
  a word with no entry in it gets *No entry*. Packs can't swap such a
  pair, so its card shows no swap. Dictionary decks and word lists read
  and offer it too, and *AI dictionary first* orders their rows as well.
  A dictionary deck takes its meanings in the Dictionary's selected
  language (*Default language*; Automatic is the first there is).
  Entries are kept under the language's code from the one table in
  `dict/src/lang.rs` (`ru`; a pack's own, as `jp` and `zh`); ones kept
  by name before (`russian`) move to it when the dictionary opens, and
  settings that named one read its code. Settings › Dictionary › *AI
  dictionary* lists each language it keeps; *Clear* (pressed twice)
  deletes that language's meanings, as English ones kept under another
  language by mistake, and cards and decks then ask the AI again.
- **The Dictionary page.** "AI dictionary" is one more choice in its
  dictionary picker, its languages are in the From and To pickers, and a
  search reads its entries after the packs': words that hold the search,
  and meanings asked back to English. Across every dictionary it reads
  every language's; with one pack picked, or a pair, those in that
  pack's or pair's language, as an extension of it (`route::ai_scope`).
  The page searches even when the AI dictionary is the only one.
- **Its picker row** (owner, T57) opens a list beside it on hover, the
  one Custom skills uses (`side_list`): typing slides in *Find a
  language*, the first match lights, ↑ ↓ move it, Enter picks it, and
  Escape clears and folds the list before the picker goes. It lists *All AI words*, then each
  language it keeps as *English → Chinese*. One of
  those reads the AI's rows in that language alone, no pack beside them
  (saved as `ai:zh`, `ai_only`); a click on the row itself reads every
  language, as before. The closed picker says *AI · English → Chinese*.
  The top-level *English → Chinese* still reads the pack and the AI's
  Chinese rows together.
- **What a model writes against the rules is dropped as it is read**
  (owner, T57). An example that never shows the word (`shows_word`: a
  word of it begins with the asked form's or lemma's stem; other scripts
  pass) goes, so "wherefore" can't be shown by sentences with "why"; a
  synonym that only repeats the meaning or the word goes too
  (`fresh_synonyms`). Explain and deck backs alike; a back may be left
  with no usage.
- **Decks** use entries again by lemma, class and language
  (`docs/study-mode.md`), and Space filters words by who wrote their
  meaning.
- **Editing.** A pencil beside the "AI" mark, on the lookup card and on
  the Dictionary page, opens the entry's editor (`dict/ai_edit.rs`): word,
  class (picked from the classes cards name), language (picked from those
  the AI writes in), meaning, synonyms separated by commas and usages one
  a line. A class or language outside those lists stays a choice. When
  the new word, class and language are another entry's, Save asks
  *Replace it* or *Keep editing* and changes nothing until answered.
  Delete asks once more (*Delete for good*). The card and the page show
  the change at once: an edit tells them what the dictionaries answer
  changed, as a pack arriving or going does.

## Saved answers

The owner asked for this (2026-10-16): a click on a mark showed a new
answer each launch, and a settings change dropped every answer.

- **With the mark.** A finished answer is saved in the mark's library
  record as its `gloss` field: part of speech, meaning, synonyms, usages
  and who answered. It survives restarts and, once sync exists, travels
  with the mark, so another machine doesn't pay to ask again. Answers
  that merge keep the later one.
- **Who answered.** The card's small print names the provider and model,
  e.g. "Ollama · gemma4:31b-cloud", or "Apple Intelligence".
- **Ask again** on a finished card asks the AI chosen now. The saved
  answer stays until the new one arrives and replaces it, so a failed
  retry loses nothing.
- **Removing a mark** hides its answer with it; Undo brings both back.
  Explaining the same spot afresh makes a new mark and asks again.
- **Failures are never saved.** A book outside the library keeps its marks
  and answers for the session only, as before.

## Meaning in another language (2026-10-19)

Settings › AI › Tasks › **Meaning in** picks the language of Explain's
meaning: Same as Dictionary (the default) or one of the listed languages.
The default follows an available Dictionary › Default language, or English
when there is no usable default. Study cards follow the dictionary independently
of the Meaning in choice. Existing explicit choices are kept; previously
unset choices now follow the dictionary rather than the book or AI Dictionary.

- Only the meaning changes. The part of speech, synonyms and usages stay in
  the word's own language, English for an English word, never the chosen
  one (owner). The prompt says so, and so do the schema's
  descriptions of synonyms and usages.
- Four jobs name a language, and each one's hint says which job it sets:
  Settings › Dictionary › *Default language* (lookup cards, word lists,
  dictionary decks), Settings › AI › *Meaning in* (Explain), Settings ›
  Study mode › *Cards in* (AI decks) and Settings › Languages ›
  *Translate into* (pages and selections). Settings › Languages lists all
  four ([Languages](#the-languages-tab)), each row the same value its home tab
  draws; the Dictionary tab's note points there.
- Study cards follow the same rule in Settings › Study › *Cards in*: the
  prompt, the request and the schema's `meaning` all name the language,
  and synonyms and the usage are asked in English. Before, only the
  system prompt named it, and models wrote the cards in English.
- In another language, the meaning reads like a bilingual dictionary: the
  closest equivalent of the word in that sense, with a short explanation
  only when no equivalent fits exactly. The schema's description of
  `meaning` says the same, since field descriptions steer models too.
- Apple Intelligence writes only the languages it reports
  (`supportedLanguages`, matched on the primary subtag). The others are
  greyed out in the list. A saved language it cannot write falls back to
  English if supported, otherwise the first supported catalog language;
  the saved choice returns when a compatible model is selected. The check
  also applies after a late probe and before each model request. An
  incompatible Apple backup is skipped rather than changing a request's
  language or filing an answer under a different language. If a late probe
  makes the primary model incompatible while an Explain or unshown AI deck
  is queued, the request is rebuilt once in a supported language on its
  original model. The deck's cache and dictionary filing use that language.
  A deck already handed to the reader and a Translate request keep their
  original language instead of changing mid-session.

## Pronunciation (2026-10-24)

Settings › Vocabulary › **Pronunciation** is a download of its own, about
20 MB: the English pronunciation data the voice models read, American and
British. Once it is in, the dictionary and AI cards show how an English
word sounds under the word, with a speaker beside it that says the word;
a study card shows the same under its word, its speaker saying the word
without turning the card.

- **Sharing.** Kokoro and Piper keep the same eight files, and Kitten keeps
  the five American ones. When a voice model already holds every file, the
  pack counts as downloaded: its files are hard links to the model's, so
  nothing is fetched and no space is used twice. The row then reads
  "Shared with Kokoro" and has no Remove button, because removing it would
  free nothing. A model downloaded later links the pack's files the same
  way. Removing one side leaves the other's links working.
- **Match the reading voice** (on by default). Cards write the English
  of the voice that says English words: the voice picked in Read aloud,
  or the engine's English voice that stands in for it. An `en-US` voice
  gives American, `en-GB` British, each untagged. Other Englishes have no
  lexicon, so the nearer one shows tagged ≈ US or ≈ UK, with a tip saying
  why: Canadian and Philippine take American; Australian, New Zealand,
  Irish, South African, Indian and the rest take British. No English
  voice, or one without a region (plain `en`), shows both. The row's
  second line names the voice and its English, amber with an alert when
  the cards show a stand-in.
- **Accent.** Both (tagged US and UK), American or British; greyed while
  the voice decides, showing the accent it picked.
- **Written as.** IPA as dictionaries write it (/jɒt/, /jɑːt/), Easy to
  read (yot, yaat: syllables split with dots, the stressed one in bold),
  or Raw, the phonemes exactly as the voices read them.
- Words are looked up on a thread, and the data loads only for the accent
  shown. It is freed two minutes after the last lookup, or shared with a
  voice that is already holding it. Only short English selections (up to
  three words) are sounded out, and a word that can't be sounded out
  shows nothing.

## Study mode (2026-11-21)

Study mode turns a book into practice. It is turned on per pane from the
page menu's Study section and set up in Settings › Study mode; the rules,
the session and the reader are in [`../study-mode.md`](../study-mode.md).

- **Proactive.** The book is cut into batches of pages, each holding about
  *Words per deck* hard words (12 by default), or a set number of pages.
  A page's words are never put off to a later deck. Before a batch
  unlocks, its hard words, the ones above your level, come as a timed deck
  of cards: the word in its sentence, then its meaning from the dictionary
  or the AI. A page with too many for one deck gets its deck in parts. An
  AI deck opens once half is written, and the rest joins as it lands. The
  pages past the gate wait under a frosted veil until the deck is studied.
  Decks for the next batches can be made while you read.
- **Reactive.** Read freely; hard words stay shaded. A click on one asks
  what it means here. The AI judges the answer in any language, with three
  tries, a hint after a miss, and *I don't know* for the meaning. A
  recalled word drops its vocabulary shading without adding a highlight.
- **While studying,** Explain, Look up and the page AI are off in that
  pane, and shading hides in Proactive mode unless *Shade hard words while
  reading* is on.
- **Kept words.** A card the reader marks *I know it* is saved with the book
  as memorized; a reactive recall is saved with every try it took. Cards left
  unmarked keep no row — their meaning is in the AI dictionary anyway. A word
  met again in another book is a second sighting there with its own tries,
  while memorizing it holds in every book, and stops it being shaded as a
  word above the reader's level. A try stays with the book it was met in,
  but the cap counts a word's tries across every book, 30 by default: past
  it the oldest goes, or the oldest of the book holding most, so a book
  that met the word once keeps that try (Settings › Space › Vocab).
- **Space,** from the library bar or Settings › Study mode, lists them
  across books: a rail down the left (books with their format and count,
  levels, learned by, word class),
  then status tabs, three stat cards (memorized, first-try recall, a bar
  per level), a toolbar (with books or merged, group, sort, list or
  cards) and the rows on one sheet, each with its status, how it was
  learned, and Memorize or Un-memorize and Forget. CSV export sits under
  the title. A row's book names open their books, and its sentence, once
  shown, opens the book and finds it there: the find bar is seeded with
  up to seven words around the word (`space::MetAt`), since sightings
  keep no page.
- **Settings.** The tab sits after AI in the Study group, when an AI or a
  dictionary could write cards. Its own *Space › Vocab* tab holds the cap
  on a word's tries and which one goes past it. *Mode* is the one the page menu turns on;
  the level is Vocabulary's *My level*, named in a note. The AI rows
  pick study's own model and language, which follow the AI Dictionary's
  until set.

## The Languages tab

Settings › **Languages** is the one place every language mareader is told
to write in is listed: *Meaning in* (Explain), *Cards in* (AI decks),
*Translate into* (pages and selections) and *Default language* (lookup
cards, word lists, dictionary decks), under *AI writes* and *Reading*.

- Each row is its home tab's setting, not a copy: the AI, Study mode and
  Dictionary tabs draw the same row through `settings_window::languages`,
  so a pick here shows there and the reverse, and the two can never drift.
  A row's hint names what it sets; the link beside it (`AI ›`,
  `Study mode ›`, `Dictionary ›`) leaves for the tab that also holds it.
- *Translate into* is new to Settings: the language was only picked in the
  translate menu, which still asks while nothing is set. A pick there also
  joins the recent list that menu offers first.
- The AI rows follow the card's language while unset, then English; the
  card's own says *Automatic* and offers only what is on this computer, a
  downloaded pack or a language the AI dictionary keeps a meaning in.
- Search finds each row under Languages, and the tab sits with Study, so
  it shows away from the books (`Tab::beyond_books`) beside Dictionary.
