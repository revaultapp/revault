<script lang="ts">
  let { checked = $bindable(false), label }: { checked?: boolean; label: string } = $props();
</script>

<button
  class="toggle"
  class:on={checked}
  onclick={() => (checked = !checked)}
  role="switch"
  aria-checked={checked}
  aria-label={label}
  type="button"
>
  <span class="knob"></span>
</button>

<style>
  .toggle {
    width: 44px;
    height: 24px;
    border-radius: 12px;
    background: var(--toggle-off);
    position: relative;
    transition: background var(--duration-normal) var(--ease-out);
    flex-shrink: 0;
  }

  .toggle.on {
    background: var(--accent);
  }

  .knob {
    position: absolute;
    top: 2px;
    left: 2px;
    width: 20px;
    height: 20px;
    border-radius: 10px;
    background: var(--knob-fill);
    box-shadow: 0 1px 3px rgba(0, 0, 0, 0.2);
    transition: transform var(--duration-normal) var(--ease-out);
  }

  .toggle.on .knob {
    transform: translateX(20px);
  }
</style>
