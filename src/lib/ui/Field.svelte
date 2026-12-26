<script lang="ts">
  import type { HTMLInputAttributes } from "svelte/elements";

  let {
    label,
    value = $bindable(),
    unit,
    error,
    ...rest
  }: HTMLInputAttributes & {
    label: string;
    /** What the number counts ("px"), inside the box. */
    unit?: string;
    /** Why it is not valid; empty when it is. */
    error?: string;
  } = $props();

  const id = $props.id();
</script>

<label class="field">
  <span class="label">{label}</span>
  <span class="box well" class:invalid={error}>
    <input
      bind:value
      aria-invalid={error ? "true" : undefined}
      aria-describedby={error ? id : undefined}
      {...rest}
    />
    {#if unit}<span class="unit">{unit}</span>{/if}
  </span>
  {#if error}<strong {id} role="alert">{error}</strong>{/if}
</label>

<style>
  .field {
    display: block;
    flex: 1;
    min-width: 0;
  }

  .label {
    display: block;
    margin: 0 0 5px 2px;
    color: var(--text-muted);
    font-size: var(--text-xs);
  }

  .box {
    display: flex;
    align-items: center;
    height: 44px;
    padding: 0 14px;
    border-radius: var(--radius-md);
    box-shadow:
      var(--well-shadow),
      inset 0 0 0 1px var(--ring);
  }

  .box:focus-within {
    outline: 3px solid var(--accent-text);
    outline-offset: 2px;
  }

  .box.invalid {
    box-shadow:
      var(--well-shadow),
      inset 0 0 0 2px var(--text-primary);
  }

  input {
    flex: 1;
    width: 100%;
    min-width: 0;
    border: 0;
    outline: 0;
    background: none;
    color: inherit;
    font: inherit;
    font-size: var(--text-lg);
    font-weight: 600;
    font-variant-numeric: tabular-nums;
    appearance: textfield;
  }

  input::-webkit-inner-spin-button {
    display: none;
  }

  .unit {
    color: var(--text-muted);
  }

  strong {
    display: block;
    margin: 6px 0 0 2px;
    font-size: var(--text-xs);
    font-weight: 650;
  }
</style>
