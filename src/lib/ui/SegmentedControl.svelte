<script lang="ts">
  import type { LucideIcon } from "@lucide/svelte";
  import { nextSegmentIndex } from "./segmentedNav";

  interface Segment {
    id: string;
    label: string;
    icon?: LucideIcon;
  }

  let {
    segments,
    selected = $bindable(),
    onselect,
    label,
    hardware = false,
  }: {
    segments: readonly Segment[];
    selected: string;
    onselect?: (id: string) => void;
    label: string;
    /** Graphite keys, for the toolbar (chrome); content switches stay steel. */
    hardware?: boolean;
  } = $props();

  // Refs for each button so we can measure widths/offsets
  let buttonEls: HTMLButtonElement[] = $state([]);
  let containerEl: HTMLDivElement | undefined = $state();

  let selectedIndex = $derived(segments.findIndex((s) => s.id === selected));

  // Pill position + size, driven by the active button's geometry.
  // Both axes are measured (not just X) so the control can flex-wrap onto
  // multiple rows at narrow widths / long locales without the pill
  // detaching from its segment.
  let pillLeft = $state(0);
  let pillTop = $state(0);
  let pillWidth = $state(0);
  let pillHeight = $state(0);
  let measured = $state(false);

  function measure() {
    const idx = segments.findIndex((s) => s.id === selected);
    const btn = buttonEls[idx];
    if (!btn || !containerEl) return;

    const containerRect = containerEl.getBoundingClientRect();
    const btnRect = btn.getBoundingClientRect();

    // The pill is absolutely positioned from the padding box, inside the border.
    pillLeft = btnRect.left - containerRect.left - containerEl.clientLeft;
    pillTop = btnRect.top - containerRect.top - containerEl.clientTop;
    pillWidth = btnRect.width;
    pillHeight = btnRect.height;
    measured = true;
  }

  function selectSegment(id: string) {
    selected = id;
    onselect?.(id);
  }

  function handleKeydown(e: KeyboardEvent) {
    const current = selectedIndex === -1 ? 0 : selectedIndex;
    const target = nextSegmentIndex(current, e.key, segments.length);
    if (target === null) return;
    e.preventDefault();
    buttonEls[target]?.focus();
    selectSegment(segments[target].id);
  }

  // Re-measure whenever `selected` or `segments` changes (e.g. locale switch) or on mount
  $effect(() => {
    // Touch `selected` and `segments` to subscribe to changes
    void selected;
    void segments;
    // Use a microtask so the DOM has updated
    queueMicrotask(measure);
  });

  // Wrapping means a window resize can move the active segment to another
  // row — track container size so the pill follows the reflow.
  $effect(() => {
    if (!containerEl) return;
    const ro = new ResizeObserver(() => measure());
    ro.observe(containerEl);
    return () => ro.disconnect();
  });
</script>

<div
  class="segmented-control"
  class:hardware
  bind:this={containerEl}
  role="radiogroup"
  aria-label={label}
  tabindex="-1"
  onkeydown={handleKeydown}
>
  <!-- Sliding pill indicator -->
  <div
    class="thumb"
    class:thumb--visible={measured}
    style="transform: translate({pillLeft}px, {pillTop}px); width: {pillWidth}px; height: {pillHeight}px;"
    aria-hidden="true"
  ></div>

  {#each segments as segment, i (segment.id)}
    {@const isSelected = selected === segment.id}
    <button
      class="segment"
      class:segment--active={isSelected}
      bind:this={buttonEls[i]}
      onclick={() => selectSegment(segment.id)}
      type="button"
      role="radio"
      aria-checked={isSelected}
      tabindex={i === (selectedIndex === -1 ? 0 : selectedIndex) ? 0 : -1}
    >
      {#if segment.icon}
        {@const Icon = segment.icon}
        <Icon size={16} strokeWidth={2} />
      {/if}
      <span>{segment.label}</span>
    </button>
  {/each}
</div>

<style>
  .segmented-control {
    position: relative;
    display: inline-flex;
    /* Wrap instead of overflowing: 5 icon+label modes (PdfPage) exceed the
       usable width at minWidth×ES/FR locales — the #75 bug class, one level
       up. The measured pill tracks both axes so wrapping stays coherent. */
    flex-wrap: wrap;
    justify-content: center;
    align-items: center;
    gap: 2px;
    padding: 4px;
    border-radius: 12px;
    background: var(--navy-bg);
    border: 1px solid var(--border);
    /* A track milled into the surface. */
    box-shadow: inset 0 1px 2px rgba(0, 0, 0, 0.08);
  }

  .segmented-control.hardware {
    border-color: var(--chrome-edge);
    background: var(--chrome-surface);
    box-shadow: var(--shadow-slot);
  }

  /* The sliding key. Not `.pill`: that name is the tool deck's option-key contract. */
  .thumb {
    position: absolute;
    top: 0;
    left: 0;
    border-radius: 9px;
    background: var(--bg-card);
    box-shadow:
      var(--shadow-xs),
      0 1px 3px rgba(0, 0, 0, 0.1);
    transition: transform var(--duration-slow) var(--ease-in-out);
    will-change: transform;
    opacity: 0;
    pointer-events: none;
    z-index: 0;
  }

  .thumb--visible {
    opacity: 1;
  }

  .segment {
    position: relative;
    z-index: 1;
    display: flex;
    align-items: center;
    gap: 6px;
    padding: 7px 16px;
    border-radius: 9px;
    font-size: 13px;
    font-weight: 500;
    color: var(--text-secondary);
    background: none;
    border: none;
    cursor: pointer;
    white-space: nowrap;
    transition: color var(--duration-normal) var(--ease-out);
    user-select: none;
    -webkit-user-select: none;
  }

  .segment:hover:not(.segment--active) {
    color: var(--text-secondary);
  }

  .segment--active {
    color: var(--text-primary);
    font-weight: 600;
  }

  /* Ensure icons align nicely */
  .segment :global(svg) {
    flex-shrink: 0;
  }

  .hardware .thumb {
    background: var(--chrome-raised);
    box-shadow: var(--shadow-raised);
  }

  .hardware .segment {
    color: var(--chrome-text-muted);
  }

  .hardware .segment--active {
    color: var(--chrome-text-primary);
  }

  .hardware .segment--active :global(svg) {
    color: var(--accent);
  }
</style>
