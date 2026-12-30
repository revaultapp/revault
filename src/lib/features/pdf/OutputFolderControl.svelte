<script lang="ts">
  import Button from "#lib/ui/Button.svelte";
  import { browseOutputDir } from "#lib/ipc/index.ts";
  import { t } from "#lib/shared/locale.svelte.ts";
  import { baseName } from "./modes.ts";
  import { outputDir, resolvedOutputDir } from "./pdf.ts";

  const id = $props.id();

  async function choose() {
    const dir = await browseOutputDir();
    if (dir) outputDir.set(dir);
  }
</script>

<!-- The foot of a card with files: where the results go. -->
<span id="{id}-label">{t("common.outputLabel")}</span>
<Button
  variant="ghost"
  id="{id}-folder"
  aria-labelledby="{id}-label {id}-folder"
  title={$resolvedOutputDir ?? undefined}
  onclick={choose}
>
  {$resolvedOutputDir ? baseName($resolvedOutputDir) : t("pdf.sameFolder")}
</Button>
