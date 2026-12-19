<script lang="ts">
  import type { Snippet } from "svelte";
  import type { HTMLButtonAttributes } from "svelte/elements";
  import { scale } from "svelte/transition";
  import { cubicOut } from "svelte/easing";
  import { prefersReducedMotion } from "svelte/motion";
  import { Check } from "@lucide/svelte";

  interface Props extends HTMLButtonAttributes {
    variant?: "primary" | "ghost";
    size?: "sm" | "md" | "lg";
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
      size === "md" ? "" : "btn-" + size,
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
  .btn-primary,
  .btn-ghost {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    gap: 8px;
    min-height: 40px;
    padding: 0 20px;
    border-radius: var(--radius-md);
    font-size: 14px;
    font-weight: 650;
    white-space: nowrap;
    cursor: pointer;
    transition:
      transform var(--duration-fast) var(--ease-out),
      background-color var(--duration-normal) var(--ease-out),
      box-shadow var(--duration-normal) var(--ease-out),
      opacity var(--duration-normal) var(--ease-out);
  }

  /* The lit action: brand green with dark ink and a small halo of its own light. Flat, no gradient. */
  .btn-primary {
    background: var(--primary-bg);
    color: var(--text-on-accent);
    text-shadow: 0 1px 0 rgba(255, 255, 255, 0.3);
    box-shadow: var(--primary-shadow);
  }

  .btn-primary:hover {
    background: var(--primary-hover);
    transform: translateY(-1px);
  }

  .btn-ghost {
    border: 1px solid var(--border-strong);
    background: var(--bg-card);
    color: var(--text-primary);
  }

  .btn-ghost:hover {
    background: var(--surface-2);
    transform: translateY(-1px);
  }

  .btn-primary:active,
  .btn-ghost:active {
    transform: translateY(0) scale(0.98);
  }

  .btn-primary:disabled,
  .btn-ghost:disabled {
    opacity: 0.5;
    cursor: not-allowed;
    transform: none;
  }

  .btn-danger {
    /* Dark ink: white on --danger is only 3.2:1. */
    background: var(--danger);
    text-shadow: none;
    box-shadow: var(--shadow-sm);
  }

  .btn-danger:hover {
    background: var(--danger-hover);
  }

  .btn-sm {
    min-height: 36px;
    padding: 0 12px;
    font-size: 13px;
    font-weight: 600;
  }

  .btn-lg {
    min-height: 48px;
    padding: 0 24px;
    font-size: 15px;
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
