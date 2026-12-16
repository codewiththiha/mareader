# ADR 0008: the corner keeps its eager card write and its spare arm

> **Index:** [`AGENTS.md`](../../AGENTS.md) · [`Docs map`](../README.md) · **Related:** [`../study/reader-and-space.md`](../study/reader-and-space.md) · [`../study-mode.md`](../study-mode.md) · [`0007-engine-first.md`](0007-engine-first.md)

- **Status:** accepted, 2026-12-07
- **Context:** the review that closed the reactive-study round — the reader's
  corner, the recall's rings, and the AI spending behind them — ended with
  three items that are choices rather than defects: a `match` arm in the
  corner's press handling that no line can reach, a card written for a word
  the moment its field opens, and single-word recalls writing one card per
  request. All three were re-examined while the review's other findings were
  fixed, and all three stay as they are. This records why, and what would
  change the answer.
- **Decision:**
  - **The spare arm stays.** `Line::of` is the one place a line's buttons are
    built, and it gives a helper's line only *Cancel* — nothing at all once
    the job has ended — so no *View* press can ever carry one. The arm exists
    because the press handler matches the pair `(Button, Key)`, and no type
    excludes that pair. The crate denies the panicking macros
    (`clippy::panic`, `clippy::unreachable`), and a silent no-op is also the
    right answer if the invariant ever slipped: a helper keeps nothing to
    open.
  - **The card is still asked for at the open.** `Recalling::warm_up` sends
    the request as the field opens, so a word memorized on the first try
    still reaches Space with a meaning ([`../study-mode.md`](../study-mode.md)),
    and the write is usually finished long before an answer is sent, so on a
    model with one slot the judge does not queue behind it. It is a move of
    spend, not an addition: the sense pass it replaced was paid at the open
    too, and a recall now costs two requests rather than three. A card that
    lands is cached, so reopening an abandoned word costs nothing; the only
    waste is a field left behind, and each is dropped once it owes nothing
    more.
  - **A recall still writes its one card alone.** The deck batches up to ten
    words into one prompt because it has ten to write. A recall has one, so
    there is nothing to batch with.
- **Consequences:**
  - Typed buttons — lines emitting a narrower view target instead of a raw
    `(Button, Key)` pair — earn their churn when several new line or job
    kinds arrive at once and the compiler should refuse a mismatched button
    at the source.
  - A short delay before the write (~400 ms, cancelled when the field closes
    first) is the settled design if accidental opens ever show up as a
    measured number, such as requests per recall. It costs a clock in the
    recall, which keeps none today, and a rewrite of the tests that watch the
    card from the frame the field opens.
  - Coalescing a recall's card into a look-ahead deck's request becomes worth
    building once the two are measured to overlap often, not before.
