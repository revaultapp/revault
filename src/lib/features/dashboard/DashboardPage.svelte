<script lang="ts">
  import {
    HardDrive,
    Layers,
    Minimize2,
    Shield,
    Calendar,
    Share2,
    Download,
    Search,
    ChartColumn,
    Table2,
    FolderOpen,
  } from "@lucide/svelte";
  import KpiCard from "./KpiCard.svelte";
  import MonthlyBars from "./MonthlyBars.svelte";
  import CategoryLines from "./CategoryLines.svelte";
  import StorageDonut from "./StorageDonut.svelte";
  import Button from "#lib/ui/Button.svelte";
  import CloudFolders, { notDownloadedLabel } from "#lib/ui/CloudFolders.svelte";
  import { savings } from "#lib/shared/savings.ts";
  import { activePage } from "#lib/shared/nav.ts";
  import { formatBytes } from "#lib/shared/utils.ts";
  import { animatedNumber } from "#lib/ui/motion.ts";
  import { storage, breakdown } from "./storage.ts";
  import {
    history,
    monthlySeries,
    momDeltas,
    categoryShares,
    protectedTotal,
  } from "#lib/shared/history.ts";
  import { t, getLocale } from "#lib/shared/locale.svelte.ts";

  let avgCompression = $derived(
    $savings.totalOriginalBytes > 0
      ? Math.max(
          0,
          Math.round(
            (($savings.totalOriginalBytes - $savings.totalCompressedBytes) /
              $savings.totalOriginalBytes) *
              100,
          ),
        )
      : 0,
  );

  // Stat-card headline numbers count up toward their target instead of
  // snapping, mirroring CompressPage's estimate hero (reduced-motion guard
  // lives inside animatedNumber itself).
  const spaceSavedTween = animatedNumber(0);
  const avgCompressionTween = animatedNumber(0);
  const protectedTween = animatedNumber(0);
  const analyzedTween = animatedNumber(0);

  $effect(() => {
    spaceSavedTween.set($savings.totalSavedBytes);
    avgCompressionTween.set(avgCompression);
    protectedTween.set($protectedTotal);
    analyzedTween.set($history.lastScan?.total ?? 0);
  });

  function monthLabel(d: Date): string {
    return new Intl.DateTimeFormat(getLocale(), { month: "short" }).format(d);
  }

  function formatDashboardBytes(bytes: number): string {
    return formatBytes(bytes, getLocale());
  }

  function formatDashboardCount(count: number): string {
    return new Intl.NumberFormat(getLocale(), { maximumFractionDigits: 0 }).format(count);
  }

  function formatDashboardDeltaPercent(percent: number): string {
    return new Intl.NumberFormat(getLocale(), {
      style: "percent",
      maximumFractionDigits: 1,
    }).format(percent / 100);
  }

  function formatDashboardWholePercent(percent: number): string {
    return new Intl.NumberFormat(getLocale(), {
      style: "percent",
      maximumFractionDigits: 0,
    }).format(percent / 100);
  }

  const monthlyGrandTotal = $derived($monthlySeries.reduce((acc, m) => acc + m.total, 0));

  // Mirrors MonthlyBars'/CategoryLines' internal `allZero` (every month's
  // total, i.e. img+vid+pdf, is 0) — monthlySeries totals are always >= 0,
  // so a positive grand total implies at least one non-zero month in both.
  const hasHistoryData = $derived(monthlyGrandTotal > 0);

  // Corner toggle state for each chart card's chart<->table view.
  let monthlyTable = $state(false);
  let categoryTable = $state(false);
  let donutTable = $state(false);

  const categoryLinesShares = $derived(
    $categoryShares.map((share) => ({
      kind: share.kind,
      label:
        share.kind === "img"
          ? t("dashboard.catImages")
          : share.kind === "vid"
            ? t("dashboard.catVideo")
            : t("dashboard.catPdf"),
      sharePct: share.share,
      delta: share.delta,
    })),
  );

  function sharePctFor(kind: "img" | "vid" | "pdf"): string {
    return formatDashboardWholePercent($categoryShares.find((s) => s.kind === kind)?.share ?? 0);
  }

  const categoryAriaSummary = $derived(
    t("dashboard.chartCategoryAria", {
      img: sharePctFor("img"),
      vid: sharePctFor("vid"),
      pdf: sharePctFor("pdf"),
    }),
  );

  const donutData = $derived.by(() => {
    if ($storage.scanState === "done" && $storage.scanResult) {
      return $breakdown.map((g) => ({ label: g.extension, bytes: g.totalSize, count: g.count }));
    }
    const scan = $history.lastScan;
    if (scan) {
      return scan.types.map(([ext, bytes, count]) => ({ label: ext.toUpperCase(), bytes, count }));
    }
    return [];
  });

  const donutTotalBytes = $derived(donutData.reduce((acc, s) => acc + s.bytes, 0));
  const hasDonutData = $derived(donutData.length > 0 && donutTotalBytes > 0);
  const scanAnnouncement = $derived.by(() => {
    if ($storage.scanState !== "done" || !$storage.scanResult) return "";
    return hasDonutData
      ? t("dashboard.scanComplete", { total: formatDashboardBytes($storage.scanResult.total_size) })
      : t("dashboard.scanCompleteEmpty");
  });

  // The donut card is scoped to the LAST SCAN only — its facts come from the
  // scan itself. App-lifetime totals (saved bytes, files optimized, protected)
  // already live in the KPI row above; repeating them here made the card read
  // as self-contradictory (e.g. "145 MB freed" next to a 448 KB scan total).
  const donutFacts = $derived.by(() => {
    if (donutData.length === 0) return [];
    const files = donutData.reduce((acc, s) => acc + s.count, 0);
    const top = donutData.reduce((a, b) => (b.bytes > a.bytes ? b : a));
    const topPct = donutTotalBytes > 0 ? Math.round((top.bytes / donutTotalBytes) * 100) : 0;
    return [
      { value: formatDashboardCount(files), label: t("dashboard.donutFactScanFiles") },
      { value: formatDashboardCount(donutData.length), label: t("dashboard.donutFactScanTypes") },
      {
        value: top.label,
        label: t("dashboard.donutFactScanTop", { pct: formatDashboardWholePercent(topPct) }),
      },
    ];
  });

  const lastScanDate = $derived.by(() => {
    const ts = $history.lastScan?.ts;
    if (!ts) return null;
    return new Intl.DateTimeFormat(getLocale(), { day: "numeric", month: "short" }).format(
      new Date(ts),
    );
  });

  // Folder is only known for scans run this session — LastScan doesn't persist it.
  const lastScanFolder = $derived(
    $storage.scanState === "done" && $storage.folderPath
      ? ($storage.folderPath.split(/[\\/]/).pop() ?? null)
      : null,
  );

  function goToOptimize() {
    activePage.set("optimize");
  }
