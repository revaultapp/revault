<script lang="ts">
  import { ArrowRight, Search } from "@lucide/svelte";
  import {
    OptimizeIcon,
    PrivacyIcon,
    DuplicatesIcon,
    VideoIcon,
    PdfIcon,
  } from "#lib/ui/icons/index.ts";
  import Seal from "#lib/ui/Seal.svelte";
  import Art from "#lib/ui/Art.svelte";
  import Button from "#lib/ui/Button.svelte";
  import CloudFolders, { skipNote } from "#lib/ui/CloudFolders.svelte";
  import { savings } from "#lib/shared/savings.ts";
  import { activePage, activeTool } from "#lib/shared/nav.ts";
  import { formatBytes } from "#lib/shared/utils.ts";
  import { animatedNumber } from "#lib/ui/motion.ts";
  import { storage, breakdown } from "./storage.ts";
  import { history, monthlySeries, momDeltas, protectedTotal } from "#lib/shared/history.ts";
  import { t, getLocale } from "#lib/shared/locale.svelte.ts";

  const savedTween = animatedNumber(0);
  $effect(() => {
    savedTween.set($savings.totalSavedBytes);
  });

  // First run: a welcome instead of a wall of zeros.
  const hasData = $derived($savings.totalSavedBytes > 0 || $savings.filesProcessed > 0);
  const bytes = (n: number) => formatBytes(n, getLocale());
  const count = (n: number) => new Intl.NumberFormat(getLocale()).format(n);
  const percent = (n: number) =>
    new Intl.NumberFormat(getLocale(), { style: "percent", maximumFractionDigits: 1 }).format(
      n / 100,
    );

  const thisMonth = $derived($monthlySeries.at(-1)?.total ?? 0);

  // The last scan as one stacked bar: biggest types first, the rest folded into "Other".
  const scanTypes = $derived.by(() => {
    const raw =
      $storage.scanState === "done" && $storage.scanResult
        ? $breakdown.map((g) => ({ label: g.extension, bytes: g.totalSize }))
        : ($history.lastScan?.types ?? []).map(([ext, size]) => ({
            label: ext.toUpperCase(),
            bytes: size,
          }));
    const sorted = [...raw].sort((a, b) => b.bytes - a.bytes);
    const head = sorted.slice(0, 4);
    const rest = sorted.slice(4).reduce((acc, s) => acc + s.bytes, 0);
    return rest > 0 ? [...head, { label: t("home.scanOther"), bytes: rest }] : head;
  });
  const scanTotal = $derived(scanTypes.reduce((acc, s) => acc + s.bytes, 0));
  const scanDate = $derived(
    $history.lastScan
      ? new Intl.DateTimeFormat(getLocale(), { day: "numeric", month: "short" }).format(
          new Date($history.lastScan.ts),
        )
      : "",
  );
  const scanNote = $derived(
    $storage.scanState === "done" && $storage.scanResult
      ? skipNote($storage.scanResult.not_downloaded, $storage.scanResult.skipped_libraries)
      : "",
  );
  const scanAnnouncement = $derived.by(() => {
    if ($storage.scanState !== "done" || !$storage.scanResult) return "";
    return scanTotal > 0
      ? t("home.scanComplete", { total: bytes($storage.scanResult.total_size) })
      : t("home.scanCompleteEmpty");
  });

  const tasks = $derived([
    {
      id: "optimize",
      icon: OptimizeIcon,
      title: t("home.optimizeTitle"),
      desc: t("home.optimizeDesc"),
    },
    {
      id: "privacy",
      icon: PrivacyIcon,
      title: t("home.privacyTitle"),
      desc: t("home.privacyDesc"),
    },
    {
      id: "duplicates",
      icon: DuplicatesIcon,
      title: t("home.duplicatesTitle"),
      desc: t("home.duplicatesDesc"),
    },
  ]);

  const more = $derived([
    { id: "video", icon: VideoIcon, title: t("sidebar.navVideo"), desc: t("home.videoDesc") },
    { id: "pdf", icon: PdfIcon, title: t("sidebar.navPdf"), desc: t("home.pdfDesc") },
  ]);

  function go(id: string) {
    if (id === "optimize") activeTool.set("compress");
    activePage.set(id);
  }
</script>

