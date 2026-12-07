# Design: Dictionary Page, Book Covers, Icons, and Motion

> **Index:** [`AGENTS.md`](../../AGENTS.md) · [`Docs map`](../README.md) · **Parent:** [`docs/design.md`](../design.md) · **Related:** [`chrome-and-overlays.md`](chrome-and-overlays.md) · [`../animation-performance.md`](../animation-performance.md) · [`../study.md`](../study.md)

## Dictionary page

A route of its own (`dict/page.rs`), like the library, in place of mareader's
rail panel. The reader's and library's bars carry a Dictionary button, and
Cmd/Ctrl+Shift+D toggles it from anywhere. On the page the button is pressed
and returns where it came from; Library sits beside it.

- **Layout.** A centred column up to 1080 px: a pill search field (50 px on
  the page, 40 in the window) whose accent ring glows in while it has the
  keys, the text and hint centred in its full height so tall scripts never
  clip, and a ✕ that fades in. Then the choices: a sliding Dictionaries |
  Languages switch, the pack or From ⇄ To as pickers that cut their label
  short instead of overflowing (in the window the two pickers and ⇄ fill
  the row exactly), a "via English" or "Detected …" chip, and Manage. From
  640 px the results list (300 px; the pick lit with an accent edge) sits
  beside the chosen entry; narrower, one column of cards.
- **Entry.** The headword large with its speak button and IPA, tags and the
  pack as chips, the answer at 1.5× on a soft panel with its own speak
  button, romanization and sense, Copy, "Look up ⟨answer⟩" when the answer
  is a word or two, and the word's other senses as cards. The window's
  column leads with the same headword, then each sense as a card (tags, the
  answer and its speak button, gloss); near matches follow under "≈ word"
  headings that carry their own speak button.
- **AI entries.** An AI dictionary row's tags end in the "AI" mark and its
  pencil, sense cards that pick an entry included: the pencil takes its
  own press.
- **AI entry editor.** A modal card (440 px) of the app's text fields, each
  named above it: Word; Class and Language side by side, as pickers;
  Meaning; Synonyms; Usages. Delete sits left, Cancel and Save
  right. A taken key shows its kept meaning above *Replace it* (danger
  fill) and *Keep editing*.
- **Speaking.** A word or answer gets a speak button only when the voice in
  use speaks its language: a model's picked voice, the system voice's
  picked language, else the system's locale. The dictionary knows each
  entry's language from its pack (flipped for reverse lookups; a bridge's
  answer is in the language asked for). The hover card follows the same rule.
- **Other voices.** Settings › Dictionary › Saying words › "Use other
  languages' voices" (on by default) lends a word the first downloaded voice
  of the engine in use for its language. The system engine is opened once
  to list its voices when a dictionary first shows, and its last listing
  is kept after its booths close. A language the engine's model has but none
  downloaded shows a soft "Get a French voice to hear these" row (two at
  most) under the window's headword and the page's answer panel; it opens
  the model's Settings tab, where `settings_window::reveal` asks the one
  fold primitive (`fold_row`) to open, scroll into view only if needed, and
  glow in the accent twice as it fades over 1.6 s.
- **Keys.** The field has focus on arrival; ↑ ↓ pick a result, Enter keeps
  the search in Recent, Esc clears and then goes back. Cmd+F refocuses.
- **Empty.** An accent disc, what is searched, the keys drawn as keycaps,
  and recent searches as chips under a Recent heading with Clear.
- **Floating window.** In the reader the button and shortcut float the same
  search over the page instead (`dict/window.rs`); Settings › Dictionary ›
  In the reader can ask for the page. It starts at 380 × 520, top right;
  the head drags, each edge and corner resizes down to 300 × 240. − folds
  it into a pill naming the last word; ⤢ opens the page with search kept,
  and ✕ closes. Esc clears its field, then closes. Open, folded and the
  restored rect are saved. It grows from 96 % and rises 8 px as it fades
  in, and leaves the same way. Folding morphs the window into its pill;
  motion settings turn the animations off.
- **Feeding the window.** While it is open, Look up fills its search
  instead of a card (a folded window comes back) and the selection stays.
  A card's book button carries its word into the window, or the page. The
  shortcut gives an idle window the keys; pressed while typing, it closes.
