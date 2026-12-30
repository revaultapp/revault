<script lang="ts">
  import { nextSegmentIndex } from "./segmentedNav";

  interface Segment {
    id: string;
    label: string;
  }

  let {
    segments,
    selected = $bindable(),
    onselect,
    label,
    tools = false,
  }: {
    segments: readonly Segment[];
    selected: string;
    onselect?: (id: string) => void;
    label: string;
    /** The tool selector at the top of a screen: its own glass card, and bigger. */
    tools?: boolean;
  } = $props();

  let buttonEls: HTMLButtonElement[] = $state([]);
  let selectedIndex = $derived(segments.findIndex((s) => s.id === selected));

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
</script>

<div
  class="segmented-control {tools ? 'glass tools' : 'well'}"
  role="radiogroup"
  aria-label={label}
  tabindex="-1"
  onkeydown={handleKeydown}
>
  {#each segments as segment, i (segment.id)}
    <button
      class="segment"
      bind:this={buttonEls[i]}
      onclick={() => selectSegment(segment.id)}
      type="button"
      role="radio"
      aria-checked={selected === segment.id}
      tabindex={i === (selectedIndex === -1 ? 0 : selectedIndex) ? 0 : -1}
    >
      {segment.label}
    </button>
  {/each}
</div>

<style>
  .segmented-control {
    display: flex;
    flex-wrap: wrap;
    gap: 2px;
    padding: 4px;
  }

  .segment {
    flex: 1 1 auto;
    min-height: 36px;
    padding: 0 14px;
    border-radius: var(--radius-md);
    color: var(--text-secondary);
    white-space: nowrap;
  }

  .segment:hover {
    background: var(--surface-2);
    color: var(--text-primary);
  }

  .segment[aria-checked="true"] {
    background: var(--lift);
    box-shadow: var(--lift-shadow);
    color: var(--text-primary);
    font-weight: 650;
  }

  .tools {
    flex-shrink: 0;
    gap: 4px;
    padding: 8px;
  }

  .tools .segment {
    flex-basis: 0;
    min-height: 48px;
    border-radius: 20px;
    font-size: var(--text-lg);
  }

  @media (max-width: 1080px) {
    .tools .segment {
      flex-basis: auto;
      padding: 0 6px;
      font-size: var(--text-base);
    }
  }
</style>
