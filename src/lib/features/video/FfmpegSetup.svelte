<script lang="ts">
  import { Film, Shield, Download, Zap, Wifi, CircleAlert } from "@lucide/svelte";
  import { errorMessage } from "#lib/ipc/index.ts";
  import { formatBytes } from "#lib/shared/utils.ts";
  import { t } from "#lib/shared/locale.svelte.ts";
  import { ffmpegStatus, ffmpegDownloadProgress, downloadFfmpeg } from "./video.ts";

  let downloadError = $state<string | null>(null);

  async function handleDownload() {
    downloadError = null;
    try {
      await downloadFfmpeg();
    } catch (e) {
      downloadError = errorMessage(e);
    }
  }
</script>

{#if $ffmpegStatus === "checking"}
  <div class="ffmpeg-state">
    <div class="checking-icon">
      <Film size={40} color="var(--accent)" />
      <div class="spinner"></div>
    </div>
  </div>
{:else if $ffmpegStatus === "needs_download"}
  <div class="ffmpeg-state">
    <div class="download-hero" role="region" aria-label={t("video.ffmpegSetupAriaLabel")}>
      <div class="hero-icon">
        <div class="icon-glow"></div>
        <Film size={48} color="var(--accent)" />
      </div>
      <h2>{t("video.unlockHeroTitle")}</h2>
      <p class="subtitle">
        {t("video.ffmpegNeedLine1")}<br />
        {t("video.ffmpegNeedLine2")}
      </p>
      <div class="trust-grid">
        <div class="trust-item">
          <Shield size={16} color="var(--accent)" />
          <span>{t("video.trustPrivate")}</span>
        </div>
        <div class="trust-item">
          <Wifi size={16} color="var(--accent)" />
          <span>{t("video.trustOffline")}</span>
        </div>
        <div class="trust-item">
          <Zap size={16} color="var(--accent)" />
          <span>{t("video.trustIndustry")}</span>
        </div>
      </div>
      {#if downloadError}
        <div class="download-error" role="alert">
          <CircleAlert size={14} />
          <span>{t("video.downloadErrorMessage")}</span>
        </div>
      {/if}
      <button class="btn-download" onclick={handleDownload}>
        <Download size={18} />
        {t("video.downloadButton")}
      </button>
      <p class="fine-print">{t("video.downloadFinePrint")}</p>
    </div>
  </div>
{:else if $ffmpegStatus === "downloading"}
  <div class="ffmpeg-state">
    <div
      class="download-progress-view"
      role="region"
      aria-label={t("video.downloadingAriaLabel")}
      aria-live="polite"
    >
      <div class="hero-icon downloading">
        <div class="icon-glow pulse"></div>
        <Film size={48} color="var(--accent)" />
      </div>
      <h2>{t("video.preparingTitle")}</h2>
      <p class="subtitle">{t("video.preparingSubtitle")}</p>
      <div class="big-progress-wrap">
        <div
          class="big-progress-track"
          role="progressbar"
          aria-valuenow={Math.round($ffmpegDownloadProgress.percent)}
          aria-valuemin={0}
          aria-valuemax={100}
        >
          <div
            class="big-progress-fill"
            style="transform: scaleX({$ffmpegDownloadProgress.percent / 100})"
          >
            <div class="progress-shine"></div>
          </div>
        </div>
        <div class="progress-meta">
          <span>
            {formatBytes($ffmpegDownloadProgress.downloaded)} / {formatBytes(
              $ffmpegDownloadProgress.total,
            )}
          </span>
          <span>{Math.round($ffmpegDownloadProgress.percent)}%</span>
        </div>
      </div>
    </div>
  </div>
{/if}

<style>
  /* ── FFmpeg state container ── */
  .ffmpeg-state {
    height: 100%;
    padding: 28px;
    display: flex;
    align-items: center;
    justify-content: center;
  }

  /* ── Checking spinner ── */
  .checking-icon {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 16px;
  }

  .spinner {
    width: 20px;
    height: 20px;
    border: 2px solid var(--border);
    border-top-color: var(--accent);
    border-radius: 50%;
    animation: spin 0.8s linear infinite;
  }

  @keyframes spin {
    to {
      transform: rotate(360deg);
    }
  }

  /* ── Hero icon ── */
  .hero-icon {
    position: relative;
    width: 80px;
    height: 80px;
    display: flex;
    align-items: center;
    justify-content: center;
    margin: 0 auto 28px;
  }

  .icon-glow {
    position: absolute;
    inset: -12px;
    border-radius: 50%;
    background: radial-gradient(circle, var(--accent-glow) 0%, transparent 70%);
  }

  .icon-glow.pulse {
    animation: pulse-glow 2s ease-in-out infinite;
  }

  @keyframes pulse-glow {
    0%,
    100% {
      opacity: 0.6;
      transform: scale(1);
    }
    50% {
      opacity: 1;
      transform: scale(1.12);
    }
  }

  /* ── Download hero ── */
  .download-hero {
    max-width: 420px;
    text-align: center;
  }

  .download-hero h2 {
    font-size: 22px;
    font-weight: 700;
    color: var(--text-primary);
    letter-spacing: -0.02em;
    margin: 0 0 10px;
  }

  .subtitle {
    font-size: 14px;
    color: var(--text-muted);
    line-height: 1.6;
    margin: 0 0 28px;
  }

  .trust-grid {
    display: flex;
    flex-direction: column;
    gap: 8px;
    margin-bottom: 28px;
    text-align: left;
  }

  .trust-item {
    display: flex;
    align-items: center;
    gap: 12px;
    font-size: 13px;
    color: var(--text-secondary);
    background: var(--bg-card);
    border: 1px solid var(--border);
    border-radius: var(--radius-sm);
    padding: 12px 16px;
    transition: border-color 0.2s ease;
  }

  .trust-item:hover {
    border-color: var(--accent-glow);
  }

  .download-error {
    display: flex;
    align-items: center;
    justify-content: center;
    gap: 8px;
    margin-bottom: 16px;
    padding: 10px 16px;
    font-size: 13px;
    color: var(--danger);
    background: var(--danger-bg);
    border-radius: var(--radius-sm);
  }

  .btn-download {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    gap: 8px;
    width: 100%;
    padding: 14px 28px;
    background: var(--accent);
    color: var(--text-on-accent);
    border: none;
    border-radius: var(--radius-sm);
    font-size: 15px;
    font-weight: 600;
    cursor: pointer;
    transition:
      opacity 0.15s ease,
      transform 0.15s ease;
  }

  .btn-download:hover {
    opacity: 0.92;
    transform: translateY(-1px);
  }
  .btn-download:active {
    transform: translateY(0) scale(0.98);
  }

  .fine-print {
    font-size: 12px;
    color: var(--text-muted);
    margin-top: 12px;
  }

  /* ── Download progress view ── */
  .download-progress-view {
    max-width: 380px;
    width: 100%;
    text-align: center;
  }

  .download-progress-view h2 {
    font-size: 20px;
    font-weight: 700;
    color: var(--text-primary);
    letter-spacing: -0.02em;
    margin: 0 0 8px;
  }

  .big-progress-wrap {
    margin-top: 32px;
  }

  .big-progress-track {
    height: 8px;
    background: var(--navy-bg);
    border-radius: 4px;
    overflow: hidden;
  }

  .big-progress-fill {
    height: 100%;
    width: 100%;
    background: var(--accent);
    border-radius: 4px;
    position: relative;
    overflow: hidden;
    transform-origin: left;
    transition: transform 0.3s ease;
  }

  .progress-shine {
    position: absolute;
    top: 0;
    right: 0;
    bottom: 0;
    width: 60px;
    background: linear-gradient(90deg, transparent, rgba(255, 255, 255, 0.25), transparent);
    animation: shine 1.5s ease-in-out infinite;
  }

  @keyframes shine {
    0% {
      transform: translateX(-100px);
    }
    100% {
      transform: translateX(100px);
    }
  }

  .progress-meta {
    display: flex;
    justify-content: space-between;
    font-size: 12px;
    color: var(--text-muted);
    margin-top: 8px;
    font-variant-numeric: tabular-nums;
  }

  @media (prefers-reduced-motion: reduce) {
    .spinner,
    .icon-glow.pulse,
    .progress-shine {
      animation: none;
    }
    .big-progress-fill,
    .btn-download {
      transition: none;
    }
  }
</style>
