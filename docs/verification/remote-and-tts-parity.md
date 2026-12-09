# Verification: On-Demand CI Shots, Memory, and Voice Parity

> **Index:** [`AGENTS.md`](../../AGENTS.md) · [`Docs map`](../README.md) · **Parent:** [`docs/verification.md`](../verification.md) · **Related:** [`sandbox-cache.md`](sandbox-cache.md) · [`../memory.md`](../memory.md) · [`../development.md`](../development.md)

## Screenshots from CI

```sh
python3 tools/ci.py shots \
  "grid pdf=sample:20 workers=0 texture=grid gap=false scroll=900" \
  "dark pdf=sample:20 workers=0 theme=dark panes=2"
```

- **Format.** Each argument is one shot: a file name, then the `shot`
  example's `key=value` options (see `crates/ui-egui/examples/shot.rs`).
  `workers=0` renders pages synchronously, so page content appears in the
  shot; without it, the shot may show blank pages.
- **Any setting (2026-10-22).** `set=<dotted.path>:<json>` writes one
  settings field through `Settings::set_path`, then sanitizes, for
  example `set=layout.progress_bar:false`. Every switch can be
  shot on and off without a new key; an unknown path fails the shot.
- **What happens.** The `Remote` workflow renders on lavapipe, the same
  software GPU the tests use. It reuses Check's `linux` build cache and
  uploads only the PNGs, kept for 3 days.
- **Where they land.** In `target/remote/shots/<name>.png`; open them with
  `read_file`.
- **The commit must be pushed.** Shots render a pushed commit (`--rev`,
  default `HEAD`), so push the work branch first. Uncommitted edits are not
  in the shot.

This beats building the browser preview and screenshotting it in a local
Chromium. The native renderer is the product; a wasm build here costs a
second cold build for another target, a wasm-bindgen install, and a
~150 MB browser plus its system libraries.

## The browser preview from CI

`python3 tools/ci.py web` builds `tools/web.sh`'s output in CI, with the
wasm-bindgen version that `Cargo.lock` pins. It also tries a headless-Chrome
screenshot, `preview.png`; that part is best-effort. Everything lands in
`target/remote/web/` (or `--out DIR`). To show the user the live preview:

```sh
python3 -m http.server -d target/remote/web 8000 --bind 0.0.0.0
```

Use it only to check the browser preview itself. Desktop changes are
checked with shots.

## Memory from CI

`python3 tools/ci.py memory --ref BRANCH --rev SHA` runs the Remote memory
task: two PDFs and two EPUBs read in rounds, a 3,000-PDF library and 20,000
books without files, then the EPUB layout test. It takes about 15 minutes.

- **Where it lands.** `target/remote/memory/memory.md` (each workload's
  rows and budgets) and `layout.txt`; the run's summary shows the same.
- **The verdict.** The command returns 1 when any budget reads `**no**`.
  Piped through `sed` or `grep`, that status is lost, so read the file.
- **What the numbers mean.** `docs/memory.md`, including why RSS on CI's
  software GPU counts what a real GPU keeps in VRAM.

## Kokoro parity from CI

`python3 tools/ci.py kokoro --ref BRANCH --rev SHA` runs `tools/kokoro-parity`,
which loads the pinned Kokoro model twice: once through `mareader-kokoro`, once
through the reference Rust build it was ported from. Both get the same phonemes,
voice and frame timing.

- **Activation.** The reference runs ALBERT's feed-forward with exact GELU.
  PyTorch's Kokoro, left at ALBERT's default, and Kitten's exports use its
  tanh form, as the app does; here ours is set to exact GELU to compare alike.
- **Exact stages.** Phoneme encoder, projection, duration encoder, raw and
  rounded durations, pitch and energy curves, text encoder. Each is "same"
  under 1e-3 relative error, "close" under 1e-2, else it fails.
- **Audio.** The noise source is seeded here but random there, so waveforms
  can't match sample for sample. Takes must agree in length (within 2%), RMS
  (within 0.9 to 1.1 times), 10 ms loudness curve and waveform (correlation
  above 0.98 each; two reference runs reach about 0.994). This holds for the
  decoder alone and for whole texts, chunks and pauses included.
- **Generator steps.** The tool carries a copy of the reference decoder that
  draws noise as ours does. Fed the same seed, every generator step is listed
  side by side, and the final audio must correlate above 0.99. Noise
  diagnostics show how far reseeding or silencing the noise moves each take.
- **G2P.** `mareader-g2p` against `loqui-g2p` 0.4.0, the crate it ports, in
  both dialects: prose, tricky sentences, thousands of numbers, years, money,
  a third of each lexicon with cased and suffixed forms, and made-up words for
  the neural model. Every input must give the same phonemes and tokens. The
  G2P files download with the model; `kokoro-parity <dir> <out> g2p` runs
  this part alone.
- **Builds.** Each smaller build (16-bit and 8-bit GGUF, 8-bit ONNX) speaks
  the same phonemes as the full weights, noise seeded alike. Rounded durations
  can shift a frame, so the gates are loudness curve, length and RMS: Half
  above 0.98 within 2% and 10%, Small above 0.95 and Tiny above 0.8, both
  within 5% and 15%. Waveform correlation and matching durations are listed
  too. Tiny's coarser 8-bit file drifts as far under onnxruntime, so it is
  also run against the reference loaded with its own weights: every stage
  must agree as Full's do, and the audio on equal noise above 0.99.
  `kokoro-parity <dir> <out> builds` runs this with the G2P part.
- **Where it lands.** `target/remote/kokoro/summary.md`, plus each take as
  WAV to listen to. Speed rows give real-time factors on CI's CPU.