- **Edge parking.** Settings › Panes offers Off, Window edge, and Edge tab.
  Off keeps the dictionary on screen; Window edge keeps the original 20 pt
  sliver and magnetic pull. Edge tab replaces the sliver with a labeled tab,
  search count and a delayed peek; dragging toward an edge shows the threshold.
  Clicking or keyboard-activating the tab restores the original window.
  A covered read-aloud player uses the old sliver in Window edge mode and a
  playable progress orb in Edge tab mode. Its words follow the current speech:
  the chosen group is shown if it fits, otherwise a fitting phrase or the
  current word. This does not change page highlights. The orb grows and moves
  back into the player when uncovered; motion settings turn that off. In Off
  mode it moves above the dictionary when possible. Toast avoidance and the
  player's priority remain.
- **Bridges.** The route chip names the language between ("via English");
  each answer names its English word ("via light"), which keeps its room
  while the tags give way. Scrolled lists stay clear of the floating bar.

## Book covers (2026-10-28)

A cover should look like a well-made book: quiet, still, never a sticker.

- **Finish.** Every cover gets a tight contact shadow under a soft one,
  a hairline edge (dark on light looks, light on dark), and a hinge: a
  groove pressed in near the spine, lit on its far side. Corners are
  tight at the spine and softer at the fore-edge.
- **Cloth covers.** A book without art is bound in one of ten deep
  tones (navy, forest, oxblood, ochre, slate, plum, teal, olive, rust,
  indigo), lit from above, deeper in a band from the spine to the hinge
  and dimming toward the fore-edge. Rules are blind-stamped (pressed in,
  lit on the lower lip) near head and foot. The title is set in Literata,
  centred, up to four lines, with a small diamond ornament under it; the
  author sits above the foot in spaced capitals (the format when there is
  none). Thumbs show the initial only. Gilt type reads at 4.5:1 or better
  on every tone (a unit test checks it). Dark looks deepen the tones.
  (A lone initial in a gilt frame came first, and read as a placeholder.)
- **Hover.** The cover lifts 3 points and its shadow lengthens; there's
  no grey box. Picks and drop targets keep their ground and ring.
- **Adding.** The grid ends in a dashed, book-sized slot with a plus disc
  and "Add books"; pointed at, it fills and the disc takes the accent.
- **Progress.** A silk bookmark in the accent (deepened a tenth, a third
  on dark looks, so it sits with cloth), folded over the cover's head near
  its fore-edge, says how far as "89%" (at least 1%). It has a swallowtail
  end, a sheen across its width, a soft shadow, and grows to fit "100%". An unopened book has none, and a missing one
  wears its Missing pill there instead. The card loses its progress
  row: 44 points of text. (A bar in the cover's foot came first, and
  looked like a scrubber, not a book.)
- **Organizing.** No badge. While a run works, a soft band of accent-
  tinted light crosses each held cover every 2.6 seconds, card after
  card in reading order, and the caption reads "Finding a shelf" with
  three dots that breathe in turn. The rail's tree shows the same dots.
  When the plan lands, one last pass crosses every held cover at once,
  and each caption names the shelf the plan files it on, or "Stays
  where it is". With Animations off, nothing moves and the words stay.

Code: `crates/ui-egui/src/library/view/face.rs` (the finish and the band),
`view/cloth.rs`, `view/ribbon.rs` and `view/held.rs` (the pass, captions and tips).

## Icons

Lucide 1.34.0 geometry is compiled from build-only declarations behind
`crates/ui-egui/src/icons/` (ADR 0004).

- Code asks for an `Icon` by meaning; `icons::pack` is the only place that names
  a generated glyph. Add a variant when a feature needs one.
- **Resting glyphs (2026-11-07).** Every stock glyph is the canonical first
  sample of the same typed scene that animates. `raster_resting` composites only
  that sample on the 24-unit grid, tightly crops its neutral-white pixels, and
  the UI caches the texture by pack and physical side under a 4 MiB/512-entry
  context-local bound. One image quad uses virtual-canvas UVs to preserve the
  original margins, then the button or `Icon::paint` applies the current tint.
  No animation atlas, XML parser or `egui-lucide` dependency is involved.
