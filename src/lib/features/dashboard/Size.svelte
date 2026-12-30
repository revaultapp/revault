<script lang="ts">
  import { formatBytes } from "#lib/shared/utils.ts";
  import { getLocale } from "#lib/shared/locale.svelte.ts";

  let { bytes }: { bytes: number } = $props();
  let [figure, unit] = $derived(formatBytes(bytes, getLocale(), 1).split(" "));
</script>

<!-- "48.2 GB", the unit quieter than the figure. -->
{figure}<small>&nbsp;{unit}</small>

<style>
  small {
    color: var(--unit, var(--text-muted));
    font-size: var(--unit-size, 0.46em);
    font-weight: 600;
    letter-spacing: -0.02em;
  }
</style>
