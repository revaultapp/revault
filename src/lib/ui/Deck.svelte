<script lang="ts">
  import type { Snippet } from "svelte";

  let { children }: { children: Snippet } = $props();
</script>

<!-- The settings of a tool not yet redesigned, in one glass card. New screens use one Card each. -->
<section class="glass frame">
  <div class="deck">{@render children()}</div>
</section>

<style>
  .frame {
    display: flex;
    min-height: 0;
  }

  /* Beside a ToolLayout's panel it takes the column, and the panel only what its words need. */
  :global(.settings) > .frame {
    flex: 1 1 auto;
  }

  :global(.both:has(.settings > .frame)) {
    grid-template-rows: minmax(0, 1fr) auto;
  }

  .deck {
    display: flex;
    flex: 1;
    flex-direction: column;
    gap: 20px;
    min-width: 0;
    padding: 22px 24px;
    overflow: hidden auto;
    overscroll-behavior: contain;
    scrollbar-width: thin;
    scrollbar-color: color-mix(in srgb, var(--text-muted) 45%, transparent) transparent;
  }

  /*
   * Controls contract shared with the tool pages (ToolShell, PdfToolView): content passed in
   * as snippets uses these class names, so the panel styles every tool the same way.
   * .control-group > .label, .pills/.pill, .choices/.choice, .toggle-row, .btn-ghost,
   * .output-btn, .control-hint, details.more.
   */
  .deck :global(.control-group) {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }

  .deck :global(.control-group > .label),
  .deck :global(.control-group > label) {
    display: flex;
    align-items: center;
    gap: 6px;
    font-weight: 600;
  }

  .deck :global(.pills) {
    display: flex;
    flex-wrap: wrap;
    gap: 2px;
    padding: 4px;
    border-radius: var(--radius-lg);
    background: var(--well);
    box-shadow: var(--well-shadow);
  }

  .deck :global(.pill) {
    flex: 1 1 auto;
    min-height: 36px;
    padding: 0 8px;
    border-radius: var(--radius-md);
    color: var(--text-secondary);
    white-space: nowrap;
  }

  .deck :global(.pill:hover) {
    color: var(--text-primary);
  }

  .deck :global(.pill.active) {
    background: var(--lift);
    box-shadow: var(--lift-shadow);
    color: var(--text-primary);
    font-weight: 650;
  }

  .deck :global(.control-hint) {
    color: var(--text-muted);
    font-size: var(--text-xs);
    line-height: 1.35;
  }

  .deck :global(.toggle-row) {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    min-height: 36px;
  }

  .deck :global(.toggle-row .label) {
    font-weight: 600;
  }

  .deck :global(.toggle-label) {
    display: flex;
    flex: 1;
    flex-direction: column;
    min-width: 0;
  }

  .deck :global(input[type="range"]) {
    width: 100%;
    accent-color: var(--accent);
  }

  .deck :global(.btn-ghost),
  .deck :global(.output-btn) {
    display: flex;
    align-items: center;
    gap: 8px;
    width: 100%;
    min-height: 40px;
    padding: 0 12px;
    overflow: hidden;
    border-radius: 20px;
    background: var(--lift);
    box-shadow: var(--lift-shadow);
    font-weight: 600;
    text-align: left;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .deck :global(.btn-ghost:hover) {
    background: var(--surface-2);
  }

  /* Secondary settings fold away under "More options". */
  .deck :global(details.more) {
    padding-top: 12px;
    border-top: 1px solid var(--border);
  }

  .deck :global(details.more > summary) {
    display: flex;
    align-items: center;
    justify-content: space-between;
    min-height: 36px;
    color: var(--text-secondary);
    font-weight: 600;
    cursor: pointer;
    list-style: none;
  }

  .deck :global(details.more > summary::-webkit-details-marker) {
    display: none;
  }

  .deck :global(details.more[open] > summary) {
    margin-bottom: 12px;
  }

  .deck :global(details.more[open] > summary svg) {
    transform: rotate(180deg);
  }

  .deck :global(details.more .more-body) {
    display: flex;
    flex-direction: column;
    gap: 16px;
  }
</style>
