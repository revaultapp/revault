<script lang="ts">
  import Card from "#lib/ui/Card.svelte";

  let { title, text, path }: { title: string; text: string; path?: string } = $props();
</script>

<!-- A card that only tells something, with room to say it, and the name of a file if there is one. -->
<Card {title} grow>
  <p class="told">{text}</p>
  {#if path}<p class="path well">{path}</p>{/if}
</Card>

<style>
  .told {
    margin-top: -4px;
    color: var(--text-secondary);
    font-size: var(--text-xl);
    line-height: 1.3;
    letter-spacing: -0.015em;
    text-wrap: pretty;
  }

  .path {
    display: flex;
    align-items: center;
    min-height: 44px;
    margin: auto -14px -14px;
    padding: 6px 14px;
    font-weight: 600;
    overflow-wrap: anywhere;
  }
</style>
