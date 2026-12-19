<script lang="ts" module>
  /** "19.76 GB" → digits and separators for the cells, plus the unit. */
  export function splitAmount(value: string): { chars: string[]; unit: string } {
    const m = value.trim().match(/^([\d.,\s\u00a0\u202f]*\d)\s*(.*)$/);
    if (!m) return { chars: [], unit: value };
    return { chars: [...m[1].replace(/[\s\u00a0\u202f]/g, "")], unit: m[2] };
  }
</script>

<script lang="ts">
  let { value, large = false }: { value: string; large?: boolean } = $props();

  let parts = $derived(splitAmount(value));
</script>

<!-- The cells are decoration; screen readers get the plain amount. -->
<span class="odometer" class:large>
  <span class="visually-hidden">{value}</span>
  <span class="cells" aria-hidden="true">
    {#each parts.chars as ch, i (i)}
      {#if /\d/.test(ch)}
        <span class="cell">{ch}</span>
      {:else}
        <span class="sep">{ch}</span>
      {/if}
    {/each}
    {#if parts.unit}<span class="unit">{parts.unit}</span>{/if}
  </span>
</span>

<style>
  .odometer {
    display: inline-flex;
  }

  .cells {
    display: flex;
    align-items: flex-end;
    gap: 4px;
  }

  /* A split-flap cell: the upper half a shade lighter than the lower. */
  .cell {
    display: grid;
    place-items: center;
    width: 20px;
    height: 28px;
    border-radius: 4px;
    background: linear-gradient(180deg, var(--chrome-bg) 0 50%, var(--chrome-deep) 50% 100%);
    box-shadow:
      inset 0 0 0 1px var(--chrome-border),
      0 1px 0 rgba(255, 255, 255, 0.04);
    color: var(--chrome-text-primary);
    font-family: var(--font-mono);
    font-size: 16px;
    font-weight: 700;
    font-variant-numeric: tabular-nums;
  }

  .sep {
    width: 4px;
    color: var(--chrome-text-muted);
    font-family: var(--font-mono);
    font-size: 16px;
    font-weight: 700;
    text-align: center;
  }

  .unit {
    margin-left: 4px;
    padding-bottom: 4px;
    color: var(--accent);
    font-family: var(--font-mono);
    font-size: 12px;
    font-weight: 700;
  }

  .large .cell {
    width: 28px;
    height: 40px;
    font-size: 22px;
  }

  .large .sep {
    width: 8px;
    font-size: 22px;
  }

  .large .unit {
    padding-bottom: 6px;
    font-size: 14px;
  }

  .visually-hidden {
    position: absolute;
    width: 1px;
    height: 1px;
    padding: 0;
    margin: -1px;
    overflow: hidden;
    clip: rect(0, 0, 0, 0);
    white-space: nowrap;
    border: 0;
  }
</style>