- **The model.** Fetched from its pinned revision, checked by SHA-256 and kept
  in the Actions cache.

## Piper parity from CI

`python3 tools/ci.py piper --ref BRANCH --rev SHA` runs `tools/piper-parity`
on six pinned voices: low, medium and high quality, American and British, one
with 109 speakers. Our G2P writes each sentence's phonemes and ids once; both
sides speak those same ids.

- **Noiseless.** With both noise scales at 0 the model is deterministic, so
  `mareader-vits` must match onnxruntime running the voice's own ONNX file:
  the same length to the sample (in at least 80% of sentences, since a
  duration can round across a frame) and waveform correlation of 0.999 or more.
- **With noise.** The noise differs, so totals are compared: length within
  15% and RMS within 25% of the reference.
- **Phonemes.** Our G2P's phonemes, respelled for the voice's espeak style,
  against espeak's own for the same text; the error rate must stay under 25%.
  espeak and onnxruntime come from `piper-tts` in this job only; neither is
  linked into or shipped with the app.
- **Where it lands.** `target/remote/piper/summary.md`, with load time and
  real-time factors for both sides, and the first takes as WAV.
- **The voices.** Fetched from their pinned revision, checked by SHA-256 and
  kept in the Actions cache.
- **The engine.** The app's own Piper engine then speaks two sentences from
  two voices laid out as downloads leave them, and the summary gains when the
  first sound was ready. The kokoro task does the same for Kokoro.

## Kitten parity from CI

`python3 tools/ci.py kitten --ref BRANCH --rev SHA` runs `tools/kitten-parity`
on Kitten's four pinned builds: Nano in full precision and 8-bit, Micro and
Mini. Our G2P writes ten sentences' phonemes and ids once, the voice rotating
through all eight; both sides speak those same ids at speed 1.

- **Seeded alike.** The reference graph's random nodes are swapped for our
  seeded noise and fixed phases, so `mareader-kokoro` must match onnxruntime
  on full-precision Nano: equal durations and length in at least 80% of
  sentences and waveform correlation of 0.99 or more. Silenced noise would not
  do: unvoiced stretches then turn constant, and their spectrum's empty bins
  get phases from rounding alone.
- **Weights by name.** Every build must yield each weight full-precision Nano
  does, since a missing norm or bias would otherwise load as its default. An
  export that merged identical norms drops their nodes; those count apart, as
  Mini's norms are all 1 and 0.
- **Every build.** Total length within 10% and RMS within 25%. The 8-bit
  builds round activations as onnxruntime runs them, so their waves differ.
- **Phonemes.** Ours against espeak's, as for Piper, under 25% error. espeak
  and onnxruntime are installed in this job only.
- **Where it lands.** `target/remote/kitten/summary.md`, with the sizes read
  from each file, load time, real-time factors and the first takes as WAV.
- **The engine.** The app's own Kitten engine then speaks two sentences from
  a Nano build laid out as downloads leave it.

## Other languages' phonemes from CI

`python3 tools/ci.py ipa --ref BRANCH --rev SHA` builds `mareader-ipa`'s
`ipa` example and runs `tools/ipa-parity/check.py`: 500 public-domain
sentences a language, our phonemes against espeak-ng's, which Kokoro's Spanish,
Italian, Portuguese, French, Hindi and Turkish voices were trained on. Turkish
sentences come from Ömer Seyfettin's short stories (d. 1920), public domain.

- **As the voices read them.** espeak's side takes misaki's steps for Kokoro,
  ties written as single letters; both sides keep only Kokoro's vocabulary.
- **The gate.** Phoneme error at most 0.5% for Spanish, whose spelling gives
  its sounds and stress, and 5% for Italian, where stress and open vowels are
  partly a matter of the word. Portuguese and French may err 2%: open vowels
  and links between words follow the word there too. Hindi may err 2%, where
  the unsaid `a` and stress follow the shape of the word. Turkish may err 6%:
  its vowels open and close with the syllable, which our rules split their own
  way, and stress moves with suffixes the spelling does not mark.
- **The danda.** espeak says nothing for `।`; our rules read it as a full
  stop, so Kokoro pauses there. The check hands espeak a full stop instead.
- **Where it lands.** `target/remote/ipa/summary.md`, with the most frequent
  words that differ. espeak-ng and phonemizer are installed in this job only.

## Chinese phonemes from CI

`python3 tools/ci.py hanzi --ref BRANCH --rev SHA` builds `mareader-hanzi`'s
`hanzi` example and runs `tools/hanzi-parity/check.py`: 500 sentences, most
from two public-domain novels, the rest numbers, punctuation and mixed
scripts, our phonemes against misaki's `ZHG2P()`, the reader Kokoro-82M runs.

- **The same data.** The check fetches the dictionaries from the commits the
  app pins, sizes and checksums checked; misaki runs with jieba, pypinyin and
  cn2an at those versions.
- **The gate.** Phoneme error at most 0.1%: this is a port, not rules of our
  own, so it should agree word for word, spaces included.
- **Where it lands.** `target/remote/hanzi/summary.md`. misaki and its
  Chinese tools are installed in this job only.

## System voices from CI

`python3 tools/ci.py system --ref BRANCH --rev SHA` runs `mareader-speech`'s
system-voice tests on a macOS and a Windows runner, where the system's own
speech works; the Linux test job has none.

- **Opened again.** Read aloud stopped and started, or the settings tab
  reopened, opens the system's voices anew. macOS lets its speech open only
  once a run, so every system voicer shares that one.
- **Side by side.** The settings tab can sample a voice while a book is read:
  each keeps its own voice and tone, and stopping one never stops the other.
- **Where it lands.** `target/remote/system/summary.md`, a verdict per system.
