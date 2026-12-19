<script lang="ts">
  import { fly, fade } from "svelte/transition";
  import { cubicOut } from "svelte/easing";
  import { Shield } from "@lucide/svelte";
  import { prefersReducedMotion } from "svelte/motion";

  interface Props {
    message: string;
    visible: boolean;
  }

  let { message, visible }: Props = $props();

  let dur = $derived(prefersReducedMotion.current ? 0 : 350);
  let durOut = $derived(prefersReducedMotion.current ? 0 : 250);
</script>

<!-- The live region stays mounted; only its content toggles, so AT announces it. -->
<div role="status" aria-live="polite">
  {#if visible}
    <div
      class="privacy-chip"
      in:fly={{ y: 10, duration: dur, easing: cubicOut }}
      out:fade={{ duration: durOut }}
    >
      <Shield size={14} strokeWidth={2} />
      <span>{message}</span>
    </div>
  {/if}
</div>

<style>
  .privacy-chip {
    position: fixed;
    bottom: 24px;
    left: 50%;
    transform: translateX(-50%);
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 8px 16px;
    border-radius: 20px;
    background: var(--bg-solid);
    border: 1px solid color-mix(in oklch, var(--accent) 25%, transparent);
    box-shadow:
      0 4px 20px rgba(0, 0, 0, 0.2),
      0 0 0 1px color-mix(in oklch, var(--accent) 10%, transparent);
    color: var(--accent-text);
    font-size: 13px;
    font-weight: 600;
    pointer-events: none;
    z-index: 100;
    white-space: nowrap;
  }
</style>
