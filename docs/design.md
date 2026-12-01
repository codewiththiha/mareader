# Design

> **Index:** [`AGENTS.md`](../AGENTS.md) · [`Docs map`](README.md) · **Related:** [`guides/ui-and-resources.md`](guides/ui-and-resources.md) · [`ui-layers.md`](ui-layers.md) · [`reuse.md`](reuse.md) · [`animation-performance.md`](animation-performance.md)

> **Status:** active design system · **Last updated:** 2026-11-15

mareader2's design system. It starts from mareader's: calm, paper-first, chrome
that gets out of the way. But it is ours to improve (ADR 0005): where egui offers a
better native answer, or a mareader detail reads poorly, change it here, then in
the code.

Every UI change is looked at with the shot tool (`docs/development.md` section The look loop)
in light, dark and one tint, at desktop and narrow sizes.

## Principles

- **The page is the app.** Chrome is translucent, auto-hiding and quiet; the
  pane's paper colour fills everything the page doesn't.
- **One theme source.** Colours and shape come from the appearance
  (`crates/appearance` → `Tokens` → egui `Visuals` and `Style`). Stock widgets
  get them from the theme; custom widgets read `Tokens`. No colour or size
  literals in views except platform caption conventions.
- **Instant.** Moving an appearance control restyles the whole window, pages
  included, on the next frame.
- **Native over imitation.** Use egui's widgets, containers and interaction
  states. Hover responds at once, as egui does; animate only motion that
  explains something (the bar fading, the sidebar sliding, a zoom easing).
- **Nothing interactive under the hover band.** The top 48 pt reveals the title
  bar, so pane controls sit below it.

## How the theme works

Several looks, plus accent, contrast, brightness or text-size knobs, all
come from one small mechanism:

1. **Tokens are the only source.** `theme::Tokens` holds colours *and* shape:
   radii, control and icon size, text sizes, gap. Views and widgets read
   `Tokens::get(ctx)`; a theme can change shape, not just colour.
2. **Tokens are a pure function of settings:** `Tokens::new(&Appearance)`.
   A new knob is a small pure modifier on top (a `with_brightness`, a
   `with_appearance(accent, contrast)`), with a test.
3. **One apply.** `theme::apply(ctx, &tokens)` writes egui's `Visuals` and
   `Style`, covering all five widget states (noninteractive, inactive, hovered,
   active, open), and stores the tokens in egui's context data. Stock widgets
   follow with no per-call styling.
4. **Applied on change, at once.** `MareaderApp::restyle` compares the settings
   with what it last applied. An appearance `Command` restyles at the end of
   the frame it lands in and asks for one repaint, so the next frame shows it.
   A slider sends `Command::SetAppearance` on every tick; only disk writes are
   debounced. Test: `an_appearance_change_restyles_on_the_frame_it_lands`.
5. **Pages follow without re-rendering.** Filter, blend, texture, grain and the
   EPUB ink and paper colours are uniforms of the page pass (ADR 0003). A tint
   or brightness drag re-rasterises nothing; only typography (font, size,
   spacing) re-lays out EPUB text.
6. **Tune it live.** Debug builds read `MAREADER_TOKENS=tokens.json` (keys are
   token field names; values `"#rrggbb[aa]"` or numbers) and re-apply when the
   file changes. Unset, it costs nothing.

**Knobs this makes cheap** (not mareader features; the owner decides): interface
text size, a contrast boost, roundness, density. Each is one modifier.

**Not done:** per-app grammar flags (`pro`, `bevel`); mareader2 has one
design. A brightness knob would go through OKLCH like the tints, not per sRGB
channel.

## Colour

Seven tokens per base mode, from `crates/appearance/src/tokens.rs` (the
authority; fix this table if they disagree).

| Token | Light | Dark | Dim | Black | Used for |
|---|---|---|---|---|---|
| paper | `#ffffff` | `#131316` | `#1a1c1f` | `#000000` | page background, panes |
| ink | `#1f2937` | `#e5e7eb` | `#c3c6cb` | `#d4d4d8` | text and icons |
| muted | `#6b7280` | `#9ca3af` | `#8b8f96` | `#8a8a93` | secondary text, hints |
| surface | `#ebedef` | `#16161a` | `#202328` | `#000000` | chrome, the title bar |
| line | `#dadce1` | `#2b2b31` | `#2e3238` | `#27272a` | separators, hover fill |
| accent | `#2563eb` | `#60a5fa` | `#7a9bd4` | `#60a5fa` | selection, the active pane, toggles |
| accent-soft | `#dbeafe` | `#1d2b3a` | `#232b36` | `#0c1e33` | selection wash |

