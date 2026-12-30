<script lang="ts">
  import Button from "#lib/ui/Button.svelte";
  import FileList from "#lib/ui/FileList.svelte";
  import FileRow from "#lib/ui/FileRow.svelte";
  import { t } from "#lib/shared/locale.svelte.ts";
  import { baseName } from "./modes.ts";
  import { revealPdfOutput } from "./pdf.ts";

  let {
    title,
    from,
    paths,
    thumbs = {},
  }: {
    title: string;
    /** The file they come out of. */
    from: string;
    paths: string[];
    thumbs?: Record<string, string>;
  } = $props();
</script>

<!-- What a job wrote, when it is more than one file. -->
<FileList {title}>
  {#snippet sub()}{t("pdf.fromFile", { name: from })}{/snippet}
  {#each paths as path (path)}
    <FileRow name={baseName(path)} thumbnail={thumbs[path]}>
      {#snippet actions()}
        <Button
          variant="quiet"
          aria-label={t("pdf.revealNamedAriaLabel", { name: baseName(path) })}
          onclick={() => revealPdfOutput(path)}
        >
          {t("pdf.show")}
        </Button>
      {/snippet}
    </FileRow>
  {/each}
</FileList>
