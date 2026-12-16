# 0003. No Office to/from PDF conversion

- Status: Accepted
- Date: 2026-07-17

## Context

DOCX/XLSX/PPTX to PDF (and back) is among the most requested conversions.
ReVault ships as a small, offline, MIT-licensed desktop app. Every engine we
evaluated failed at least one of those constraints or produced wrong output:

- Pandoc re-lays out documents instead of rendering them, so tables and page
  layout break.
- LibreOffice headless adds roughly 300 MB and crashes in headless mode on
  macOS.
- OnlyOffice's converter (x2t) is AGPL.
- Tools that do ship it (Stirling-PDF, ConvertX, via LibreOffice) have broken
  PDF to DOCX output in production.

## Decision

Do not build Office to/from PDF. PDF Tools stays on what can be done well in
pure Rust or with the bundled pdfium: metadata stripping, stream compression,
merge/split, images to PDF, PDF to images.

## Consequences

- No large or AGPL dependency, and no feature that ships known-broken output.
- Users who need it use a dedicated office suite.
- Revisit in 2027-H1: pure-Rust DOCX to PDF engines were maturing at the time
  of this decision. Reopen only if one renders tables and layout faithfully,
  stays small, and has a permissive license.
