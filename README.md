<p align="center"><img src="apps/mareader/icons/128x128@2x.png" width="88" alt="Mareader app icon"></p>
<h1 align="center">Mareader</h1>
<p align="center"><strong>Read what you love. Grow your English.</strong></p>
<p align="center">A PDF and EPUB reader with vocabulary and study tools that help new words stick.</p>

<p align="center">
  <a href="https://github.com/codewiththiha/mareader/releases/latest">Download</a>
  · <a href="docs/README.md">Documentation</a>
</p>

<p align="center"><img src="docs/screenshots/readme/reader-parchment-highlighted.jpg" alt="A text-rich two-page reading spread in parchment, with vocabulary words highlighted and page thumbnails beside it" width="100%"><br><sub>A two-page spread on parchment, with vocabulary highlighted and thumbnails in the sidebar.</sub></p>

<table><tr>
<td width="33%" valign="top"><b>Read your way.</b><br>PDF, EPUB and more, in single pages, spreads or a continuous scroll. Keep up to four books open side by side.</td>
<td width="33%" valign="top"><b>Learn as you read.</b><br>Mareader shades words above your level. Look them up, save notes, or practise them in study mode.</td>
<td width="33%" valign="top"><b>Keep it yours.</b><br>Your books, notes and reading history stay on your machine. No account required.</td>
</tr></table>

## Reading

PDF, EPUB, plain text, Markdown and comic archives (CBZ, CB7, CBR and RAR) all open in the same window. Read a book one page at a time, as a two-page spread, or as one long scroll. Each pane remembers its own choice.

<p align="center"><img src="docs/screenshots/readme/chinese-vertical-epub.jpg" alt="An EPUB in a vertical, right-to-left spread" width="100%"><br><sub>Vertical text and right-to-left page order, as the book specifies.</sub></p>

Search covers the whole book, and links inside it work. The sidebar holds thumbnails, the outline and your notes. Back and Forward move between books and remember the route you took across panes and documents.

## Words, notes and AI

Words above your level are shaded as you read. Click one to open its dictionary entry, or an AI explanation when the dictionary has none.

<table><tr>
<td width="50%"><img src="docs/screenshots/readme/cefr-word-lookup.jpg" alt="A dictionary lookup for a shaded word, with its part of speech, level and translation"></td>
<td width="50%"><img src="docs/screenshots/readme/cefr-ai-lookup.jpg" alt="An AI-written lookup for the same word, with meaning, synonyms and an example"></td>
</tr><tr>
<td align="center"><sub>Looking up a shaded word without leaving the page</sub></td>
<td align="center"><sub>The AI card for the same word: meaning, synonyms and examples</sub></td>
</tr></table>

<table><tr>
<td width="50%"><img src="docs/screenshots/readme/notes-panel.jpg" alt="The Notes panel listing saved notes, each linked to its passage"></td>
<td width="50%"><img src="docs/screenshots/readme/ai-model-setup.jpg" alt="AI settings showing a provider model and the jobs assigned to it"></td>
</tr><tr>
<td align="center"><sub>Each note links back to its passage</sub></td>
<td align="center"><sub>Each AI job has its own model and fallbacks</sub></td>
</tr></table>

## Study mode

Study mode has two ways to learn the words you meet, named for when the work happens.

**Proactive** works ahead of you. It scans the pages you're about to read for words above your level, turns them into a deck, and keeps those pages behind a frosted pane until you finish the batch. **Reactive** works as you read. The pages stay open, and clicking a shaded word opens a recall card where you write what it means.

<p align="center"><img src="docs/screenshots/readme/study-gate.jpg" alt="A prepared deck holding the next pages behind a frosted pane, with a card asking for the word rapture" width="100%"><br><sub>Proactive: a deck built from the next pages, which stay behind a frosted pane.</sub></p>

<table><tr>
<td width="50%"><img src="docs/screenshots/readme/proactive-try.jpg" alt="Four shaded words, each with an answer being typed into the recall card"></td>
<td width="50%"><img src="docs/screenshots/readme/proactive-judge.jpg" alt="The judge's four replies to those attempts: correct, almost, not quite, correct"></td>
</tr><tr>
<td align="center"><sub>Answering four words in place while the pages stay open</sub></td>
<td align="center"><sub>The judge's verdicts on those four answers</sub></td>
</tr></table>

- You get three tries (hearts) at each place a word appears. Answering correctly in one chapter doesn't use up the hearts for the same word later in the book.
- The judge works out which sense the passage uses before it rules, so a fair paraphrase in your own words counts. You don't need an exact synonym.
- Cards are cached by word, part of speech and language, so the same meaning is never generated twice. Closing a card keeps the work it has already done.

## Read aloud

Use local neural voices or your system's built-in voices. The player sits at the bottom of the page while you read and keeps playing when you switch to the Library.