**Tint.** A tint colours the whole palette in its hue. Each token takes the
tint's hue outright (in OKLCH), keeps its lightness, and gains chroma toward a
per-token ceiling as the strength rises; strength 50 gives the full effect.
Colours sRGB cannot show are gamut-mapped by lowering chroma; near-white tokens
first darken up to 0.06 L so a sepia paper is cream, not white. Taking the hue
outright means no tint passes through other hues on the way (mareader's sepia
went magenta).

**Black.** Paper and chrome are pitch black (`#000`) for OLED screens and dark
rooms; ink is a softer `#d4d4d8` to spare glare. A tint cannot colour black, so
in Black it colours the ink (and the book's ink, up to 0.07 chroma) instead of
the paper. A PDF page is fully inverted, then a black point at 15 % turns white
and a scan's grey paper alike to pure black, and a 180° hue turn brings colours
back (a "smart invert"); it composites by screen over the black paper, which
changes nothing. A reflowed book draws straight in its palette: black paper,
the ink at 0.86 L, book colours mapped between them.

**Contrast (2026-10-22).** Chrome keeps at least 0.035 OKLCH lightness from a
book's page, and a separator at least 0.05 from the chrome it divides, on
whichever side each already lies (`SURFACE_GAP`, `LINE_GAP`). The bases meet
both; a tint that would close a gap moves the token's lightness only, so a
sepia sidebar stays sepia but no longer melts into its page. Dim stays a dimmed
page on purpose: a book's ink sits darker than its 0.22 paper and a PDF is only
dimmed, so marked text is lifted instead (`docs/study.md`). Settings groups
fill with `card`, the paper washed 18 % toward accent-soft (dark looks: halfway
from surface to line, then 25 % accent-soft), and an off switch's track is the
line 22 % toward the ink (18 % in dark looks), its knob edged in light looks.

**One pass, fewer steps.** The page chain is folded before it reaches the
shader: a step joins the one before it whenever that one keeps every colour in
range, as then the CSS clamp between them changes nothing. Dim runs as one
matrix, Dark and Black as two, so every pixel does less work in every mode.

**Book paper.** A reflowed page's paper follows the same rule as the tokens: its
target chroma is capped at what sRGB holds within 0.06 L of the mode's paper,
then scaled by the strength, and near white it darkens rather than losing
chroma. So every step of the slider shows in every mode and hue (light paper
used to stop at `#fff7f0` by strength 10). The popover shows strength as a share
of the full effect, 0–100 % over stored strengths 0–50.

**Appearance popover.** Groups (Presets, each preset section, Mode & colour,
Page texture, Film grain) fold from their header; a folded header reads out its
setting, and folds persist. Presets are five-across cards with "Save current
look" as the header's +. Choices are segmented tracks; texture and grain dials
show only when they act. While split, the per-pane switches sit pinned under
the scroll, together.

It is anchored as a **menu, not a card** (2026-11-06), which is the one place
the "popovers point at their trigger" rule above does not apply: it is a modeless
control panel rather than something explaining its anchor. Its frame touches the
title bar's underside, with no gap of its own, and stands 8 pt off the window's
right edge (`titlebar::FLYOUT_MARGIN`): enough to read as a panel, too little to
be a gap. It carries no shadow, since there is no room above it for one to fall
into and the theme's 24 pt blur would only smear the bar. Both styles,
Classic and Dial deck, share the anchor.

**Derived in `theme.rs`:**
- hover fill = `line`; selected = `accent-soft` with an accent icon;
- glass (the title bar) = surface at 96 % without a GPU, or surface at 72 % with
  a 20 pt backdrop blur through the wgpu blur pass.
- glass, retuned (2026-10-22): surface at 59 % (`FROST` 150) over a
  12 pt blur. At 72 % and 20 pt, shots of glass on and off differed by at
  most 6 levels, so the switch looked dead; text under the bar now shows.

**Switches show what they do (2026-10-22).** A sweep of shots turned each
switch on and off and kept the ones that changed nothing visible:
- **Corners and pane shadow** need room: touching panes hide both. Picking
  rounded corners or the shadow opens an 8 pt gap (`PaneLook::make_room`)
  when the gap is zero; a chosen gap stays. The row hint says so.
- **Progress bar** draws a faint track under the accent line, so turning it
  on shows even on the first page. In a rounded split the track stops short
  of the pane's corners.
- **Appearance popover** sizes to the room left above the window's foot,
  less a 16 pt margin, so its last group (Film grain) is never cut off in a
  split.

**One source per control (2026-10-22).** Shots showed the same control drawn
several ways; each now has one helper under `crates/ui-egui/src/shared/`:
- **Dropdowns** come from `shared::combo`, with the Lucide chevron. Clippy's
  `disallowed-methods` refuses a raw `egui::ComboBox`, so egui's triangle
  can't come back.
- **Filled buttons** (accent or danger) come from `primary_button`. The
  label takes black or white, whichever reads better on the fill
  (`theme::ink_on`, 4.58:1 at worst): black on the dark looks' light blue,
  white on light mode's deep blue. Disabled, a filled button fades like the
  buttons beside it rather than swapping to a pale fill.
- **Menu notes and headings** (`menu_note`) indent by the button padding, so
  they line up with the rows' icons, never under the pointer at the menu's
  corner.
- **Empty sidebar panels** (`panel_empty`): icon, title and a wrapped hint,
  centred a third of the way down, inset 28 pt from the sides.
- **Bar rules** (`vrule`): one hairline between a bar's groups.

The shortcuts sheet takes the window's height, less 32 pt above and below,
before it scrolls, so a laptop-sized window shows every row.

**Contrast floor.** Muted and accent ink are small text, so after any tint
`readable` moves their OKLCH lightness just far enough for 4.5:1 (WCAG AA)
on paper, surface and accent-soft. Light muted and light accent darken a
little; dark mode already passes. The table holds the inputs.

**Preset names show whole.** A centred name may run into the gaps beside
its card, then shrink by up to a point; only then do cards drop below five
across ("Parchment" was "Parchme…"). Past three it is elided, whole on hover.

## Type

- Inter (Regular, Medium, SemiBold), embedded once from `assets/fonts` by
  `mareader-reflow`; the interface borrows its bytes (`reflow::inter`).
- Body 14 pt, small 12 pt, title 13 pt Medium.
- Bundled reading fonts for EPUB (Literata, Inter, JetBrains Mono) live under
  `assets/fonts` (ADR 0002).
- egui's named families exist only from the second frame; `MareaderApp::ui`
  skips frame one for that reason.

## Metrics

| Thing | Value | Where |
|---|---|---|
| Title bar | 48 pt | `theme::TITLE_BAR_H` |
| Toolbar button | 36 pt square, 18 pt icon, radius 8 | `Tokens::{control, icon, radius}` |
| Popover, window | radius 12, shadow 0 8 24 (black 24 % light, 47 % dark) | `Tokens::{radius_lg, shadow}` |
| Spacing | gap 8: items 8 × 6, button padding 10 × 6; toolbar clusters 4 | `Tokens::gap`, `titlebar.rs` |
| Body, small text | 14 pt, 12 pt | `Tokens::{text, text_small}` |
| Sidebar | ~288 pt, slides 300 ms | `sidebar.rs` |
| Toast | 3.5 s, errors 6 s, with an action 6 s; 360 pt wide | `toast.rs` |

## Surface and component sub-specs (`docs/design/`)

| Sub-document | Topics covered |
|---|---|
| [`design/chrome-and-overlays.md`](design/chrome-and-overlays.md) | Title bar, traffic lights, split panes, pane-following settings, disclosure folds, tooltips, toasts, and menus |
| [`design/surfaces-and-motion.md`](design/surfaces-and-motion.md) | Dictionary page, cloth/rendered book covers, Lucide icon geometry, and UI motion rules |
| [`design/icon-audit-and-benchmarks.md`](design/icon-audit-and-benchmarks.md) | Icon representation audit (beyond runtime SVG), acceptance tests, and primary references |

## Layers

| What | egui |
|---|---|
| Panes and pages | the root `Ui` |
| Title bar | `Area`, `Order::Foreground` |
| Popovers, menus | `Popup` |
| Settings, confirmations | `modal::Dialog` (over egui's `Modal`) |
| Toasts | `Area`, `Order::Tooltip` |

## Revision history

| Date | Summary |
|---|---|
| 2026-10-13 | Created with the initial foundation as `look.md` |
| 2026-10-13 | Became `design.md`: our own design system (ADR 0005); one-hue tints; egui-native controls |
| 2026-10-13 | How the theme works: shape tokens, one apply, instant restyle, live token file |
| 2026-10-15 | Settings that follow the focused pane: `Scope`, `Applies` and `Rows` |
| 2026-10-18 | Lifting a pane to move or swap it |
| 2026-10-28 | Book covers: bound finish, cloth covers, progress on the cover, organizing without a badge |
| 2026-11-07 | Generated resting glyphs replace `egui-lucide`; icon motion gains its own persisted switch |
| 2026-11-24 | Book covers: typeset cloth, spine band, folded silk ribbon, a dashed add slot |

### Page marks and reading questions

CEFR shading defaults to a quiet graded wash, with underline and dot styles
that differ in weight as well as colour; existing custom pens stay available.
Highlights use the page's contrast-aware multiply or screen blend. A noted
passage has a small end tab; its margin badge appears on hover.

A read-aloud question shows Space and Escape as answers and estimates duration
when buffered text permits; a partial buffer is labelled as a lower bound. An
optional skip rule is kept only for the current library book and can be removed
from the player's options. Unsaved documents do not offer a persistent rule.
