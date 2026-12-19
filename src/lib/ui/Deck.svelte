<script lang="ts">
  import type { Snippet } from "svelte";

  let { children }: { children: Snippet } = $props();
</script>

<!-- A tool's settings and its one action: a glass side panel. -->
<div class="deck">{@render children()}</div>

<style>
  .deck {
    display: flex;
    flex-direction: column;
    gap: 20px;
    min-height: 0;
    padding: 20px;
    overflow-y: auto;
    overscroll-behavior: contain;
    border: 1px solid var(--glass-edge);
    border-radius: var(--radius-xl);
    background: var(--bg-card);
    box-shadow: var(--glass-shadow);
    backdrop-filter: var(--glass-blur);
    color: var(--text-primary);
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
    color: var(--text-primary);
    font-size: 13px;
    font-weight: 700;
  }

  .deck :global(.pills) {
    display: flex;
    flex-wrap: wrap;
    gap: 4px;
    padding: 4px;
    border-radius: var(--radius-md);
    background: var(--surface-2);
  }

  .deck :global(.pill) {
    flex: 1 1 auto;
    min-height: 36px;
    padding: 0 8px;
    border-radius: var(--radius-sm);
    color: var(--text-secondary);
    font-size: 13px;
    font-weight: 600;
    white-space: nowrap;
    transition:
      background-color var(--duration-normal) var(--ease-out),
      color var(--duration-normal) var(--ease-out),
      box-shadow var(--duration-normal) var(--ease-out);
  }

  .deck :global(.pill:hover) {
    color: var(--text-primary);
  }

  .deck :global(.pill.active) {
    background: var(--bg-solid);
    color: var(--text-primary);
    box-shadow: var(--shadow-sm);
  }

  .deck :global(.control-hint),
  .deck :global(.format-hint) {
    color: var(--text-muted);
    font-size: 12px;
    line-height: 1.5;
  }

  .deck :global(.toggle-row) {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    min-height: 36px;
  }

  .deck :global(.toggle-row .label) {
    color: var(--text-primary);
    font-size: 13px;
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
    border: 1px solid var(--border);
    border-radius: var(--radius-sm);
    background: var(--bg-card);
    color: var(--text-primary);
    font-size: 13px;
    font-weight: 550;
    text-align: left;
    text-overflow: ellipsis;
    white-space: nowrap;
    transition: background-color var(--duration-normal) var(--ease-out);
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
    font-size: 13px;
    font-weight: 650;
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
