<script lang="ts">
  import { FolderOpen } from "@lucide/svelte";
  import { browseOutputDir } from "#lib/ipc/index.ts";
  import { outputDir, resolvedOutputDir } from "./pdf.ts";
  import { t } from "#lib/shared/locale.svelte.ts";

  async function handleBrowseOutputDir() {
    const dir = await browseOutputDir();
    if (dir) outputDir.set(dir);
  }
</script>

<div class="control-group">
  <span class="label">{t("common.outputLabel")}</span>
  <button class="btn-ghost output-btn" onclick={handleBrowseOutputDir}>
    <FolderOpen size={14} />
    {$resolvedOutputDir?.split(/[\\/]/).pop() ?? t("common.sameAsInput")}
  </button>
</div>

<style>
  .btn-ghost {
    display: flex;
    align-items: center;
    gap: 6px;
    padding: 6px 14px;
    border-radius: var(--radius-sm);
    font-size: 13px;
    color: var(--text-secondary);
    border: 1px solid var(--border);
    background: none;
    cursor: pointer;
    transition: background var(--duration-normal) var(--ease-out);
  }

  .btn-ghost:hover {
    background: var(--navy-bg);
  }

  .control-group {
    display: flex;
    flex-direction: column;
    gap: 4px;
  }

  .label {
    font-size: 11px;
    font-weight: 500;
    color: var(--text-muted);
  }

  .output-btn {
    display: flex;
    align-items: center;
    gap: 6px;
    max-width: 200px;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    padding: 5px 12px;
    font-size: 12px;
  }

  @media (prefers-reduced-motion: reduce) {
    .btn-ghost {
      transition: none;
    }
  }
</style>
