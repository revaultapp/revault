<script lang="ts">
  import { onMount } from "svelte";
  import { browseOutputDir, errorMessage, invoke, open, revealItemInDir } from "#lib/ipc/index.ts";
  import type { LucideIcon } from "@lucide/svelte";
  import {
    CircleCheck,
    CircleAlert,
    X,
    FolderOpen,
    MapPin,
    Camera,
    Calendar,
    User,
    Settings2,
    ChevronDown,
  } from "@lucide/svelte";
  import ToolShell from "#lib/ui/ToolShell.svelte";
  import RunSummary from "#lib/ui/RunSummary.svelte";
  import Seal from "#lib/ui/Seal.svelte";
  import ToggleSwitch from "#lib/ui/ToggleSwitch.svelte";
  import PrivacyToast from "#lib/ui/PrivacyToast.svelte";
  import CloudFolders, { skipNote } from "#lib/ui/CloudFolders.svelte";
  import { runWithConcurrency } from "#lib/shared/utils.ts";
  import { activity } from "#lib/shared/activity.ts";
  import { history } from "#lib/shared/history.ts";
  import { onOpen } from "#lib/shared/nav.ts";
  import {
    files,
    isProcessing,
    summary as totals,
    outputDir,
    resolvedOutputDir,
    stripGps,
    stripDevice,
    stripDatetime,
    stripAuthor,
    addFiles,
    removeFile,
    clearFiles,
    type PrivacyFile,
  } from "./privacy.ts";
  import { t, getLocale } from "#lib/shared/locale.svelte.ts";

  const PRIVACY_SUPPORTED_EXTENSIONS = ["jpg", "jpeg", "png", "webp", "heic", "heif"] as const;
  const PRIVACY_SUPPORTED_RE = /\.(jpe?g|png|webp|heic|heif)$/i;
  // Above this many images, a synced-folder click asks before filling the list.
  const CLOUD_CONFIRM_ABOVE = 500;

  async function handleBrowseOutputDir() {
    const dir = await browseOutputDir();
    if (dir) outputDir.set(dir);
  }

  interface ScanResult {
    path: string;
    gps: { latitude: number; longitude: number; altitude: number | null } | null;
    device: string | null;
    datetime: string | null;
    author: string | null;
    technical: string | null;
    error: string | null;
  }

  interface StripResult {
    input_path: string;
    output_path: string;
    original_size: number;
    stripped_size: number;
    error: string | null;
  }

  let targetPct = $derived(
    $files.length === 0 ? 0 : (($totals.stripped + $totals.failed) / $files.length) * 100,
  );

  const photos = (count: number) =>
    t(count === 1 ? "common.photosOne" : "common.photosOther", { count });

  let headerText = $derived(
    $totals.stripped > 0 || $totals.failed > 0
      ? t("privacy.headerDone", { done: $totals.stripped, total: $files.length }) +
          ($totals.failed > 0 ? t("common.failedSuffix", { count: $totals.failed }) : "")
      : photos($files.length),
  );

  let gpsCount = $derived($files.filter((f) => f.gps).length);
  let deviceCount = $derived($files.filter((f) => f.device).length);
  let datetimeCount = $derived($files.filter((f) => f.datetime).length);
  let authorCount = $derived($files.filter((f) => f.author).length);
  let techCount = $derived($files.filter((f) => f.technical).length);
  const scanningAny = $derived(
    $files.some((f) => f.status === "scanning" || f.status === "pending"),
  );
  // The result leads only when every file has finished (files added after a run still need it).
  const allDone = $derived(
    $totals.stripped > 0 && $files.every((f) => f.status === "done" || f.status === "error"),
  );
  // "Also stored: the phone or camera in 9 and the date in 11." Zero counts are left out.
  const verdictAlso = $derived.by(() => {
    const parts = [
      deviceCount > 0 ? t("privacy.verdictDevice", { count: deviceCount }) : "",
      datetimeCount > 0 ? t("privacy.verdictDate", { count: datetimeCount }) : "",
    ].filter(Boolean);
    return parts.length > 0
      ? t("privacy.verdictAlso", { list: parts.join(t("privacy.verdictAnd")) })
      : "";
  });
  const removedKinds = $derived(
    [
      $stripGps && gpsCount > 0 ? { icon: MapPin, label: t("privacy.location") } : null,
      $stripDevice && deviceCount > 0 ? { icon: Camera, label: t("privacy.device") } : null,
      $stripDatetime && datetimeCount > 0 ? { icon: Calendar, label: t("privacy.date") } : null,
      $stripAuthor && authorCount > 0 ? { icon: User, label: t("privacy.author") } : null,
    ].filter((k) => k !== null),
  );

  function day(raw: string): string {
    const d = new Date(raw.replace(" ", "T"));
    return isNaN(d.getTime())
      ? raw
      : new Intl.DateTimeFormat(getLocale(), { dateStyle: "medium" }).format(d);
  }

  async function revealOutput() {
    const out = $files.find((f) => f.outputPath)?.outputPath;
    if (out) await revealItemInDir(out).catch((e) => showToastMessage(errorMessage(e)));
  }

  // Cleaned copies saved next to originals in a synced folder get uploaded.
  let syncedRoot = $state<string | null>(null);
  let savesIntoSyncedFolder = $derived(
    syncedRoot !== null &&
      !$resolvedOutputDir &&
      $files.some((f) => f.path.startsWith(syncedRoot!)),
  );

  let showToast = $state(false);
  let toastMessage = $state("");
  let toastTimer: ReturnType<typeof setTimeout>;

  function showPrivacyToast(strippedCount: number, hadGps: number) {
    if (strippedCount === 0) return;
    toastMessage =
      hadGps > 0
        ? hadGps === 1
          ? t("privacy.gpsRemovedOne", { count: hadGps })
          : t("privacy.gpsRemovedOther", { count: hadGps })
        : strippedCount === 1
          ? t("privacy.metadataRemovedOne", { count: strippedCount })
          : t("privacy.metadataRemovedOther", { count: strippedCount });
    showToast = true;
    clearTimeout(toastTimer);
    toastTimer = setTimeout(() => {
      showToast = false;
    }, 3000);
  }

  function showToastMessage(message: string) {
    toastMessage = message;
    showToast = true;
    clearTimeout(toastTimer);
    toastTimer = setTimeout(() => {
      showToast = false;
    }, 3000);
  }

  async function browseFiles() {
    const selected = await open({
      multiple: true,
      filters: [
        { name: t("privacy.filePickerName"), extensions: [...PRIVACY_SUPPORTED_EXTENSIONS] },
      ],
    });
    if (selected) handleAddFiles(selected);
  }

  async function scanFile(file: PrivacyFile): Promise<void> {
    files.update((all) =>
      all.map((f) => (f.path === file.path ? { ...f, status: "scanning" as const } : f)),
    );
    try {
      const result = await invoke<ScanResult>("read_metadata", { path: file.path });
      files.update((all) =>
        all.map((f) => {
          if (f.path !== file.path) return f;
          if (result.error) return { ...f, status: "error" as const, error: result.error };
          const gpsStr = result.gps
            ? `${result.gps.latitude.toFixed(4)}, ${result.gps.longitude.toFixed(4)}`
            : undefined;
          return {
            ...f,
            status: "scanned" as const,
            gps: gpsStr,
            device: result.device ?? undefined,
            datetime: result.datetime ?? undefined,
            author: result.author ?? undefined,
            technical: result.technical ?? undefined,
            hasMetadata: !!(
              result.gps ||
              result.device ||
              result.datetime ||
              result.author ||
              result.technical
            ),
          };
        }),
      );
    } catch (err) {
      files.update((all) =>
        all.map((f) =>
          f.path === file.path ? { ...f, status: "error" as const, error: errorMessage(err) } : f,
        ),
      );
    }
  }

  function handleAddFiles(paths: string[]): number {
    const currentFiles = $files;
    const existing = new Set(currentFiles.map((f) => f.path));
    const newPaths = paths.filter((p) => !existing.has(p) && PRIVACY_SUPPORTED_RE.test(p));
    addFiles(newPaths);
    // Scan new files silently in background (no processing state, no progress ring)
    const newFiles = newPaths.map((p) => ({
      path: p,
      name: p.split(/[\\/]/).pop() ?? p,
      status: "pending" as const,
    }));
    runWithConcurrency(newFiles, scanFile);
    return newPaths.length;
  }

  // Same scanner as the Dashboard: online-only cloud files are skipped, not downloaded.
  async function addFolder(path: string, synced: boolean) {
    try {
      const result = await invoke<{
        images: { path: string }[];
        not_downloaded: number;
        skipped_libraries: number;
      }>("scan_folder", { path, recursive: true });
      const paths = result.images.map((i) => i.path).filter((p) => PRIVACY_SUPPORTED_RE.test(p));
      const count = paths.length;
      if (count > CLOUD_CONFIRM_ABOVE && !window.confirm(t("cloud.manyImagesConfirm", { count })))
        return;
      if (synced) syncedRoot = path;
      const added = handleAddFiles(paths);
      const notes = [
        added === 0 ? t("home.scanCompleteEmpty") : "",
        skipNote(result.not_downloaded, result.skipped_libraries),
      ].filter(Boolean);
      if (notes.length > 0) showToastMessage(notes.join(" · "));
    } catch (err) {
      showToastMessage(errorMessage(err));
    }
  }

  function handleRejectedFiles(paths: string[]) {
    showToastMessage(
      paths.length === 1
        ? t("privacy.unsupportedFileSkippedOne", { count: paths.length })
        : t("privacy.unsupportedFileSkippedOther", { count: paths.length }),
    );
  }

  onMount(() =>
    onOpen("privacy", ({ files, folders }) => {
      const rejected = files.filter((p) => !PRIVACY_SUPPORTED_RE.test(p));
      if (rejected.length > 0) handleRejectedFiles(rejected);
      handleAddFiles(files);
      for (const folder of folders) void addFolder(folder, false);
    }),
  );

  interface StripOpts {
    gps: boolean;
    device: boolean;
    datetime: boolean;
    author: boolean;
  }

  async function startStrip() {
    const currentFiles = $files;
    if (currentFiles.length === 0) return;
    const opts: StripOpts = {
      gps: $stripGps,
      device: $stripDevice,
      datetime: $stripDatetime,
      author: $stripAuthor,
    };
    if (!opts.gps && !opts.device && !opts.datetime && !opts.author) {
      showToastMessage(t("privacy.selectAtLeastOneCategory"));
      return;
    }
    // Already-stripped files are re-run too, so pick from the snapshot before any status change.
    // Errored files too: unreadable Exif fails the scan, and the strip falls back to a full strip.
    const toStrip = currentFiles.filter(
      (f) =>
        f.status === "done" ||
        f.status === "scanned" ||
        f.status === "pending" ||
        f.status === "error",
    );
    if (toStrip.length === 0) return;
    const allPaths = new Set(toStrip.map((f) => f.path));
    isProcessing.set(true);
    files.update((all) =>
      all.map((f) => (allPaths.has(f.path) ? { ...f, status: "stripping" as const } : f)),
    );
    try {
      const results = await invoke<StripResult[]>("strip_files_selective", {
        paths: [...allPaths],
        outputDir: $resolvedOutputDir,
        stripGps: opts.gps,
        stripDevice: opts.device,
        stripDatetime: opts.datetime,
        stripAuthor: opts.author,
      });
      const resultMap = new Map(results.map((r) => [r.input_path, r]));
      let successCount = 0;
      let gpsStrippedCount = 0;
      files.update((all) =>
        all.map((f) => {
          const r = resultMap.get(f.path);
          if (!r)
            return allPaths.has(f.path)
              ? { ...f, status: "error" as const, error: t("privacy.noResultError") }
              : f;
          if (r.error) return { ...f, status: "error" as const, error: r.error };
          successCount++;
          if (f.gps && opts.gps) gpsStrippedCount++;
          return {
            ...f,
            status: "done" as const,
            outputPath: r.output_path,
            originalSize: r.original_size,
            strippedSize: r.stripped_size,
          };
        }),
      );
      if (successCount > 0) {
        activity.add({ type: "privacy", fileCount: successCount, savedBytes: 0 });
        history.recordProtected(successCount);
      }
      showPrivacyToast(successCount, gpsStrippedCount);
    } catch (err) {
      files.update((all) =>
        all.map((f) =>
          f.status === "stripping"
            ? { ...f, status: "error" as const, error: errorMessage(err) }
            : f,
        ),
      );
    } finally {
      isProcessing.set(false);
    }
  }
