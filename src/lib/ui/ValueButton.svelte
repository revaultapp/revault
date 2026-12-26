<script lang="ts" generics="V extends string">
  import Button from "./Button.svelte";
  import { nextSegmentIndex } from "./segmentedNav.ts";

  let {
    label,
    options,
    value,
    placeholder,
    onchange,
  }: {
    /** What is being chosen ("Format"): read with the value, and as the sheet's name. */
    label: string;
    options: { value: V; label: string; hint?: string }[];
    /** null while nothing is chosen: the button says `placeholder`. */
    value: V | null;
    placeholder?: string;
    onchange: (value: V) => void;
  } = $props();

  let button = $state<HTMLButtonElement>();
  let sheet = $state<HTMLDialogElement>();
  let open = $state(false);
  let text = $derived(options.find((o) => o.value === value)?.label ?? placeholder);

  // A modal <dialog>: it sits over everything whatever card or list the button is in, takes the
  // focus, closes with Escape and gives the focus back.
  function show() {
    if (!button || !sheet) return;
    open = true;
    sheet.showModal();
    const at = button.getBoundingClientRect();
    const { width, height } = sheet.getBoundingClientRect();
    const below = at.bottom + 8;
    sheet.style.left = `${Math.max(16, at.right - width)}px`;
    sheet.style.top = `${below + height > innerHeight - 16 ? Math.max(16, at.top - 8 - height) : below}px`;
    const chosen = Math.max(
      0,
      options.findIndex((o) => o.value === value),
    );
    sheet.querySelectorAll<HTMLElement>("[role=option]")[chosen]?.focus();
  }

  function choose(next: V) {
    sheet?.close();
    if (next !== value) onchange(next);
  }

  function onkeydown(e: KeyboardEvent, index: number) {
    const next = nextSegmentIndex(index, e.key, options.length);
    if (next === null) return;
    e.preventDefault();
    sheet?.querySelectorAll<HTMLElement>("[role=option]")[next].focus();
  }
</script>

<Button
  variant="ghost"
  bind:el={button}
  aria-haspopup="listbox"
  aria-expanded={open}
  aria-label="{label}: {text}"
  onclick={show}
>
  {text}
</Button>

<!-- A press outside the sheet lands on the dialog itself, its backdrop. -->
<dialog
  bind:this={sheet}
  onclose={() => (open = false)}
  onclick={(e) => e.target === sheet && sheet?.close()}
>
  <div role="listbox" aria-label={label}>
    {#each options as option, i (option.value)}
      <button
        type="button"
        role="option"
        aria-selected={option.value === value}
        onclick={() => choose(option.value)}
        onkeydown={(e) => onkeydown(e, i)}
      >
        {option.label}
        {#if option.hint}<small>{option.hint}</small>{/if}
      </button>
    {/each}
  </div>
</dialog>

<style>
  dialog {
    position: fixed;
    inset: auto;
    max-height: calc(100vh - 32px);
    overflow-y: auto;
    border: 0;
    border-radius: var(--radius-lg);
    background: var(--bg-solid);
    box-shadow: var(--shadow-lg);
    color: var(--text-primary);
  }

  dialog::backdrop {
    background: none;
  }

  [role="listbox"] {
    display: grid;
    min-width: 200px;
    max-width: 320px;
    padding: 4px;
  }

  button {
    min-height: 38px;
    padding: 4px 14px;
    border-radius: var(--radius-md);
    color: var(--text-secondary);
    line-height: 1.35;
    text-align: left;
  }

  button:hover {
    background: var(--surface-2);
  }

  button:focus-visible {
    outline-offset: -3px;
  }

  button[aria-selected="true"] {
    background: var(--surface-2);
    color: var(--text-primary);
    font-weight: 650;
  }

  small {
    display: block;
    color: var(--text-muted);
    font-size: var(--text-xs);
    font-weight: 500;
  }
</style>
