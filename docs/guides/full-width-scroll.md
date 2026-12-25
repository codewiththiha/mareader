# Full-width page scrolling

> **Index:** [`AGENTS.md`](../../AGENTS.md) · [`Docs map`](../README.md) · **Related:** [`ui-layers.md`](../ui-layers.md) · [`design.md`](../design.md)

How a Mareader page owns exactly one vertical scroll container, on the
full-width outer layer, with the centred column *inside* it — so the
scrollbar sits flush at the window's right edge and the wheel works over
the empty margins beside the column. If a page scrolls the other way
around (column first, scroll area inside), this is the fix.

## The wrong way around (symptoms)

```text
page ui                         <- full width
└─ centred column scope         <- max-width rect
   ├─ header
   └─ ScrollArea                 <- only as wide as the column
      └─ contents
```

- The bar renders at the column's right edge, floating mid-window, not
  at the window edge.
- Wheel/trackpad over the empty margins does nothing: egui routes the
  wheel to the scroll area under the pointer, and the margins are
  outside it.
- Two nested containers appear as soon as any inner list adds its own
  `ScrollArea` (double bars, chained scrolling, mismatched edges).

## The anatomy

```text
page ui                         <- full width
├─ fixed header scope           <- same column rect, never scrolls
└─ ScrollArea (the one)         <- full width, below the header
   └─ centred column child      <- same column rect, inside the scroll
      └─ contents / show_rows
```

Rules:

1. **One `ScrollArea` per page**, created on the full-width layer, its
   rect spanning the window width below the fixed header (if any).
2. **The centred column goes inside the scroll's content** as a child
   `Ui` (`new_child` with a `max_rect` at the column's x-range). Compute
   the x-range once, from the full rect, and use the *same* rect for the
   fixed header above the scroll — that is what keeps header and cards
   aligned, scrollbar gutter included: the bar lives in the right
   margin, outside the column, so identical column math on both layers
   stays aligned. (Margins are ≥ 24 px; the bar takes ~10 px.)
3. **A fixed header is a sibling above the scroll**, rendered in its own
   column scope. Capture where it ends (`ui.cursor().min.y` after the
   header + hairline + spacing) and start the scroll rect there.
4. **Virtualized lists keep their own `show_rows`** — but that call now
   happens on the page scroll, with the column child created *inside*
   the row-range closure (its top is the closure's cursor). There is
   still exactly one scroll container; `show_rows` is a viewport
   renderer, not a second scroller.
5. **Keep the `id_salt`** when restructuring (`opds-page`,
   `library-grid`, `library-list`): scroll offsets and `scroll_to`
   targets live under it.

## The trap: a manual child's extent does not register

This cost an hour and looks on all fours like a broken wheel:

- Contents paint perfectly (widgets lay out at absolute rects), so the
  page *looks* right.
- But there is no scrollbar and the wheel does nothing, even over the
  column itself.

Cause: a `ScrollArea` learns its content size from its content ui's
`min_rect()` — the parent placer's reckoning of allocated space. Widgets
allocate in the child ui you created with `new_child`; on drop, egui
only *remembers* that rect (`remember_min_rect`), it does **not**
advance the parent's cursor. (`scope_builder`/`scope` do advance —
`scope_dyn_shrunk` calls `advance_cursor_after_rect` — which is why
headers built with scopes never showed this.) With nothing advanced,
content size reads ~0, `content_is_too_large` is false, and the wheel
handler (correctly) refuses: there is supposedly nothing to scroll.

Fix — hand the extent back explicitly after rendering into the child:

```rust
let mut colui = parent.new_child(UiBuilder::new().max_rect(rect));
let extent = {
    let ui = &mut colui;
    // … render contents …
    ui.min_rect()
};
parent.advance_cursor_after_rect(extent);
```

(Or, when the contents call is a single function: render, then
`let extent = colui.min_rect(); ui.advance_cursor_after_rect(extent);`.)

## Measured containers: registration feeds back

Window pages cannot be resized by a remembered scroll rect. Dialogs
can: `Frame`/`Area` size and centre the card from content `min_rect()`
each frame. A `scope_builder` bleed is remembered into that measure,
so the allocation shifts next frame and the bar still looks inset,
although its hit rect is correct. (Not clip clamping: the bar followed
its rect; the measured frame moved.) Wheel tests alone cannot catch
this — measure the card span and bar edge in a screenshot.

Use an unregistered host; register only height at inner width:

```rust
let mut host = ui.new_child(UiBuilder::new().max_rect(bled_scroll_rect));
ScrollArea::vertical().show(&mut host, |ui| { /* column child inside */ });
let extent = Rect::from_min_max(
    pos2(inner.left(), below), pos2(inner.right(), scroll_rect.bottom()));
ui.advance_cursor_after_rect(extent);
```

## Reference implementations

- **OPDS page** (`crates/ui-egui/src/app/opds.rs`, `opds_page`): header
  scope → `below` cursor → full-width `ScrollArea` (`opds-page`) →
  column child → `contents`. `scroll_fades` is applied on the outer
  scope ui with the scroll output.
- **Library page** (`crates/ui-egui/src/library/view.rs`): same shape;
  `grid::show`/`tree::list` get the full-width scroll ui and column
  rect, creating the child in `show_rows` (`library/view/grid.rs`,
  `tree.rs`). `centred()` measures the outer viewport as before.

## Adopting this on a new page — checklist

1. Draw the page on the full-width ui; find the column rect
   (`(full.width() − 2·MARGIN).clamp(0, MAX_W)`, centred).
2. Render any fixed header in a column scope; capture `below`.
3. Create the one `ScrollArea` (full width, `below..full.bottom()`);
   inside its closure, `new_child` the column (x-range from step 1,
   height = viewport height so loaders centre correctly).
4. Render contents into the child; **`advance_cursor_after_rect`**.
5. Delete any inner scroll container; lists virtualize with
   `show_rows` on the page scroll instead.
6. Test like `tests/library/scroll_page.rs`: seed overflowing content,
   wheel over the far-left and far-right margins, assert an off-screen
   item becomes visible and a fixed header's rect does not move. Wheel
   events need the pointer inside the *window* — clamp test points to
   the window rect.

Small scroll regions that are *not* pages (menus, drawers) keep their
own local `ScrollArea`. The library sheets follow the anatomy within
their dialogs: fixed header, outer-width scroll bleeding into the
margin, column child inside on the header's range, bar at the edge.
