<script lang="ts" generics="V extends string">
  import { nextSegmentIndex } from "./segmentedNav.ts";

  interface Option {
    value: V;
    label: string;
    /** One line on what the choice means; it shows once chosen. */
    hint?: string;
  }

  let {
    label,
    options,
    value,
    onchange,
  }: {
    label: string;
    options: Option[];
    value: V;
    onchange: (value: V) => void;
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
  <div class="choices well" role="radiogroup" aria-labelledby="{id}-label">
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
        {option.label}
        {#if option.hint && value === option.value}<small>{option.hint}</small>{/if}
      </button>
    {/each}
  </div>
</div>

<style>
  .choice-group {
    display: flex;
    flex: 1;
    flex-direction: column;
    gap: 10px;
  }

  .group-label {
    font-weight: 600;
  }

  .choices {
    display: flex;
    flex: 1;
    flex-direction: column;
    margin: 0 -14px;
    padding: 4px;
  }

  .choice {
    display: flex;
    flex: 1 0 auto;
    flex-direction: column;
    justify-content: center;
    min-height: 40px;
    padding: 6px 10px;
    border-radius: var(--radius-md);
    color: var(--text-secondary);
    line-height: 1.35;
    text-align: left;
  }

  .choice:hover {
    background: var(--surface-2);
  }

  .choice[aria-checked="true"] {
    background: var(--lift);
    box-shadow: var(--lift-shadow);
    color: var(--text-primary);
    font-weight: 650;
  }

  small {
    color: var(--text-secondary);
    font-size: var(--text-xs);
    font-weight: 500;
    line-height: 1.3;
  }
</style>
