# Local image-sampling patch

Upstream: `vello_cpu` 0.4.0, from crates.io and
https://github.com/linebender/vello (Apache-2.0 OR MIT).

The published axis-aligned nearest-neighbor and u8 bilinear painters advance
their x sample position with an `f32` running sum. Whole-page and shifted-tile
spans therefore sample different source columns as rounding accumulates.

This vendored copy keeps the existing SIMD painters but recomputes each chunk's
position from the scalar `f64` position and advances that position with the
image's `f64` x advance. The generic painters already use this precision. No
color precision, render mode, API, or the separate `vello_cpu` 0.5 dependency
changes.

Remove this patch when the locked 0.4 dependency contains the correction.
