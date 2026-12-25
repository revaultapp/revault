<script lang="ts">
  import { onMount } from "svelte";
  import { getCurrentWebviewWindow, isTauri, open } from "#lib/ipc/index.ts";
  import Button from "#lib/ui/Button.svelte";
  import { animatedNumber } from "#lib/ui/motion.ts";
  import { isScanning } from "#lib/features/duplicates/dedupe.ts";
  import { history, protectedTotal } from "#lib/shared/history.ts";
  import { activePage, routeOpen } from "#lib/shared/nav.ts";
  import { savedUpTo, savings } from "#lib/shared/savings.ts";
  import { IMAGE_EXTENSIONS, VIDEO_EXTENSIONS } from "#lib/shared/types.ts";
  import { formatBytes, formatCount } from "#lib/shared/utils.ts";
  import { t, getLocale } from "#lib/shared/locale.svelte.ts";
  import BeforeAfter from "./BeforeAfter.svelte";
  import DropNote from "./DropNote.svelte";
  import DropView from "./DropView.svelte";
  import FolderScan from "./FolderScan.svelte";
  import MonthSteps from "./MonthSteps.svelte";
  import SavedByType from "./SavedByType.svelte";
  import Size from "./Size.svelte";
  import { shareOut, sortFiles } from "./drop.ts";

  const savedTween = animatedNumber(0);
  $effect(() => {
    savedTween.set($savings.totalSavedBytes);
  });

  const say = (date: Date, options: Intl.DateTimeFormatOptions) =>
    new Intl.DateTimeFormat(getLocale(), options).format(date);

  // First run: what can be done, instead of a wall of zeros.
  let hasData = $derived($savings.totalSavedBytes > 0);

  let thisMonth = $derived($savedUpTo[11]);
  let monthNote = $derived.by(() => {
    const [last, { total, date }] = [$savedUpTo[10], thisMonth];
    const usedBefore = Object.keys($history.months).some((key) => key < thisMonth.key);
    if (total > 0 && last.upTo === 0 && !usedBefore) return t("home.firstMonth");
    const year = $savedUpTo.slice(11 - date.getMonth(), 11).map((m) => m.total);
    const best = Math.max(0, ...year);
    if (best > 0 && total >= best) return t("home.bestMonth");
    if (last.total === 0) return "";
    return t("home.inMonth", {
      month: say(last.date, { month: "long" }),
      size: formatBytes(last.total, getLocale(), 1),
    });
  });

  let copies = $derived($history.duplicates);
  let copiesNote = $derived.by(() => {
    if (!copies) return "";
    const date = new Date(copies.ts);
    if (copies.copies === 0) {
      return t("home.noneLeft", { date: say(date, { day: "numeric", month: "long" }) });
    }
    if (copies.old) {
      return t(copies.mode === "similar" ? "home.similarOld" : "home.copiesOld", {
        date: say(date, { day: "numeric", month: "short" }),
      });
    }
    return t(copies.mode === "similar" ? "home.copiesSimilar" : "home.copiesLeft");
  });

  // Files over the window: sorted, so the person sees where each one will go before letting go.
  let over = $state<ReturnType<typeof sortFiles> | null>(null);

  onMount(() => {
    // `pnpm dev` in a browser has no window to listen to, and Home is the first page.
    if (!isTauri()) return;
    const unlisten = getCurrentWebviewWindow().onDragDropEvent(({ payload }) => {
      if (payload.type === "enter") {
        over = sortFiles(payload.paths);
      } else if (payload.type === "drop") {
        over = null;
        shareOut(payload.paths);
      } else if (payload.type === "leave") {
        over = null;
      }
    });
    // Unlisten via the promise so a listener registered after unmount is still removed.
    return () => {
      unlisten.then((stop) => stop());
    };
  });

  async function chooseFiles() {
    const extensions = [...IMAGE_EXTENSIONS, ...VIDEO_EXTENSIONS, "pdf"];
    const paths = await open({
      multiple: true,
      filters: [{ name: t("home.pickerName"), extensions }],
    });
    if (paths) shareOut(paths);
  }

  async function choosePhotos() {
    // The ones the Privacy page takes.
    const extensions = ["jpg", "jpeg", "png", "webp", "heic", "heif"];
    const files = await open({
      multiple: true,
      filters: [{ name: t("home.kindPhotos"), extensions }],
    });
    if (files) routeOpen({ action: "privacy", files, folders: [] });
  }

  async function searchFolder() {
    // Duplicates runs one search at a time and would leave the new folder out: show that one.
    if ($isScanning) return activePage.set("duplicates");
    const folder = await open({ directory: true });
    if (folder) routeOpen({ action: "dedupe", files: [], folders: [folder] });
  }
