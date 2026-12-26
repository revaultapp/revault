<script lang="ts">
  import { t } from "#lib/shared/locale.svelte.ts";
  import FileCard from "./FileCard.svelte";
  import PageGrid from "./PageGrid.svelte";
  import { PdfPages } from "./pages.svelte.ts";

  let {
    title,
    path,
    count = 0,
  }: {
    title: string;
    path: string;
    /** How many pages the job said it wrote, while the file itself is not read. */
    count?: number;
  } = $props();

  const pages = new PdfPages(() => path);
</script>

<!-- The PDF a job wrote, read back from the disk. -->
<FileCard {title} sub={t("pdf.newPdfSub")}>
  <PageGrid pages={pages.count || count} thumbs={pages.thumbs} />
</FileCard>
