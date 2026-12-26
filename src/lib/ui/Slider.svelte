<script lang="ts">
  import type { HTMLInputAttributes } from "svelte/elements";

  let {
    label,
    value = $bindable(),
    min,
    max,
    unit = "",
    ...rest
  }: Omit<HTMLInputAttributes, "value" | "min" | "max"> & {
    label: string;
    value: number;
    min: number;
    max: number;
    /** Written after the value (" %"). */
    unit?: string;
  } = $props();
</script>

<div class="slider">
  <input
    type="range"
    {min}
    {max}
    bind:value
    aria-label={label}
    aria-valuetext="{value}{unit}"
    style:--at="{((value - min) / (max - min)) * 100}%"
    {...rest}
  />
  <b>{value}{unit}</b>
</div>

<style>
  .slider {
    display: flex;
    flex: 1;
    align-items: center;
    gap: 14px;
    min-width: 0;
  }

  input {
    flex: 1;
    min-width: 0;
    height: 28px;
    border-radius: 14px;
    background: none;
    -webkit-appearance: none;
    appearance: none;
    cursor: pointer;
  }

  /* WebKit and Chromium are the only engines the app runs on. */
  input::-webkit-slider-runnable-track {
    height: 12px;
    border-radius: 6px;
    background: linear-gradient(90deg, #0a7f4b var(--at), transparent 0), var(--well);
    box-shadow:
      var(--well-shadow),
      inset 0 0 0 1px var(--ring);
  }

  input::-webkit-slider-thumb {
    width: 26px;
    height: 26px;
    margin-top: -7px;
    border-radius: 50%;
    background: #fff;
    box-shadow:
      0 0 0 1px var(--ring),
      0 2px 6px rgba(11, 21, 18, 0.3);
    -webkit-appearance: none;
    appearance: none;
  }

  b {
    min-width: 1.6em;
    font-weight: 650;
    font-variant-numeric: tabular-nums;
    text-align: right;
  }
</style>