</script>

{#snippet chip(Icon: LucideIcon, kind: string, text: string, removed: boolean)}
  <span class="chip chip--{kind}" class:removed>
    <Icon size={12} aria-hidden="true" />
    <span class="chip-text">{text}</span>
  </span>
{/snippet}

{#snippet chips(file: PrivacyFile, done: boolean)}
  <span class="chips">
    {#if file.gps}{@render chip(MapPin, "gps", t("privacy.location"), done && $stripGps)}{/if}
    {#if file.device}{@render chip(Camera, "device", file.device, done && $stripDevice)}{/if}
    {#if file.datetime}{@render chip(
        Calendar,
        "date",
        day(file.datetime),
        done && $stripDatetime,
      )}{/if}
    {#if file.author}{@render chip(User, "author", file.author, done && $stripAuthor)}{/if}
    {#if file.technical}{@render chip(
        Settings2,
        "technical",
        t("privacy.technicalWord"),
        done,
      )}{/if}
  </span>
{/snippet}

{#snippet explain()}
  <ul class="explain">
    <li>
      <span class="ex-ico"><MapPin size={16} /></span><b>{t("privacy.where")}</b>{t(
        "privacy.whereDesc",
      )}
    </li>
    <li>
      <span class="ex-ico"><Camera size={16} /></span><b>{t("privacy.withWhat")}</b>{t(
        "privacy.withWhatDesc",
      )}
    </li>
    <li>
      <span class="ex-ico"><Calendar size={16} /></span><b>{t("privacy.when")}</b>{t(
        "privacy.whenDesc",
      )}
    </li>
  </ul>
{/snippet}

<ToolShell
  files={$files}
  isProcessing={$isProcessing}
  {targetPct}
  progressLabel={t("privacy.working")}
  progressSublabel={photos($files.length)}
  onfiles={handleAddFiles}
  onrejectedfiles={handleRejectedFiles}
  onbrowse={browseFiles}
  onclear={clearFiles}
  dropZoneKind="privacy"
  dropZoneTitle={t("privacy.dropTitle")}
  dropZoneSub={t("privacy.dropSub")}
  dropZoneExtra={explain}
  dropZoneAcceptedExtensions={PRIVACY_SUPPORTED_RE}
  dropZoneFilePickerName={t("privacy.filePickerName")}
  dropZoneFilePickerExtensions={[...PRIVACY_SUPPORTED_EXTENSIONS]}
  dropZoneFormatTags={["JPEG", "PNG", "WebP", "HEIC"]}
  actionLabel={t($files.length === 1 ? "privacy.actionOne" : "privacy.actionOther", {
    count: $files.length,
  })}
  onaction={startStrip}
  actionDisabled={scanningAny}
  done={allDone}
  {headerText}
>
  {#snippet emptyFooter()}
    <CloudFolders onpick={(path) => addFolder(path, true)} />
  {/snippet}

  {#snippet runSummary()}
    {#if $totals.stripped > 0}
      <RunSummary
        title={t($totals.stripped === 1 ? "privacy.doneTitleOne" : "privacy.doneTitleOther", {
          count: $totals.stripped,
        })}
        detail={t("privacy.doneDetail")}
        actionLabel={t("common.showFiles")}
        onaction={revealOutput}
        secondaryLabel={t("privacy.again")}
        onsecondary={clearFiles}
      >
        {#snippet extra()}
          {#if removedKinds.length > 0}
            <div class="removed-row">
              <span class="removed-label">{t("privacy.removed")}</span>
              {#each removedKinds as k (k.label)}
                <span class="removed-chip"><k.icon size={12} aria-hidden="true" />{k.label}</span>
              {/each}
            </div>
          {/if}
        {/snippet}
      </RunSummary>
    {/if}
  {/snippet}

  {#snippet banner()}
    <!-- The verdict: what these photos give away, in one sentence. -->
    {#if !scanningAny && $totals.stripped === 0}
      <div class="verdict" class:none={gpsCount === 0} role="status">
        <span class="v-ico">
          {#if gpsCount > 0}<MapPin size={20} />{:else}<Seal size={18} variant="check" />{/if}
        </span>
        <div class="v-text">
          <p class="v-title">
            {gpsCount > 0
              ? t(gpsCount === 1 ? "privacy.verdictOne" : "privacy.verdictOther", {
                  count: gpsCount,
                  total: $files.length,
                })
              : t("privacy.verdictNone")}
          </p>
          {#if verdictAlso}<p class="v-sub">{verdictAlso}</p>{/if}
        </div>
      </div>
    {/if}
  {/snippet}

  {#snippet fileDetail(file)}
    {#if file.status === "scanning" || file.status === "pending"}
      {t("privacy.checking")}
    {:else if file.status === "error"}
      {file.error}
    {:else if file.hasMetadata}
      {@render chips(file, file.status === "done")}
    {:else}
      {t("privacy.nothingHidden")}
    {/if}
  {/snippet}

  {#snippet fileStatus(file)}
    {#if file.status === "done"}
      <CircleCheck size={18} />
    {:else if file.status === "error"}
      <CircleAlert size={18} />
    {:else}
      <button
        class="btn-icon"
        onclick={() => removeFile(file.path)}
        aria-label={t("common.removeFileAriaLabel", { name: file.name })}
      >
        <X size={16} />
      </button>
    {/if}
  {/snippet}

  <div class="control-group">
    <span class="label">{t("privacy.what")}</span>
    <div class="opts">
      <div class="toggle-row">
        <span class="opt-name">
          <MapPin size={16} aria-hidden="true" />{t("privacy.location")}<span class="opt-n">
            {gpsCount}
          </span>
        </span>
        <ToggleSwitch bind:checked={$stripGps} label={t("privacy.stripGpsToggleLabel")} />
      </div>
      <div class="toggle-row">
        <span class="opt-name">
          <Camera size={16} aria-hidden="true" />{t("privacy.device")}<span class="opt-n">
            {deviceCount}
          </span>
        </span>
        <ToggleSwitch bind:checked={$stripDevice} label={t("privacy.stripDeviceToggleLabel")} />
      </div>
      <div class="toggle-row">
        <span class="opt-name">
          <Calendar size={16} aria-hidden="true" />{t("privacy.date")}<span class="opt-n">
            {datetimeCount}
          </span>
        </span>
        <ToggleSwitch bind:checked={$stripDatetime} label={t("privacy.stripDatetimeToggleLabel")} />
      </div>
      <div class="toggle-row">
        <span class="opt-name">
          <User size={16} aria-hidden="true" />{t("privacy.author")}<span class="opt-n">
            {authorCount}
          </span>
        </span>
        <ToggleSwitch bind:checked={$stripAuthor} label={t("privacy.stripAuthorToggleLabel")} />
      </div>
    </div>
    <span class="control-hint thumb-note">
      <Seal size={12} variant="check" />{t("privacy.thumbNote")}
    </span>
  </div>

  <details class="more">
    <summary>{t("common.moreOptions")} <ChevronDown size={16} /></summary>
    <div class="more-body">
      <div class="control-group">
        <span class="label">{t("common.outputLabel")}</span>
        <button class="output-btn" onclick={handleBrowseOutputDir}>
          <FolderOpen size={16} />
          {$resolvedOutputDir?.split(/[\\/]/).pop() ?? t("common.sameFolderAsPhotos")}
        </button>
        <span class="control-hint">{t("privacy.copyNote")}</span>
      </div>
    </div>
  </details>
  {#if savesIntoSyncedFolder}
    <span class="control-hint">{t("cloud.syncedOutputHint")}</span>
  {/if}
</ToolShell>

<PrivacyToast visible={showToast} message={toastMessage} />

<style>
  .explain {
    display: flex;
    flex-wrap: wrap;
    justify-content: center;
    gap: 8px;
    margin-top: 8px;
    list-style: none;
  }

  .explain li {
    display: inline-flex;
    align-items: center;
    gap: 8px;
    padding: 4px 12px 4px 4px;
    border-radius: 999px;
    background: var(--surface-2);
    color: var(--text-secondary);
    font-size: 13px;
  }

  .explain b {
    color: var(--text-primary);
    font-weight: 700;
  }

  .ex-ico {
    display: flex;
    align-items: center;
    justify-content: center;
    width: 28px;
    height: 28px;
    border-radius: 999px;
    background: var(--bg-solid);
    color: var(--text-primary);
  }

  .verdict {
    display: flex;
    align-items: center;
    gap: 12px;
    padding: 12px 16px;
    border-radius: var(--radius-lg);
    background: var(--warning-bg);
  }

  .verdict.none {
    background: var(--accent-subtle);
  }

  .v-ico {
    display: flex;
    flex-shrink: 0;
    align-items: center;
    justify-content: center;
    width: 36px;
    height: 36px;
    border-radius: var(--radius-md);
    background: var(--bg-solid);
    color: var(--warning-text);
  }

  .v-title {
    color: var(--text-primary);
    font-size: 15px;
    font-weight: 700;
    line-height: 1.3;
    letter-spacing: -0.02em;
    font-variant-numeric: tabular-nums;
  }

  .v-sub {
    color: var(--text-secondary);
    font-size: 13px;
    font-variant-numeric: tabular-nums;
  }

  .chips {
    display: inline-flex;
    flex-wrap: wrap;
    gap: 4px;
    margin-top: 2px;
  }

  .chip {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    max-width: 220px;
    padding: 0 8px 0 4px;
    border-radius: 999px;
    background: color-mix(in oklch, var(--chip-color) 14%, transparent);
    color: var(--text-secondary);
    font-size: 12px;
    font-weight: 550;
    white-space: nowrap;
  }

  .chip-text {
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .chip :global(svg) {
    flex-shrink: 0;
    color: var(--chip-ink);
  }

  .chip--gps {
    --chip-color: var(--cat-amber);
    --chip-ink: var(--cat-amber-text);
  }

  .chip--device {
    --chip-color: var(--cat-violet);
    --chip-ink: var(--cat-violet-text);
  }

  .chip--date {
    --chip-color: var(--cat-blue);
    --chip-ink: var(--cat-blue-text);
  }

  .chip--author {
    --chip-color: var(--cat-pink);
    --chip-ink: var(--cat-pink-text);
  }

  .chip--technical {
    --chip-color: var(--cat-cyan);
    --chip-ink: var(--cat-cyan-text);
  }

  /* Removed: struck through and greyed, so the change never relies on colour alone. */
  .chip.removed {
    background: var(--surface-2);
    color: var(--text-muted);
  }

  .chip.removed .chip-text {
    text-decoration: line-through;
  }

  .chip.removed :global(svg) {
    color: var(--text-muted);
  }

  .opts {
    display: flex;
    flex-direction: column;
    gap: 4px;
  }

  .opt-name {
    display: inline-flex;
    align-items: center;
    gap: 8px;
    color: var(--text-primary);
    font-size: 13px;
    font-weight: 600;
  }

  .opt-name :global(svg) {
    flex-shrink: 0;
    color: var(--text-secondary);
  }

  .opt-n {
    min-width: 24px;
    padding: 0 8px;
    border-radius: 999px;
    background: var(--surface-2);
    color: var(--text-secondary);
    font-size: 11px;
    font-weight: 700;
    line-height: 20px;
    text-align: center;
    font-variant-numeric: tabular-nums;
  }

  .thumb-note {
    display: flex;
    align-items: flex-start;
    gap: 8px;
  }

  .removed-row {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 8px;
    margin-top: 4px;
  }

  .removed-label {
    color: var(--text-secondary);
    font-size: 13px;
    font-weight: 600;
  }

  .removed-chip {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    padding: 0 8px;
    border-radius: 999px;
    background: var(--accent-subtle);
    color: var(--accent-text);
    font-size: 12px;
    font-weight: 650;
  }
</style>
