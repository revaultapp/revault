<script module lang="ts">
  import { t } from "#lib/shared/locale.svelte.ts";

  function plural(key: "notDownloaded" | "skippedLibraries", count: number): string {
    if (!count) return "";
    return t(`cloud.${key}${count === 1 ? "One" : "Other"}`, { count });
  }

  /** Why a folder scan left things out: online-only items and other apps' photo libraries. */
  export function skipNote(notDownloaded: number, skippedLibraries: number): string {
    return [plural("notDownloaded", notDownloaded), plural("skippedLibraries", skippedLibraries)]
      .filter(Boolean)
      .join(" · ");
  }
</script>

<script lang="ts">
  import { cloudFolders } from "#lib/ipc/index.ts";
  import Button from "./Button.svelte";

  // Folders the official Drive/Dropbox/OneDrive/iCloud apps already sync to disk:
  // one button each, scanned locally like any other folder.
  let { onpick }: { onpick: (path: string) => unknown } = $props();

  let pending = $state<string | null>(null);

  async function pick(path: string) {
    if (pending !== null) return;
    pending = path;
    try {
      await onpick(path);
    } finally {
      pending = null;
    }
  }
</script>

{#await cloudFolders() then folders}
  {#if folders.length > 0}
    <div class="cloud-folders" role="group" aria-label={t("cloud.caption")}>
      <span class="caption" aria-hidden="true">{t("cloud.caption")}</span>
      {#each folders as folder (folder.path)}
        {@const opening = pending === folder.path}
        <Button
          variant="ghost"
          title={folder.path}
          aria-label={opening ? undefined : t("cloud.scanAriaLabel", { name: folder.label })}
          aria-disabled={pending !== null || undefined}
          loading={opening}
          onclick={() => pick(folder.path)}
        >
          {opening ? t("cloud.opening", { name: folder.label }) : folder.label}
        </Button>
      {/each}
    </div>
  {/if}
{/await}

<style>
  .cloud-folders {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 8px;
  }

  .caption {
    width: 100%;
    margin-bottom: 4px;
    font-weight: 600;
  }
</style>