- **Provider SVGs (2026-10-22).** `Icon::svg` serves providers' logos from
  `crates/ui-egui/assets/logos` (Simple Icons under CC0), white and tinted like the
  rest. They sit in ink on a quiet tile; a custom server shows the generated
  server glyph. The AI mark and all six voice marks use generated packs.
- **The voices' own marks (2026-11-10).** `Icon::engine` maps an engine id to
  its generated Kokoro, Piper, Kitten, Phonon, system or silent pack. They use
  the same 24-unit grid and stroke 2 as the other glyphs.
- **Icons that move (2026-11-10).** `mareader-animated-icons` holds 104 generated
  typed scenes and finite timelines. On the first interaction for a pack and
  physical side, one bounded worker rasterises tightly cropped, deduplicated
  layer-state variants and packs them into one neutral-white texture. The UI
  selects the current sample's cells and appends their quads in source order to
  one egui mesh. No runtime SVG string or XML tree exists, no atlas exceeds
  8 MiB, and the context-local animated cache is also capped at 8 MiB and 512
  entries. While generation is pending or cannot be admitted, the generated
  resting glyph remains visible. A run plays forwards and returns to that same
  resting source.
- Animated frames use a padded canvas so authored overshoot is not clipped, but
  the padding costs no layout. Icon-only buttons centre it on their response;
  image-and-text buttons use their exact leading-image box.
- **When an icon moves is its surroundings' business, not its own.** A region
  `announce`s an `Act`, and the nearest announcement wins: `Hover` for
  furniture or a menu that may disappear, `Click` for a control that stays put,
  and `Still` for a mark that only names something. A widget may `assume` an
  action only where no enclosing region has spoken. Runs use stable widget
  names, not labels or layout positions, and a press arriving mid-run queues one
  replay rather than snapping the glyph.

## Motion

- **Intro, idle, outro — the motion vocabulary:** a surface may arrive
  (*intro*), live while it stays (*idle*), and leave (*outro*); each is
  optional and each keeps its own clock. They come from `mareader-choreo`
  presets (`Recipe`, `Effect`, `Life`), so surfaces share one feel without
  copying values. The recall input and its satellites share one staggered
  spring intro and one closing outro (the satellites lag a third behind);
  the focus ring rides the engine's ring and sweep channels; the read-aloud
  player, parked panels and pill indicators glide on `Follow`, which
  retargets when a pane closes instead of restarting. Motion off lands every
  phase on its end state in the same frame.
- **Animations** is the master switch (`crates/ui-egui/src/shared/motion.rs`). Off zeroes
  egui's `animation_time` and every motion duration; end states still arrive in
  the same frame. The system reduced-motion preference has the same authority.
- Per-motion switches: icon animations, sidebar slide, canvas follows the
  window, zoom ease and scroll to page. Each preference persists separately;
  icon animations default on to preserve existing behaviour.
- A loading indicator fades rather than freezes when animations are off.
- Selection AI carries the same travelling rainbow flare as an AI mark or a
  working thumbnail along a softly irregular, text-shaped contour. The flare
  disappears when the work ends; the corner stack takes over when it is away.
- Icon runs (`icons::anim`) read `motion::icon_secs`, which combines their own
  switch with the master and reduced-motion gates. Off, a glyph is its generated
  resting drawing, no run starts or survives, and no repaint is asked for on its
  account. A press that arrives mid-run is queued rather than cut short, so a
  glyph is never caught bent.
- An active icon run asks for the next 60 Hz sample boundary; it does not request
  60-plus FPS, and it stops asking when the 0.42–0.84 s timeline lands. The
  context-local animated atlas cache holds at most 8 MiB of RGBA pixels or 512
  textures and uses the generated resting glyph instead of exceeding the bound.
  A cold run prepares one complete pack-and-side atlas on its bounded worker;
  warmed samples only select ordered cells from that texture. Frames use the
  moving glyph's padded canvas (normally 26–62 device pixels for the 15–18 pt
  controls at 1–2× scale, hard-capped at 192 px), and a run no longer schedules
  icon repaints once its widget is not built. Ordinary UI fades, slides and
  morphs also keep egui repainting while active, but normally do only
  interpolation, layout and painter work. The measured optimization plan and
  source audit live in `docs/animation-performance.md`.
