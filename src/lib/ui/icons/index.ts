// Custom "duotone vault" icon set, still on the pages not yet redesigned (the
// new design has no icons). Every icon here follows the same duo-fill
// mechanism: a primary stroke layer (currentColor, always visible) plus a
// secondary "duo" layer whose fill reads `var(--icon-duo, transparent)`.
// The consuming component drives the reveal by setting `--icon-duo` on an
// ancestor element.
// Hard rule (learned in the v1 redesign): every glyph must read COMPLETE at
// rest — the duo fill is a pure tint on shapes that are already part of the
// stroked drawing, never a load-bearing element that only appears on
// activation (a compass without its needle is an empty ring). The only
// stroke-less duo fills are ones whose outline the primary layer already
// draws (the PDF dog-ear, the shield's evenodd-punched keyhole plate).
export { default as OptimizeIcon } from "./OptimizeIcon.svelte";
export { default as DuplicatesIcon } from "./DuplicatesIcon.svelte";
export { default as PrivacyIcon } from "./PrivacyIcon.svelte";
export { default as VideoIcon } from "./VideoIcon.svelte";
export { default as PdfIcon } from "./PdfIcon.svelte";
export { default as SavedIcon } from "./SavedIcon.svelte";
