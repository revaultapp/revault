<script lang="ts">
  import type { Snippet } from "svelte";
  import type { HTMLButtonAttributes } from "svelte/elements";
  import { scale } from "svelte/transition";
  import { cubicOut } from "svelte/easing";
  import { prefersReducedMotion } from "svelte/motion";
  import { Check } from "@lucide/svelte";

  interface Props extends HTMLButtonAttributes {
    variant?: "primary" | "ghost";
    size?: "sm" | "md";
    danger?: boolean;
    loading?: boolean;
    success?: boolean;
    alignSelf?: string;
    /** Native element ref, for callers that need to manage focus. */
    el?: HTMLButtonElement;
    children: Snippet;
  }

  let {
    variant = "primary",
    size = "md",
    danger = false,
    loading = false,
    success = false,
    alignSelf,
    el = $bindable(),
    children,
    style: restStyle,
    class: extraClass,
    ...rest
  }: Props = $props();

  let buttonClass = $derived(
    [
      "btn-" + variant,
      size === "sm" ? "btn-sm" : "",
      danger ? "btn-danger" : "",
      loading ? "btn-loading" : "",
      success ? "btn-success" : "",
      extraClass ?? "",
    ]
      .filter(Boolean)
      .join(" "),
  );

  let style = $derived(
    [alignSelf ? `align-self: ${alignSelf}` : "", restStyle ?? ""].filter(Boolean).join("; "),
  );
</script>

<button bind:this={el} class={buttonClass} {style} {...rest} disabled={loading || rest.disabled}>
  {#if loading}
    <span class="btn-icon" aria-hidden="true">
      <span class="spinner"></span>
    </span>
  {:else if success}
    <span
      class="btn-icon"
      in:scale={{ duration: prefersReducedMotion.current ? 0 : 280, start: 0.5, easing: cubicOut }}
      aria-hidden="true"
    >
      <Check size={14} strokeWidth={2.5} />
    </span>
  {/if}
  {@render children()}
</button>

<style>
  .btn-primary {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    gap: 6px;
    padding: 10px 28px;
    border-radius: var(--radius-sm);
    background: var(--accent);
    color: var(--text-on-accent);
    font-size: 14px;
    font-weight: 700;
    border: none;
    /* A machined key: lit top edge, shaded bottom edge. Flat colour, no gradient. */
    box-shadow: var(--shadow-key);
    cursor: pointer;
    transition:
      opacity var(--duration-normal) var(--ease-out),
      transform var(--duration-fast) var(--ease-out);
    white-space: nowrap;
  }

  .btn-primary:hover {
    opacity: 0.9;
    transform: translateY(-1px);
  }

  .btn-primary:active {
    transform: translateY(0) scale(0.98);
  }

  .btn-primary:disabled {
    opacity: 0.5;
    cursor: not-allowed;
    transform: none;
  }

  .btn-primary:focus-visible {
    /* --accent-text, not --accent: raw accent is ~1.9:1 against light
       surfaces (fails the 3:1 focus-indicator floor); --accent-text aliases
       --accent in dark mode, so dark is pixel-identical. */
    outline: 2px solid var(--accent-text);
    outline-offset: 2px;
  }

  .btn-danger {
    background: var(--danger);
  }

  .btn-danger:hover {
    background: var(--danger-hover);
  }

  .btn-ghost {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    padding: 6px 14px;
    border-radius: var(--radius-sm);
    font-size: 13px;
    font-weight: 500;
    color: var(--text-secondary);
    border: 1px solid var(--border);
    background: none;
    cursor: pointer;
    transition:
      background var(--duration-normal) var(--ease-out),
      transform var(--duration-fast) var(--ease-out);
    white-space: nowrap;
  }

  .btn-ghost:hover {
    background: var(--navy-bg);
  }

  .btn-ghost:active {
    transform: scale(0.98);
  }

  .btn-ghost:disabled {
    opacity: 0.5;
    cursor: not-allowed;
  }

  .btn-ghost:focus-visible {
    outline: 2px solid var(--accent-text);
    outline-offset: 2px;
  }

  .btn-sm {
    padding: 6px 16px;
    font-size: 13px;
  }

  .btn-primary.btn-loading {
    opacity: 0.75;
    cursor: wait;
  }

  .btn-primary.btn-success {
    background: var(--accent-hover);
  }

  .btn-icon {
    display: inline-flex;
    align-items: center;
    flex-shrink: 0;
  }

  .spinner {
    display: block;
    width: 14px;
    height: 14px;
    /* currentColor = --text-on-accent on primary; white was ~1.9:1 on the accent fill. */
    border: 2px solid color-mix(in srgb, currentColor 30%, transparent);
    border-top-color: currentColor;
    border-radius: 50%;
    animation: btn-spin 600ms linear infinite;
  }

  @keyframes btn-spin {
    to {
      transform: rotate(360deg);
    }
  }

  @media (prefers-reduced-motion: reduce) {
    .spinner {
      animation: none;
    }
  }
</style>
