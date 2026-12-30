<script lang="ts">
  import { fly, fade } from "svelte/transition";
  import { cubicOut } from "svelte/easing";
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
      {message}
    </div>
  {/if}
</div>

<style>
  .privacy-chip {
    position: fixed;
    bottom: 28px;
    left: calc(50% + 118px);
    z-index: 100;
    padding: 10px 18px;
    border-radius: 20px;
    background: var(--primary-bg);
    box-shadow: 0 16px 40px -14px rgba(0, 0, 0, 0.6);
    color: var(--text-on-accent);
    font-weight: 600;
    white-space: nowrap;
    pointer-events: none;
    transform: translateX(-50%);
  }
</style>