</script>

<div class="home">
  <div class="note"><DropNote /></div>
  {#if over && over.photos.length + over.videos.length + over.pdfs.length > 0}
    <DropView files={over} />
  {:else}
    <div class="cards">
      <section class="glass card drop" aria-labelledby="drop-title">
        <div class="well">
          <div>
            <h2 id="drop-title">{t("home.dropTitle")}</h2>
            {#if !hasData}<p class="mute">{t("home.dropHint")}</p>{/if}
          </div>
          <Button onclick={chooseFiles}>{t("home.chooseFiles")}</Button>
        </div>
      </section>

      <section class="glass card copies" aria-labelledby="copies-title">
        <div>
          <h2 id="copies-title">{t("home.copiesTitle")}</h2>
          {#if copies && copies.copies > 0}
            <p class="figure"><Size bytes={copies.bytes} /></p>
          {:else}
            <p class="say">{t(copies ? "home.none" : "home.copiesSay")}</p>
          {/if}
          {#if copies}
            <p class="mute">
              {copiesNote}
              {#if copies.copies > 0}
                <span class="resting">
                  {t(copies.copies === 1 ? "home.copiesCountOne" : "home.copiesCountOther", {
                    count: formatCount(copies.copies),
                  })}
                </span>
              {/if}
            </p>
          {/if}
          {#if copies}
            <Button variant="ghost" onclick={() => activePage.set("duplicates")}>
              {t(copies.old || copies.copies === 0 ? "home.search" : "home.review")}
            </Button>
          {:else}
            <Button variant="ghost" onclick={searchFolder}>{t("home.chooseFolder")}</Button>
          {/if}
        </div>
        {#if copies && copies.copies > 0}
          <div class="burst" aria-hidden="true"><i></i><i></i><i></i><i></i><i></i></div>
        {/if}
      </section>

      <section class="glass lit card safe" aria-labelledby="safe-title">
        <h2 id="safe-title">{t("home.privacyTitle")}</h2>
        {#if $protectedTotal > 0}
          <p class="figure">{formatCount($protectedTotal)}</p>
          <p>{t($protectedTotal === 1 ? "home.cleanOne" : "home.cleanOther")}</p>
          <p class="promise">{t("home.privacyNote")}</p>
        {:else}
          <p class="say">{t("home.privacySay")}</p>
        {/if}
        <div class="tray">
          <p>{t("home.privacyAsk")}</p>
          <Button onclick={choosePhotos}>{t("dropZone.choosePhotos")}</Button>
        </div>
      </section>

      <section class="glass card total" aria-labelledby="total-title">
        {#if hasData}
          <h2 id="total-title">{t("home.savedLabel")}</h2>
          <p class="figure"><Size bytes={savedTween.current} /></p>
          <p class="mute">
            {t($savings.filesProcessed === 1 ? "home.savedLineOne" : "home.savedLineOther", {
              count: formatCount($savings.filesProcessed),
            })}
          </p>
          <div class="month">
            <p>{t("home.thisMonth")} <b><Size bytes={thisMonth.total} /></b></p>
            {#if monthNote}<p class="mute">{monthNote}</p>{/if}
          </div>
          <MonthSteps />
        {:else}
          <h2 id="total-title" class="welcome">{t("home.welcomeTitle")}</h2>
          <p class="mute">{t("home.welcomeSub")}</p>
          <div class="well scan"><FolderScan /></div>
        {/if}
      </section>

      <section class="glass card turn">
        {#if hasData}
          <BeforeAfter />
        {:else}
          <h2>{t("sidebar.navVideo")}</h2>
          <p class="mute">{t("home.videoDesc")}</p>
          <Button variant="ghost" onclick={() => activePage.set("video")}>
            {t("home.openVideo")}
          </Button>
        {/if}
      </section>

      <section class="glass card types">
        {#if hasData}
          <SavedByType />
        {:else}
          <h2>{t("sidebar.navPdf")}</h2>
          <p class="mute">{t("home.pdfDesc")}</p>
          <Button variant="ghost" onclick={() => activePage.set("pdf")}>{t("home.openPdf")}</Button>
        {/if}
      </section>
    </div>
  {/if}
</div>

<style>
  /* The materials only Home has: mint and clear sheets, the bricks and what they stand on. */
  .home {
    --pt: 22px;
    --px: 24px;
    --pb: 24px;
    /* Under words, the emerald shines less. */
    --gem-text:
      radial-gradient(90% 60% at 0 -20%, rgba(150, 255, 206, 0.2), rgba(150, 255, 206, 0) 60%),
      linear-gradient(168deg, #0a7f4b, #034d2e);
    --neon:
      radial-gradient(130% 100% at 8% -10%, rgba(255, 255, 255, 0.5), rgba(255, 255, 255, 0) 56%),
      linear-gradient(168deg, #3be79c, #10d07a);
    --neon-large: var(--neon);
    --neon-shadow:
      inset 0 0 0 1px rgba(255, 255, 255, 0.28), inset 0 1px 1px rgba(255, 255, 255, 0.9),
      0 12px 22px -14px rgba(8, 150, 88, 0.75);
    --pane: linear-gradient(
      150deg,
      rgba(255, 255, 255, 0.62),
      rgba(206, 246, 227, 0.4) 52%,
      rgba(224, 251, 238, 0.5)
    );
    --pane-shadow:
      inset 0 0 0 1px rgba(255, 255, 255, 0.66), inset 0 1px 1px #fff,
      0 0 0 0.5px rgba(6, 102, 58, 0.3), 0 14px 22px -16px rgba(5, 70, 42, 0.55);
    --brick: linear-gradient(180deg, #4fa47f, #398863);
    --trail: rgba(12, 150, 86, 0.24);
    --hatch: rgba(6, 102, 58, 0.17);
    display: flex;
    flex-direction: column;
    gap: 16px;
    height: 100%;
  }

  :global([data-theme="dark"]) .home {
    /* Large and at night, the bright green dazzles. */
    --neon-large:
      radial-gradient(130% 100% at 8% -10%, rgba(255, 255, 255, 0.28), rgba(255, 255, 255, 0) 56%),
      linear-gradient(168deg, #40c08c, #249c6c);
    --pane: linear-gradient(
      150deg,
      rgba(225, 255, 240, 0.2),
      rgba(225, 255, 240, 0.08) 55%,
      rgba(225, 255, 240, 0.13)
    );
    --pane-shadow:
      inset 0 0 0 1px rgba(225, 255, 240, 0.24), inset 0 1px 1px rgba(255, 255, 255, 0.4),
      0 14px 22px -14px rgba(0, 0, 0, 0.75);
    --brick: linear-gradient(180deg, #4f9675, #3a7759);
    --trail: rgba(16, 216, 122, 0.17);
    --hatch: rgba(150, 240, 196, 0.13);
  }

  .note:not(:has(*)) {
    display: none;
  }

  /* It always fits in the window, and each card adapts to its place. */
  .cards {
    display: grid;
    grid-template:
      minmax(0, 200fr) minmax(0, 222fr) minmax(0, 98fr) minmax(0, 220fr) / minmax(0, 316fr)
      repeat(2, minmax(0, 317fr));
    gap: 16px;
    flex: 1;
    min-height: 0;
  }

  .card {
    container: card / size;
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    min-width: 0;
    min-height: 0;
    padding: var(--pt) var(--px) var(--pb);
  }

  .card > :global(button) {
    margin-top: auto;
  }

  .copies {
    grid-area: 2 / 1;
  }

  .safe {
    grid-area: 3 / 1 / 5 / 2;
  }

  .total {
    grid-area: 1 / 2 / 4 / 4;
  }

  .turn {
    grid-area: 4 / 2;
    align-items: stretch;
  }

  .types {
    grid-area: 4 / 3;
    align-items: stretch;
  }

  .turn > :global(button),
  .types > :global(button) {
    align-self: flex-start;
  }

  h2 {
    font-size: var(--text-base);
    font-weight: 600;
  }

  .mute {
    color: var(--text-muted);
    text-wrap: pretty;
  }

  .figure {
    font-weight: 650;
    line-height: 1;
    letter-spacing: -0.035em;
    white-space: nowrap;
    font-variant-numeric: tabular-nums;
  }

  .say {
    margin: 0.3em 0 0.25em;
    font-size: var(--text-h1);
    font-weight: 650;
    line-height: 1.12;
    letter-spacing: -0.03em;
    text-wrap: balance;
  }

  .drop {
    align-items: stretch;
    grid-area: 1 / 1;
    padding: 10px;
  }

  .drop p {
    margin-top: 4px;
  }

  .drop .well {
    display: flex;
    flex: 1;
    flex-direction: column;
    align-items: flex-start;
    justify-content: space-between;
    gap: 8px;
    padding: calc(var(--pt) - 10px) calc(var(--px) - 10px) calc(var(--pb) - 10px);
  }

  .drop h2 {
    font-size: var(--text-2xl);
    font-weight: 650;
    line-height: 1.22;
    letter-spacing: -0.025em;
    text-wrap: balance;
  }

  .copies {
    flex-direction: row;
    justify-content: space-between;
    gap: 12px;
  }

  .copies > div:first-child {
    display: flex;
    flex: 1;
    flex-direction: column;
    align-items: flex-start;
    align-self: stretch;
    min-width: 0;
  }

  .copies h2 {
    white-space: nowrap;
  }

  .copies .figure {
    margin: 0.2em 0 0.1em -0.014em;
    font-size: clamp(38px, min(13.2cqw, 28cqh), 62px);
  }

  .copies div > :global(button) {
    margin-top: auto;
  }

  .resting {
    display: block;
    transition: opacity var(--duration-normal);
  }

  @media (hover: hover) {
    .copies:not(:hover, :focus-within) .resting {
      opacity: 0;
    }
  }

  /* A low card has room for what matters only. */
  @container card (max-height: 172px) {
    .drop p,
    .resting {
      display: none;
    }
  }

  /* The same photo, again and again: decoration. */
  .burst {
    --side: min(100cqh, (100cqw - max(134px, 40cqw)) / 1.4);
    display: flex;
    flex-shrink: 0;
    align-self: flex-end;
    height: var(--side);
  }

  .burst i {
    width: calc(var(--side) * 0.75);
    border-radius: calc(var(--side) * 0.1);
    background: var(--pane);
    box-shadow: var(--pane-shadow);
  }

  .burst i:first-child {
    background: var(--gem);
    box-shadow: var(--gem-shadow);
  }

  .burst i + i {
    margin-left: calc(var(--side) * -0.5875);
  }

  .burst i:nth-child(4) {
    opacity: 0.8;
  }

  .burst i:nth-child(5) {
    opacity: 0.5;
  }

  .safe .figure {
    margin: 0.12em 0 0.06em -0.03em;
    font-size: min(18cqw, 17cqh);
  }

  .promise {
    margin-top: 12px;
  }

  .tray {
    display: flex;
    align-items: center;
    align-self: stretch;
    justify-content: space-between;
    gap: 10px;
    margin: auto calc(10px - var(--px)) calc(10px - var(--pb));
    padding: 14px calc(var(--px) - 10px);
    border-radius: var(--radius-lg);
    background: var(--surface-2);
  }

  .total > .figure {
    margin: 0.11em 0 0.11em -0.022em;
    font-size: min(20cqw, 24cqh);
  }

  .month {
    --unit-size: 0.68em;
    position: absolute;
    top: var(--pt);
    right: var(--px);
    max-width: 12em;
    text-align: right;
  }

  .month b {
    display: block;
    font-size: var(--text-h1);
    font-weight: 650;
    line-height: 1.2;
    letter-spacing: -0.03em;
    font-variant-numeric: tabular-nums;
  }

  .welcome {
    max-width: 9.4em;
    margin: -0.04em 0 0.24em -0.03em;
    font-size: min(9.6cqw, 12cqh);
    font-weight: 650;
    line-height: 1.02;
    letter-spacing: -0.042em;
    text-wrap: balance;
  }

  .welcome + p {
    font-size: 17px;
  }

  .scan {
    align-self: stretch;
    margin: auto calc(10px - var(--px)) calc(10px - var(--pb));
    padding: 16px calc(var(--px) - 10px);
  }

  .turn > .mute,
  .types > .mute {
    margin-top: 4px;
  }

  @media (max-height: 728px) {
    .home {
      --pt: 18px;
      --px: 22px;
      --pb: 20px;
    }
  }

  @media (max-width: 1024px), (max-height: 648px) {
    .home {
      --pt: 16px;
      --px: 18px;
      --pb: 18px;
    }
  }

  /* A small window: two columns, and it scrolls. So no blur there. */
  @media (max-width: 1080px), (max-height: 700px) {
    .cards {
      grid-template: 430px 160px 200px 320px / repeat(2, minmax(0, 1fr));
      flex: none;
      padding-bottom: 16px;
    }

    .total {
      grid-area: 1 / 1 / 2 / 3;
    }

    .drop {
      grid-area: 2 / 1;
    }

    .copies {
      grid-area: 3 / 1;
    }

    .safe {
      grid-area: 4 / 1;
    }

    .turn {
      grid-area: 2 / 2 / 4 / 3;
    }

    .types {
      grid-area: 4 / 2;
    }

    .cards .glass:not(.lit) {
      background:
        var(--glass),
        var(--mist) fixed;
      -webkit-backdrop-filter: none;
      backdrop-filter: none;
    }

    .note {
      position: sticky;
      top: 0;
      z-index: 1;
    }
  }
</style>
