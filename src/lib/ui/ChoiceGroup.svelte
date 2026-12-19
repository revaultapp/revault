<script lang="ts" generics="V extends string">
  import { nextSegmentIndex } from "./segmentedNav.ts";

  interface Option {
    value: V;
    label: string;
    /** One line on what the choice means. */
    hint: string;
  }

  let {
    label,
    options,
    value,
    onchange,
    row = false,
  }: {
    label: string;
    options: Option[];
    value: V;
    onchange: (value: V) => void;
    /** Side by side instead of stacked. */
    row?: boolean;
  } = $props();

  const id = $props.id();
  let buttons: HTMLButtonElement[] = $state([]);

  // Radiogroup keys: arrows move and select, Home/End jump; Tab leaves the group.
  function onkeydown(e: KeyboardEvent, index: number) {
    const next = nextSegmentIndex(index, e.key, options.length);
    if (next === null) return;
    e.preventDefault();
    onchange(options[next].value);
    buttons[next]?.focus();
  }
</script>

<div class="choice-group">
  <span class="group-label" id="{id}-label">{label}</span>
  <div class="choices" class:row role="radiogroup" aria-labelledby="{id}-label">
    {#each options as option, i (option.value)}
      <button
        type="button"
        role="radio"
        class="choice"
        aria-checked={value === option.value}
        tabindex={value === option.value ? 0 : -1}
        bind:this={buttons[i]}
        onclick={() => onchange(option.value)}
        onkeydown={(e) => onkeydown(e, i)}
      >
        <span class="dot" aria-hidden="true"></span>
        <span class="text"><b>{option.label}</b><span>{option.hint}</span></span>
      </button>
    {/each}
  </div>
</div>

<style>
  .choice-group {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }

  .group-label {
    color: var(--text-primary);
    font-size: 13px;
    font-weight: 700;
  }

  .choices {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }

  .choices.row {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(200px, 1fr));
  }

  .choice {
    display: flex;
    align-items: flex-start;
    gap: 12px;
    min-height: 36px;
    padding: 12px;
    border: 1px solid var(--border);
    border-radius: var(--radius-md);
    background: var(--bg-card);
    text-align: left;
    transition:
      border-color var(--duration-normal) var(--ease-out),
      background-color var(--duration-normal) var(--ease-out);
  }

  .choice:hover {
    border-color: var(--border-strong);
  }

  /* Never colour alone: the filled dot marks the choice too. */
  .choice[aria-checked="true"] {
    border-color: var(--accent);
    background: var(--accent-subtle);
  }

  .dot {
    flex-shrink: 0;
    width: 16px;
    height: 16px;
    margin-top: 2px;
    border: 2px solid var(--border-strong);
    border-radius: 50%;
    background: var(--bg-solid);
  }

  .choice[aria-checked="true"] .dot {
    border: 5px solid var(--accent-text);
  }

  .text {
    display: flex;
    flex-direction: column;
    gap: 2px;
    color: var(--text-secondary);
    font-size: 12px;
    line-height: 1.4;
  }

  .text b {
    color: var(--text-primary);
    font-size: 13px;
    font-weight: 700;
  }
</style>