<table><tr>
<td width="50%"><img src="docs/screenshots/readme/read-aloud-playing.jpg" alt="The read-aloud player at the foot of a two-page spread"></td>
<td width="50%"><img src="docs/screenshots/readme/read-aloud-library.jpg" alt="The read-aloud player carrying on in the Library"></td>
</tr><tr>
<td align="center"><sub>Playing a spread</sub></td>
<td align="center"><sub>Playback continues after switching to Library.</sub></td>
</tr></table>

The page follows the voice and marks each sentence, phrase or word as it's spoken. Mareader supports Kokoro, Piper, Kitten and Phonon. Community fine-tunes are listed under the model they're based on. The Turkish voices, for example, come from a Kokoro fine-tune with its own pronunciation rules.

<p align="center"><img src="docs/screenshots/readme/local-voice-settings.jpg" alt="Read aloud settings listing the voice engines with their builds and download sizes" width="70%"><br><sub>Each voice engine with its builds and download sizes.</sub></p>

## Four panes

Open up to four panes at once. Each one has its own book, layout and paper colour.

<p align="center"><img src="docs/screenshots/readme/four-panes.jpg" alt="Four panes showing two single pages and two spreads" width="100%"><br><sub>Two single pages and two spreads, side by side.</sub></p>

## Themes

Choose a light, dim, dark or black theme, then pick a paper colour. Each pane can have its own tint.

<p align="center"><img src="docs/screenshots/readme/themes.jpg" alt="One page assembled from eight equal pieces, running from white and parchment through blue to dim, dark, night and black" width="100%"><br><sub>One page split into eight paper colours, with the light ones on top and the dark ones below.</sub></p>

## Download

Choose a macOS, Windows, or Linux build from the [latest release](https://github.com/codewiththiha/mareader/releases/latest), or browse [all releases](https://github.com/codewiththiha/mareader/releases). Every release includes a `SHA256SUMS` file alongside the installers.

The macOS download is not notarized and its disk image is unsigned. If macOS blocks Mareader, use **Open Anyway** in System Settings under **Privacy & Security**. If you have verified the download and prefer Terminal, you can remove the quarantine flag from the installed app:

```sh
xattr -d com.apple.quarantine /Applications/Mareader.app
```

## Build from source

Requires the pinned Rust toolchain in `rust-toolchain.toml`:

```sh
cargo run -p mareader                   # desktop app (--screenshot <out.png> or --control 0 --control-file <path>)
cargo run -p mareader-cli -- commands   # list registered engine commands
cargo run -p mareader-cli -- render book.pdf --page 0 -o page0.png  # headless page PNG
cargo run -p mareader-cli -- mcp        # stdio MCP server (headless or attached live UI)
cargo test --workspace                  # run all workspace tests
```

## Developer guides

- [Documentation map](docs/README.md) · [Development](docs/development.md) · [Architecture](docs/architecture.md)
- [Contributor rules](AGENTS.md) · [Roadmap](ROADMAP.md)
- [EPUB pipeline](docs/epub.md) · [AI integration](docs/assist.md)
- [Packaging](docs/packaging.md) · [Verification](docs/verification.md)
- [Showcase samples](docs/showcase/README.md)

## Companion repositories

These standalone crates are maintained by the same author and used by Mareader:

- [ai-pool](https://github.com/codewiththiha/ai-pool) — OpenAI-compatible Rust client with key pooling, rotation, quotas, streaming, and OS-keychain storage (`MIT OR Apache-2.0`)
- [fm-bridge](https://github.com/codewiththiha/fm-bridge) — Async Rust bindings for Apple's on-device Foundation Models framework via a Swift helper (`MIT OR Apache-2.0`)

## Core libraries and licenses

Mareader and its first-party workspace crates are licensed under the MIT License ([LICENSE](LICENSE)). Core third-party dependencies:

- [egui](https://crates.io/crates/egui) / [eframe](https://crates.io/crates/eframe) — Immediate-mode GUI and application shell (`MIT OR Apache-2.0`)
- [hayro](https://crates.io/crates/hayro) — Pure-Rust PDF parsing and rendering (`MIT OR Apache-2.0`)
- [parley](https://crates.io/crates/parley) — Rich text layout and shaping (`MIT OR Apache-2.0`)
- [vello_cpu](https://crates.io/crates/vello_cpu) — CPU 2D vector rasterization (`MIT OR Apache-2.0`)
- [rbook](https://crates.io/crates/rbook) — EPUB container reading and writing (`Apache-2.0`)
- [candle](https://crates.io/crates/candle-core) — Pure-Rust tensor and neural inference runtime (`MIT OR Apache-2.0`)

Bundled fonts, icon geometry, and vendored components carry separate notices in [ATTRIBUTION.toml](ATTRIBUTION.toml).
