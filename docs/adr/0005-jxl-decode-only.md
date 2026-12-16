# 0005. JPEG XL is decode-only

- Status: Accepted
- Date: 2026-03-15

## Context

JPEG XL compresses well, and some cameras and phones produce it. But output
is only useful if users can open it: at the time of this decision, Safari
displayed JPEG XL but Chrome and Firefox did not by default, and many viewers
and upload forms reject it.

## Decision

- Accept `.jxl` as input. It is decoded with `jxl-oxide` (pure Rust) in
  `image_io`, with the same dimension limits as other formats, and can be
  converted, resized, thumbnailed or embedded in a PDF like any other image.
- Do not offer JPEG XL as an output format. Outputs are JPEG, PNG, WebP and
  AVIF.

## Consequences

- No JXL encoder dependency.
- Users never get a file they cannot open or share.
- Revisit when Chrome displays JPEG XL by default.
