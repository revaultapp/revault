<script module lang="ts">
  import { t } from "#lib/shared/locale.svelte.ts";
  import { formatCount } from "#lib/shared/utils.ts";

  export function unopenedText(paths: string[]): string {
    const [first, ...more] = paths.map((p) => p.split(/[\\/]/).pop() ?? p);
    if (!first) return "";
    return more.length > 0
      ? t("home.unopenedMore", { name: first, count: formatCount(more.length) })
      : t("home.unopened", { name: first });
  }
</script>

<script lang="ts">
  import Button from "#lib/ui/Button.svelte";
  import Notice from "#lib/ui/Notice.svelte";
  import { getLocale } from "#lib/shared/locale.svelte.ts";
  import { clearDropNews, dropNews } from "#lib/shared/nav.ts";

  const list = (items: string[]) =>
    new Intl.ListFormat(getLocale(), { type: "conjunction" }).format(items);

  let waiting = $derived.by(() => {
    const [video, pdf] = [$dropNews.video.length, $dropNews.pdf.length];
    if (video + pdf === 0) return "";
    const files = [
      video && `${formatCount(video)} ${t(video === 1 ? "home.videosOne" : "home.videosOther")}`,
      pdf && `${formatCount(pdf)} ${t(pdf === 1 ? "home.pdfsOne" : "home.pdfsOther")}`,
    ].filter((f) => f !== 0);
    const pages = [video && t("sidebar.navVideo"), pdf && t("sidebar.navPdf")].filter(
      (p) => p !== 0,
    );
    return t(video + pdf === 1 ? "home.waitingOne" : "home.waitingOther", {
      files: list(files),
      pages: list(pages),
    });
  });
  let unopened = $derived(
    $dropNews.unopened.length > 0
      ? `${unopenedText($dropNews.unopened)} ${t("home.opensOnly")}`
      : "",
  );
</script>

<!-- After a drop on Home: what waits in another page, and what was left alone. -->
{#if waiting || unopened}
  <Notice error={!waiting}>
    {[waiting, unopened].filter(Boolean).join(" ")}
    {#snippet action()}
      <Button variant="ghost" onclick={clearDropNews}>{t("home.gotIt")}</Button>
    {/snippet}
  </Notice>
{/if}
