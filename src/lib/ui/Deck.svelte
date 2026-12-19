<script lang="ts">
  import type { Snippet } from "svelte";

  let { children }: { children: Snippet } = $props();
</script>

<!-- A tool's options and its main action, on a graphite deck. -->
<div class="deck">{@render children()}</div>

<style>
  /* The control deck: graphite hardware in both themes. Redefining the colour
     tokens here makes every control inside (pills, labels, toggles, ghost
     buttons, the run summary) take the hardware look without its own CSS. */
  .deck {
    --text-primary: var(--chrome-text-primary);
    --text-secondary: var(--chrome-text-muted);
    --text-muted: var(--chrome-label);
    --border: var(--chrome-border);
    --navy-bg: var(--chrome-raised);
    --bg-card: var(--chrome-deep);
    --bg-main: var(--chrome-deep);
    --accent-text: var(--accent);
    --warning-text: var(--warning);
    --danger-text: var(--danger);
    --toggle-off: var(--chrome-raised);
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    column-gap: 24px;
    row-gap: 12px;
    padding: 16px 20px;
    border-radius: var(--radius-md);
    background: var(--chrome-surface);
    box-shadow: var(--shadow-deck);
    color: var(--text-primary);
  }

  .deck :global(.action-btn) {
    margin-left: auto;
    padding: 8px 24px;
    font-size: 13px;
  }

  /*
   * Shared slot styles — these :global() rules style content passed via
   * Svelte snippets from the tool pages (ToolShell) and the PDF modes
   * (PdfToolView).
   * Child components MUST use these class names: .control-group, .pill,
   * .quality-value, .btn-ghost, .output-btn, .btn-icon
   * This is an intentional design contract, not an accident.
   */
  .deck :global(.control-group) {
    display: flex;
    flex-direction: column;
    gap: 4px;
  }

  /* Instrument labels. */
  /* Direct children only: a toggle's <label> inside a group keeps body text. */
  .deck :global(.control-group > label),
  .deck :global(.control-group > .label) {
    font-family: var(--font-mono);
    font-size: 11px;
    font-weight: 600;
    text-transform: uppercase;
    letter-spacing: 0.1em;
    color: var(--text-muted);
  }

  /* Option keys in a recessed track; the chosen one is raised and its LED lit
     (the accent stays a signal, not a block of colour). */
  .deck :global(.pills) {
    display: flex;
    flex-wrap: wrap;
    gap: 2px;
    padding: 3px;
    border-radius: var(--radius-sm);
    background: var(--chrome-deep);
    box-shadow: var(--shadow-slot);
  }

  .deck :global(.pill) {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    padding: 4px 12px;
    border-radius: 6px;
    font-size: 12px;
    font-weight: 500;
    color: var(--text-secondary);
    background: transparent;
    transition:
      background var(--duration-normal) var(--ease-out),
      color var(--duration-normal) var(--ease-out);
  }

  .deck :global(.pill:hover:not(.active)) {
    background: var(--chrome-hover-bg);
    color: var(--text-primary);
  }

  .deck :global(.pill:active) {
    transform: scale(0.97);
  }

  .deck :global(.pill.active) {
    background: var(--chrome-raised);
    color: var(--text-primary);
    box-shadow: var(--shadow-raised);
  }

  .deck :global(.pill.active)::before {
    content: "";
    width: 6px;
    height: 6px;
    border-radius: 50%;
    background: var(--accent);
    box-shadow: var(--led-glow);
  }

  .deck :global(.quality-value) {
    color: var(--accent-text);
    text-transform: none;
    letter-spacing: 0;
  }

  .deck :global(input[type="range"]) {
    width: 160px;
    accent-color: var(--accent);
  }

  .deck :global(.btn-ghost) {
    display: flex;
    align-items: center;
    gap: 6px;
    padding: 5px 12px;
    border-radius: 6px;
    font-size: 12px;
    font-weight: 500;
    color: var(--text-secondary);
    border: 1px solid var(--border);
    transition:
      background var(--duration-normal) var(--ease-out),
      border-color var(--duration-normal) var(--ease-out);
  }

  .deck :global(.btn-ghost:hover) {
    background: var(--navy-bg);
    border-color: var(--text-muted);
  }

  .deck :global(.output-btn) {
    max-width: 200px;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .deck :global(.deck-row) {
    width: 100%;
    display: flex;
    flex-wrap: wrap;
    gap: 20px;
    align-items: flex-start;
  }

  .deck :global(.deck-divider) {
    width: 100%;
    height: 1px;
    margin: 2px 0;
    background: var(--chrome-edge);
    box-shadow: 0 1px 0 rgba(255, 255, 255, 0.04);
  }

  .deck :global(.toggle-row) {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 16px;
    min-width: 240px;
  }

  .deck :global(.toggle-row .label) {
    font-family: var(--font);
    font-size: 13px;
    font-weight: 500;
    color: var(--text-secondary);
    letter-spacing: 0;
    text-transform: none;
  }

  .deck :global(.toggle-label) {
    flex: 1;
    min-width: 0;
  }

  .deck :global(.control-hint) {
    display: block;
    font-size: 11px;
    color: var(--text-muted);
    margin-top: 1px;
  }
</style>