<div class="home">
  <section class="hero" aria-labelledby="hero-title">
    {#if hasData}
      <div class="hero-copy">
        <h2 class="hero-label" id="hero-title">{t("home.savedLabel")}</h2>
        <p class="hero-value">{bytes(savedTween.current)}</p>
        <p class="hero-line">{t("home.savedLine", { files: count($savings.filesProcessed) })}</p>
        {#if $protectedTotal > 0}
          <p class="hero-clean">
            <Seal size={16} variant="check" />
            {t($protectedTotal === 1 ? "home.cleanLineOne" : "home.cleanLineOther", {
              count: count($protectedTotal),
            })}
          </p>
        {/if}
      </div>
      <div class="hero-side">
        <div class="hero-art" aria-hidden="true"><Art kind="hero" /></div>
        <p class="month">
          {t("home.thisMonth")}
          <strong>{bytes(thisMonth)}</strong>
          {#if $momDeltas.saved?.up}
            <span class="delta">{t("home.vsLast", { pct: percent($momDeltas.saved.pct) })}</span>
          {/if}
        </p>
      </div>
    {:else}
      <div class="hero-copy">
        <h2 class="welcome-title" id="hero-title">{t("home.welcomeTitle")}</h2>
        <p class="welcome-sub">{t("home.welcomeSub")}</p>
      </div>
      <div class="hero-art welcome-art" aria-hidden="true"><Art kind="welcome" /></div>
    {/if}
  </section>

  <h2 class="section-title">{t("home.tasks")}</h2>
  <div class="tasks">
    {#each tasks as task (task.id)}
      <button
        type="button"
        class="task"
        style="--tile-bg: var(--tint-{task.id})"
        onclick={() => go(task.id)}
      >
        <span class="task-tile"><task.icon size={22} strokeWidth={1.8} /></span>
        <span class="task-text">
          <span class="task-title">{task.title}</span>
          <span class="task-desc">{task.desc}</span>
        </span>
        <span class="task-go" aria-hidden="true"><ArrowRight size={16} /></span>
      </button>
    {/each}
  </div>

  <div class="row">
    <section class="scan" aria-labelledby="scan-title">
      <div class="scan-head">
        <div class="scan-copy">
          <h3 id="scan-title">{t("home.scanTitle")}</h3>
          <p>{t("home.scanDesc")}</p>
        </div>
        <!-- The only gradient button in the app: tied to the scan's own green bar. -->
        <button type="button" class="scan-cta" onclick={() => storage.scanFolder()}>
          <Search size={16} />
          {t("home.scanButton")}
        </button>
      </div>
      {#if $storage.scanState === "scanning"}
        <p class="scan-status" role="status">{t("home.scanning")}</p>
      {:else if $storage.scanState === "error"}
        <div class="scan-error" role="alert">
          <p>{t("home.scanFailed")} {$storage.errorMessage}</p>
          <Button variant="ghost" size="sm" onclick={() => storage.scanFolder()}>
            {t("home.tryAgain")}
          </Button>
        </div>
      {:else if scanTotal > 0}
        <div
          class="stack"
          role="img"
          aria-label={t("home.scanAria", {
            total: bytes(scanTotal),
            list: scanTypes
              .map((s) => `${s.label} ${Math.round((s.bytes / scanTotal) * 100)} %`)
              .join(", "),
          })}
        >
          {#each scanTypes as s, i (s.label)}
            <span class="seg" style="--w: {(s.bytes / scanTotal) * 100}%; --i: {i}"></span>
          {/each}
        </div>
        <ul class="legend" aria-hidden="true">
          {#each scanTypes as s, i (s.label)}
            <li style="--i: {i}">
              <span class="dot"></span>
              <span class="lg-name">{s.label}</span>
              <span class="lg-pct">{Math.round((s.bytes / scanTotal) * 100)} %</span>
            </li>
          {/each}
        </ul>
        <p class="scan-meta">
          {t("home.lastScan", { date: scanDate })} · <strong>{bytes(scanTotal)}</strong>
        </p>
      {:else}
        <CloudFolders onpick={(path) => storage.scanFolder(path)} />
      {/if}
      {#if scanNote}<p class="scan-meta">{scanNote}</p>{/if}
      <p class="visually-hidden" aria-live="polite" aria-atomic="true">{scanAnnouncement}</p>
    </section>

    <div class="more">
      {#each more as m (m.id)}
        <button
          type="button"
          class="mini"
          style="--tile-bg: var(--tint-{m.id})"
          onclick={() => go(m.id)}
        >
          <span class="task-tile small"><m.icon size={18} strokeWidth={1.8} /></span>
          <span class="mini-text">
            <span class="mini-title">{m.title}</span>
            <span class="mini-desc">{m.desc}</span>
          </span>
        </button>
      {/each}
    </div>
  </div>
</div>

<style>
  .home {
    container: home / inline-size;
    display: flex;
    flex-direction: column;
    gap: 16px;
    max-width: 1080px;
    margin: 0 auto;
  }

  /* Hero: the one figure that matters, lit from below by the aurora. */
  .hero {
    position: relative;
    display: grid;
    grid-template-columns: minmax(0, 1.15fr) minmax(0, 1fr);
    gap: 24px;
    align-items: center;
    min-height: 212px;
    padding: 28px 32px;
    overflow: hidden;
    border: 1px solid var(--glass-edge);
    border-radius: var(--radius-xl);
    background:
      radial-gradient(520px 260px at 85% 120%, var(--accent-subtle), transparent 70%),
      var(--bg-card);
    box-shadow: var(--glass-shadow);
    backdrop-filter: var(--glass-blur);
  }

  .hero-copy {
    display: flex;
    flex-direction: column;
    gap: 4px;
    min-width: 0;
  }

  .hero-label {
    color: var(--text-secondary);
    font-size: 14px;
    font-weight: 600;
  }

  .hero-value {
    background: var(--hero-fill);
    -webkit-background-clip: text;
    background-clip: text;
    color: var(--hero-ink);
    font-size: 60px;
    font-weight: 800;
    line-height: 1;
    letter-spacing: -0.045em;
    font-variant-numeric: tabular-nums;
  }

  .hero-line {
    color: var(--text-secondary);
    font-size: 14px;
    font-variant-numeric: tabular-nums;
  }

  .hero-clean {
    display: inline-flex;
    align-items: center;
    gap: 8px;
    margin-top: 12px;
    color: var(--text-primary);
    font-size: 13px;
    font-weight: 600;
    font-variant-numeric: tabular-nums;
  }

  .welcome-title {
    color: var(--text-primary);
    font-size: 32px;
    font-weight: 800;
    line-height: 1.15;
    letter-spacing: -0.035em;
  }

  .welcome-sub {
    max-width: 420px;
    margin-top: 8px;
    color: var(--text-secondary);
    font-size: 15px;
  }

  .hero-side {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 8px;
    min-width: 0;
  }

  .hero-art {
    width: 260px;
    height: 150px;
    max-width: 100%;
  }

  .welcome-art {
    justify-self: center;
    height: 160px;
  }

  .month {
    display: flex;
    flex-wrap: wrap;
    align-items: baseline;
    justify-content: center;
    column-gap: 8px;
    color: var(--text-secondary);
    font-size: 13px;
    font-variant-numeric: tabular-nums;
  }

  .month strong {
    color: var(--text-primary);
    font-size: 15px;
    font-weight: 750;
  }

  .delta {
    color: var(--accent-text);
    font-weight: 600;
  }

  .section-title {
    margin-top: 8px;
    color: var(--text-primary);
    font-size: 18px;
    font-weight: 700;
    line-height: 1.3;
    letter-spacing: -0.02em;
  }

  .tasks {
    display: grid;
    grid-template-columns: repeat(3, minmax(0, 1fr));
    gap: 12px;
  }

  .task,
  .mini,
  .scan {
    border: 1px solid var(--glass-edge);
    border-radius: var(--radius-xl);
    background: var(--bg-card);
    box-shadow: var(--shadow-xs);
  }

  .task {
    position: relative;
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: 12px;
    min-height: 148px;
    padding: 20px;
    text-align: left;
    transition:
      transform var(--duration-normal) var(--ease-out),
      box-shadow var(--duration-normal) var(--ease-out),
      border-color var(--duration-normal) var(--ease-out);
  }

  .task:hover,
  .mini:hover {
    border-color: var(--border-strong);
    box-shadow: var(--shadow-md);
    transform: translateY(-2px);
  }

  .task:active,
  .mini:active {
    box-shadow: var(--shadow-xs);
    transform: translateY(0) scale(0.99);
    transition-duration: var(--duration-fast);
  }

  .task-tile {
    --icon-duo: color-mix(in oklch, var(--accent) 35%, transparent);
    display: flex;
    align-items: center;
    justify-content: center;
    width: 44px;
    height: 44px;
    border-radius: var(--radius-md);
    background: var(--tile-bg);
    color: var(--text-primary);
    box-shadow: inset 0 1px 0 rgba(255, 255, 255, 0.12);
  }

  .task-tile.small {
    width: 36px;
    height: 36px;
    border-radius: var(--radius-sm);
  }

  .task-text {
    display: flex;
    flex-direction: column;
    gap: 4px;
  }

  .task-title {
    color: var(--text-primary);
    font-size: 16px;
    font-weight: 700;
    line-height: 1.3;
    letter-spacing: -0.02em;
  }

  .task-desc {
    color: var(--text-secondary);
    font-size: 13px;
    line-height: 1.5;
  }

  .task-go {
    position: absolute;
    top: 20px;
    right: 20px;
    color: var(--text-muted);
    transition: transform var(--duration-normal) var(--ease-out);
  }

  .task:hover .task-go {
    transform: translateX(4px);
  }

  .row {
    display: grid;
    grid-template-columns: minmax(0, 2fr) minmax(0, 1fr);
    gap: 12px;
  }

  .scan {
    display: flex;
    flex-direction: column;
    gap: 12px;
    padding: 20px;
  }

  .scan-head {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: 12px;
  }

  .scan-copy h3 {
    color: var(--text-primary);
    font-size: 15px;
    font-weight: 700;
    letter-spacing: -0.02em;
  }

  .scan-copy p,
  .scan-status,
  .scan-meta,
  .scan-error p {
    color: var(--text-secondary);
    font-size: 13px;
    font-variant-numeric: tabular-nums;
  }

  .scan-error {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 8px 12px;
  }

  .scan-error p {
    color: var(--danger-text);
  }

  /* The only gradient button (AGENTS.md): it carries the scan bar's green. */
  .scan-cta {
    display: inline-flex;
    align-items: center;
    gap: 8px;
    min-height: 40px;
    padding: 0 16px;
    border-radius: var(--radius-md);
    background: linear-gradient(135deg, var(--chart-hero-a), var(--chart-hero-b));
    color: var(--text-on-accent);
    font-size: 14px;
    font-weight: 650;
    box-shadow: var(--primary-shadow);
    transition: transform var(--duration-normal) var(--ease-out);
  }

  .scan-cta:hover {
    transform: translateY(-1px);
  }

  .scan-cta:active {
    transform: translateY(0) scale(0.98);
    transition-duration: var(--duration-fast);
  }

  .stack {
    display: flex;
    gap: 4px;
    height: 12px;
  }

  .seg {
    width: var(--w);
    min-width: 8px;
    border-radius: 4px;
    background: var(--seg-color);
  }

  .seg,
  .legend li {
    --seg-color: color-mix(in oklch, var(--chart-4) calc(100% - var(--i) * 18%), var(--bar-rest));
  }

  .legend {
    display: flex;
    flex-wrap: wrap;
    gap: 4px 16px;
    list-style: none;
    font-size: 12px;
    font-variant-numeric: tabular-nums;
  }

  .legend li {
    display: inline-flex;
    align-items: center;
    gap: 8px;
  }

  .dot {
    width: 8px;
    height: 8px;
    border-radius: 2px;
    background: var(--seg-color);
  }

  .lg-name {
    color: var(--text-primary);
    font-weight: 600;
  }

  .lg-pct {
    color: var(--text-muted);
  }

  .scan-meta strong {
    color: var(--text-primary);
    font-weight: 650;
  }

  .more {
    display: flex;
    flex-direction: column;
    gap: 12px;
  }

  .mini {
    display: flex;
    flex: 1;
    align-items: center;
    gap: 12px;
    padding: 12px 16px;
    text-align: left;
    transition:
      transform var(--duration-normal) var(--ease-out),
      box-shadow var(--duration-normal) var(--ease-out),
      border-color var(--duration-normal) var(--ease-out);
  }

  .mini-text {
    display: flex;
    flex-direction: column;
    min-width: 0;
  }

  .mini-title {
    color: var(--text-primary);
    font-size: 14px;
    font-weight: 700;
  }

  .mini-desc {
    color: var(--text-secondary);
    font-size: 12px;
  }

  @container home (max-width: 720px) {
    .hero {
      grid-template-columns: minmax(0, 1fr);
      gap: 16px;
      padding: 24px;
    }

    .hero-value {
      font-size: 48px;
    }

    .hero-art {
      display: none;
    }

    .hero-side {
      align-items: flex-start;
    }

    .row {
      grid-template-columns: minmax(0, 1fr);
    }

    .more {
      flex-direction: row;
    }
  }

  @container home (max-width: 560px) {
    .tasks {
      grid-template-columns: minmax(0, 1fr);
    }

    .task {
      min-height: 0;
    }
  }
</style>
