# Local vello_cpu 0.5 compatibility patch

Upstream: `hayro` 0.10.0, from crates.io and
https://github.com/LaurenzV/hayro (Apache-2.0 OR MIT).

Hayro 0.10.0 declares `vello_cpu ^0.4`, while Mareader uses 0.5 throughout.
This vendored copy changes only that dependency requirement to `^0.5`; PDF
parsing and rendering logic remain upstream's. The axis-aligned image-sampling
correction is retained in `vendor/vello_cpu`.
