<script lang="ts">
  import type { Snippet } from "svelte";
  import type { HTMLButtonAttributes } from "svelte/elements";

  interface Props extends HTMLButtonAttributes {
    /** primary: the one main action; ghost: any other; quiet: words only, for a row or a header. */
    variant?: "primary" | "ghost" | "quiet";
    /** 32, 36 or 44 px high. The green panel makes its buttons lg by itself. */
    size?: "sm" | "md" | "lg";
    loading?: boolean;
    alignSelf?: string;
    /** Native element ref, for callers that need to manage focus. */
    el?: HTMLButtonElement;
    children: Snippet;
  }

  let {
    variant = "primary",
    size = "md",
    loading = false,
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
      loading ? "btn-loading" : "",
      extraClass ?? "",
    ]
      .filter(Boolean)
      .join(" "),
  );

  let style = $derived(
    [alignSelf ? `align-self: ${alignSelf}` : "", restStyle ?? ""].filter(Boolean).join("; "),
  );
</script>

<button
  bind:this={el}
  class={buttonClass}
  {style}
  {...rest}
  disabled={loading || rest.disabled}
  aria-busy={loading || undefined}
>
  {@render children()}
</button>

<style>
  .btn-primary,
  .btn-ghost,
  .btn-quiet {
    position: relative;
    display: inline-flex;
    flex-shrink: 0;
    align-items: center;
    justify-content: center;
    gap: 8px;
    min-height: 36px;
    padding: 6px 16px;
    border-radius: 22px;
    font-size: var(--text-base);
    font-weight: 600;
    /* One line, unless its place is narrower than the label: German and French ones are long. */
    line-height: 1.25;
  }

  /* 44 px to press, whatever the height it shows. */
  .btn-primary::after,
  .btn-ghost::after,
  .btn-quiet::after {
    content: "";
    position: absolute;
    inset: -4px;
  }

  .btn-primary {
    background: var(--primary-bg);
    color: var(--text-on-accent);
  }

  .btn-primary:hover {
    background: var(--primary-hover);
  }

  .btn-ghost {
    background: var(--lift);
    box-shadow: var(--lift-shadow);
    color: var(--text-primary);
  }

  .btn-ghost:hover {
    background: linear-gradient(var(--surface-2) 0 0), var(--lift);
  }

  .btn-quiet {
    padding-inline: 10px;
    color: var(--text-muted);
    font-weight: 500;
  }

  .btn-quiet:hover {
    background: var(--surface-2);
    color: var(--text-primary);
  }

  /* On the green panel only the main button stands out. */
  :global(.glass.lit) .btn-ghost {
    background: var(--surface-2);
    box-shadow: none;
  }

  :global(.glass.lit) .btn-ghost:hover {
    background: linear-gradient(var(--surface-2) 0 0), var(--surface-2);
  }

  /* On an opaque sheet there is no glass to lift it from. */
  :global(:is(dialog, .notice.error)) .btn-ghost {
    background: var(--surface-2);
    box-shadow: none;
  }

  :global(:is(dialog, .notice.error)) .btn-ghost:hover {
    background: linear-gradient(var(--surface-2) 0 0), var(--surface-2);
  }

  .btn-sm {
    min-height: 32px;
    padding-inline: 12px;
  }

  .btn-lg {
    min-height: 44px;
  }

  /* aria-disabled: off for now, but it keeps the focus. */
  .btn-primary:is(:disabled, [aria-disabled="true"]),
  .btn-ghost:is(:disabled, [aria-disabled="true"]),
  .btn-quiet:is(:disabled, [aria-disabled="true"]),
  :global(:is(.glass.lit, dialog, .notice.error)) .btn-ghost:is(:disabled, [aria-disabled="true"]) {
    background: none;
    box-shadow: inset 0 0 0 1px var(--border);
    color: var(--text-muted);
    cursor: default;
  }

  :global(.glass.lit) .btn-primary:is(:disabled, [aria-disabled="true"]) {
    background: var(--surface-2);
    box-shadow: none;
    color: var(--text-primary);
  }

  .btn-loading {
    animation: breathe 1.6s ease-in-out infinite alternate;
    cursor: wait;
  }
</style>
