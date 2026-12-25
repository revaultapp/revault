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
    position: relative;
    flex-shrink: 0;
    width: 48px;
    height: 28px;
    border-radius: 14px;
    background: var(--well);
    box-shadow:
      var(--well-shadow),
      inset 0 0 0 1px var(--ring);
  }

  .toggle::after {
    content: "";
    position: absolute;
    inset: -8px;
  }

  .toggle.on {
    background: var(--gem);
    box-shadow:
      inset 0 0 0 1px var(--ring),
      var(--gem-shadow);
  }

  .knob {
    position: absolute;
    top: 3px;
    left: 3px;
    width: 22px;
    height: 22px;
    border-radius: 50%;
    background: #fff;
    box-shadow: 0 1px 3px rgba(11, 21, 18, 0.4);
    transition: transform var(--duration-normal) var(--ease-out);
  }

  .toggle.on .knob {
    transform: translateX(20px);
  }
</style>