</script>

<div class="dashboard-shell">
  <span class="scan-announcement visually-hidden" aria-live="polite" aria-atomic="true">
    {scanAnnouncement}
  </span>
  <div class="dashboard">
    <header class="dash-head">
      <h2>{t("dashboard.panelTitle")}</h2>
      <div class="dash-head-actions">
        <button class="range-pill" type="button" disabled>
          <Calendar size={12} />
          {t("dashboard.rangeLastYear")}
        </button>
        <button class="icon-btn" type="button" aria-label={t("dashboard.shareAria")} disabled>
          <Share2 size={14} />
        </button>
        <button class="icon-btn" type="button" aria-label={t("dashboard.exportAria")} disabled>
          <Download size={14} />
        </button>
        <Button size="sm" class="scan-cta" onclick={() => storage.scanFolder()}>
          <Search size={14} />
          {t("dashboard.scanFolderButton")}
        </Button>
      </div>
    </header>

    <div class="row row-a">
      <div class="kpi-grid">
        <KpiCard
          label={t("dashboard.kpiSpaceRecovered")}
          icon={HardDrive}
          value={formatDashboardBytes(spaceSavedTween.current)}
          delta={$momDeltas.saved}
          deltaSuffix={t("dashboard.vsPrevMonth")}
          formatPercent={formatDashboardDeltaPercent}
        />
        <KpiCard
          label={t("dashboard.kpiAnalyzedSize")}
          icon={Layers}
          value={$history.lastScan ? formatDashboardBytes(analyzedTween.current) : "—"}
        />
        <KpiCard
          label={t("dashboard.avgCompression")}
          icon={Minimize2}
          value={formatDashboardWholePercent(avgCompressionTween.current)}
          delta={$momDeltas.compression}
          deltaSuffix={t("dashboard.vsPrevMonth")}
          formatPercent={formatDashboardDeltaPercent}
        />
        <KpiCard
          label={t("dashboard.kpiProtectedFiles")}
          icon={Shield}
          value={formatDashboardCount(Math.round(protectedTween.current))}
          sub={t("dashboard.kpiProtectedSub")}
        />
      </div>

      <section class="chart-card monthly-card" aria-labelledby="monthly-savings-title">
        <div class="card-head">
          <h3 id="monthly-savings-title" class="card-title">{t("dashboard.chartMonthlyTitle")}</h3>
          {#if hasHistoryData}
            <button
              class="card-corner"
              type="button"
              aria-pressed={monthlyTable}
              aria-label={t(monthlyTable ? "dashboard.showChart" : "dashboard.showTable", {
                chart: t("dashboard.chartMonthlyTitle"),
              })}
              onclick={() => (monthlyTable = !monthlyTable)}
            >
              {#if monthlyTable}
                <ChartColumn size={14} />
              {:else}
                <Table2 size={14} />
              {/if}
            </button>
          {/if}
        </div>
        <div class="card-body">
          <MonthlyBars
            series={$monthlySeries}
            heroIndex={$monthlySeries.length - 1}
            {monthLabel}
            formatValue={formatDashboardBytes}
            ariaSummary={t("dashboard.chartMonthlyAria", {
              total: formatDashboardBytes(monthlyGrandTotal),
            })}
            tableCaption={t("dashboard.tableCaptionMonthly")}
            delta={$momDeltas.saved}
            deltaSuffix={t("dashboard.vsPrevMonth")}
            formatPercent={formatDashboardDeltaPercent}
            emptyTitle={t("dashboard.emptyHistoryTitle")}
            emptyHint={t("dashboard.emptyHistoryHint")}
            emptyCta={t("dashboard.emptyHistoryCta")}
            onCta={goToOptimize}
            view={monthlyTable ? "table" : "chart"}
          />
        </div>
      </section>
    </div>

    <div class="row row-b">
      <section class="chart-card" aria-labelledby="category-savings-title">
        <div class="card-head">
          <h3 id="category-savings-title" class="card-title">
            {t("dashboard.chartCategoryTitle")}
          </h3>
          {#if hasHistoryData}
            <button
              class="card-corner"
              type="button"
              aria-pressed={categoryTable}
              aria-label={t(categoryTable ? "dashboard.showChart" : "dashboard.showTable", {
                chart: t("dashboard.chartCategoryTitle"),
              })}
              onclick={() => (categoryTable = !categoryTable)}
            >
              {#if categoryTable}
                <ChartColumn size={14} />
              {:else}
                <Table2 size={14} />
              {/if}
            </button>
          {/if}
        </div>
        <div class="card-body">
          <CategoryLines
            series={$monthlySeries}
            shares={categoryLinesShares}
            {monthLabel}
            formatValue={formatDashboardBytes}
            formatPercent={formatDashboardWholePercent}
            ariaSummary={categoryAriaSummary}
            tableCaption={t("dashboard.tableCaptionCategory")}
            emptyTitle={t("dashboard.emptyHistoryTitle")}
            emptyHint={t("dashboard.emptyHistoryHint")}
            emptyCta={t("dashboard.emptyHistoryCta")}
            onCta={goToOptimize}
            view={categoryTable ? "table" : "chart"}
          />
        </div>
      </section>

      <section class="chart-card" aria-labelledby="last-scan-title">
        <div class="card-head">
          <h3 id="last-scan-title" class="card-title">
            {t("dashboard.chartLastScanTitle")}
            {#if hasDonutData && lastScanDate}
              <span class="card-title-ctx">
                · {#if lastScanFolder}{lastScanFolder} ·
                {/if}{lastScanDate}
              </span>
            {/if}
          </h3>
          {#if hasDonutData}
            <button
              class="card-corner"
              type="button"
              aria-pressed={donutTable}
              aria-label={t(donutTable ? "dashboard.showChart" : "dashboard.showTable", {
                chart: t("dashboard.chartLastScanTitle"),
              })}
              onclick={() => (donutTable = !donutTable)}
            >
              {#if donutTable}
                <ChartColumn size={14} />
              {:else}
                <Table2 size={14} />
              {/if}
            </button>
          {/if}
        </div>
        <div class="card-body">
          {#if $storage.scanState === "scanning"}
            <div class="donut-status" role="status" aria-label={t("dashboard.scanningAriaLabel")}>
              <div class="spinner" aria-hidden="true"></div>
              <p>{t("dashboard.scanningText")}</p>
              <span class="status-path">{$storage.folderPath}</span>
            </div>
          {:else if $storage.scanState === "error"}
            <div class="donut-status error" role="alert">
              <p>{t("dashboard.scanFailed")}</p>
              <span>{$storage.errorMessage}</span>
              <Button danger size="sm" class="retry-button" onclick={() => storage.scanFolder()}>
                {t("dashboard.tryAgain")}
              </Button>
            </div>
          {:else if hasDonutData}
            <StorageDonut
              segments={donutData}
              otherLabel={t("dashboard.donutOther")}
              totalLabel={formatDashboardBytes(donutTotalBytes)}
              centerSub={t("dashboard.donutCenterScanned")}
              facts={donutFacts}
              formatValue={formatDashboardBytes}
              formatPercent={formatDashboardWholePercent}
              formatCount={formatDashboardCount}
              ariaSummary={t("dashboard.chartDonutAria", {
                total: formatDashboardBytes(donutTotalBytes),
              })}
              tableCaption={t("dashboard.tableCaptionDonut")}
              view={donutTable ? "table" : "chart"}
            />
          {:else}
            <div class="donut-status">
              <span class="status-icon" aria-hidden="true"><FolderOpen size={20} /></span>
              <p>{t("dashboard.scanIdleHint")}</p>
              <button class="status-cta" type="button" onclick={() => storage.scanFolder()}>
                <Search size={12} />
                {t("dashboard.scanFolderButton")}
              </button>
              <CloudFolders onpick={(path) => storage.scanFolder(path)} />
            </div>
          {/if}
        </div>
        {#if $storage.scanState === "done" && $storage.scanResult?.not_downloaded}
          <p class="not-downloaded">{notDownloadedLabel($storage.scanResult.not_downloaded)}</p>
        {/if}
      </section>
    </div>
  </div>
</div>

<style>
  .dashboard-shell {
    container: dashboard / inline-size;
    width: 100%;
    min-width: 0;
    min-height: 100%;
  }

  .dashboard {
    display: flex;
    flex-direction: column;
    gap: 14px;
    /* .content-area already contributes 28px; no extra padding here. */
    padding: 0;
    min-width: 0;
    min-height: 100%;
  }

  .visually-hidden {
    position: absolute;
    width: 1px;
    height: 1px;
    padding: 0;
    margin: -1px;
    overflow: hidden;
    clip: rect(0, 0, 0, 0);
    white-space: nowrap;
    border: 0;
  }

  .dash-head {
    display: flex;
    flex-shrink: 0;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
    flex-wrap: wrap;
  }

  .dash-head h2 {
    font-size: 18px;
    font-weight: 700;
    color: var(--text-primary);
    letter-spacing: -0.02em;
  }

  .dash-head-actions {
    display: flex;
    align-items: center;
    gap: 8px;
    flex-wrap: wrap;
  }

  .range-pill {
    display: flex;
    align-items: center;
    gap: 6px;
    height: 30px;
    padding: 0 12px;
    border: 1px solid var(--border);
    border-radius: var(--radius-sm);
    background: var(--bg-card);
    font-size: 12px;
    font-weight: 500;
    color: var(--text-secondary);
    cursor: default;
  }

  .icon-btn {
    display: flex;
    align-items: center;
    justify-content: center;
    width: 30px;
    height: 30px;
    border: 1px solid var(--border);
    border-radius: var(--radius-sm);
    background: var(--bg-card);
    color: var(--text-secondary);
    transition:
      background-color var(--duration-normal) var(--ease-out),
      color var(--duration-normal) var(--ease-out);
  }

  .icon-btn:hover:not(:disabled) {
    background: var(--navy-bg);
    color: var(--text-primary);
  }

  .icon-btn:active:not(:disabled) {
    transform: scale(0.96);
  }

  .icon-btn:disabled,
  .range-pill:disabled {
    opacity: 0.5;
    cursor: not-allowed;
  }

  :global(button.scan-cta) {
    background: linear-gradient(135deg, var(--chart-hero-a), var(--chart-hero-b));
    color: var(--text-on-accent);
  }

  .row {
    display: grid;
    flex-shrink: 0;
    gap: 14px;
    min-height: 0;
  }

  .row-a {
    grid-template-columns: 0.95fr 1.35fr;
    min-height: 230px;
  }

  .row-b {
    grid-template-columns: 1.25fr 1fr;
    flex: 1;
    min-height: 260px;
  }

  .kpi-grid {
    display: grid;
    grid-template-columns: 1fr 1fr;
    grid-template-rows: 1fr 1fr;
    gap: 12px;
    min-height: 0;
  }

  .chart-card {
    display: flex;
    flex-direction: column;
    min-width: 0;
    min-height: 0;
    padding: 16px;
    border: 1px solid var(--border);
    border-radius: var(--radius-md);
    background: var(--bg-card);
    box-shadow: var(--shadow-xs);
  }

  .monthly-card {
    contain: size;
    overflow: hidden;
  }

  .card-head {
    display: flex;
    flex-shrink: 0;
    align-items: center;
    justify-content: space-between;
    margin-bottom: 10px;
    min-width: 0;
  }

  .card-title {
    display: flex;
    align-items: center;
    gap: 4px;
    min-width: 0;
    margin: 0;
    overflow: hidden;
    font-size: 11px;
    font-weight: 600;
    color: var(--chart-tick);
    letter-spacing: 0.02em;
  }

  /* Scan context (folder · date) appended to the last-scan card title. Same
     --chart-tick color as the title (AA at this size); weight alone demotes it. */
  .card-title-ctx {
    min-width: 0;
    overflow: hidden;
    font-weight: 400;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .card-corner {
    display: flex;
    align-items: center;
    justify-content: center;
    width: 36px;
    height: 36px;
    flex-shrink: 0;
    border-radius: var(--radius-sm);
    color: var(--chart-tick);
    transition:
      background-color var(--duration-normal) var(--ease-out),
      color var(--duration-normal) var(--ease-out);
  }

  .card-corner:hover {
    background: var(--navy-bg);
    color: var(--accent-text);
  }

  .card-corner:focus-visible {
    outline: 2px solid var(--accent-text);
    outline-offset: 2px;
  }

  .card-body {
    flex: 1;
    min-height: 0;
  }

  .monthly-card .card-body {
    overflow: hidden;
  }

  .not-downloaded {
    font-size: 11px;
    color: var(--text-muted);
    text-align: center;
  }

  .donut-status {
    display: flex;
    height: 100%;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 10px;
    color: var(--text-muted);
    text-align: center;
  }

  .donut-status.error {
    color: var(--danger-text);
  }

  .donut-status p {
    font-size: 13px;
    font-weight: 500;
    color: var(--text-secondary);
  }

  .donut-status.error p {
    color: var(--danger-text);
    font-weight: 600;
  }

  :global(button.retry-button) {
    margin-top: 8px;
  }

  .donut-status span {
    max-width: 220px;
    font-size: 11px;
    color: var(--chart-tick);
  }

  .status-icon {
    display: flex;
    align-items: center;
    justify-content: center;
    width: 44px;
    height: 44px;
    border-radius: var(--radius-md);
    background: var(--accent-subtle);
    color: var(--accent-text);
  }

  .status-path {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .spinner {
    width: 32px;
    height: 32px;
    border: 3px solid var(--border);
    border-top-color: var(--accent);
    border-radius: 50%;
    animation: spin 0.8s linear infinite;
  }

  @keyframes spin {
    to {
      transform: rotate(360deg);
    }
  }

  .status-cta {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    padding: 6px 14px;
    margin-top: 2px;
    border: 1px solid var(--border);
    border-radius: var(--radius-sm);
    font-size: 12px;
    font-weight: 500;
    color: var(--text-secondary);
    transition:
      background-color var(--duration-normal) var(--ease-out),
      border-color var(--duration-normal) var(--ease-out);
  }

  .status-cta:hover {
    background: var(--accent-subtle);
    border-color: var(--accent);
    color: var(--accent-text);
  }

  .status-cta:active {
    transform: scale(0.98);
  }

  @container dashboard (max-width: 820px) {
    .row-a,
    .row-b {
      grid-template-columns: minmax(0, 1fr);
    }

    .row-a {
      min-height: 0;
    }

    .row-a .chart-card {
      min-height: 230px;
    }

    .row-b {
      min-height: 0;
    }

    .row-b .chart-card {
      min-height: 280px;
    }

    .kpi-grid {
      min-height: 230px;
    }
  }

  @media (prefers-reduced-motion: reduce) {
    .spinner {
      animation: none;
    }
  }
</style>
