<script lang="ts">
  import { activePage } from "#lib/shared/nav.ts";
  import DashboardPage from "#lib/features/dashboard/DashboardPage.svelte";
  import SettingsPage from "#lib/features/settings/SettingsPage.svelte";
  import OptimizePage from "#lib/features/optimize/OptimizePage.svelte";
  import PrivacyPage from "#lib/features/privacy/PrivacyPage.svelte";
  import DuplicatesPage from "#lib/features/duplicates/DuplicatesPage.svelte";
  import VideoPage from "#lib/features/video/VideoPage.svelte";
  import PdfPage from "#lib/features/pdf/PdfPage.svelte";
</script>

{#if $activePage === "dashboard"}
  <DashboardPage />
{:else if $activePage === "optimize"}
  <OptimizePage />
{:else if $activePage === "duplicates"}
  <DuplicatesPage />
{:else if $activePage === "privacy"}
  <PrivacyPage />
{:else if $activePage === "video"}
  <VideoPage />
{:else if $activePage === "pdf"}
  <PdfPage />
{:else if $activePage === "settings"}
  <SettingsPage />
{:else}
  <div class="placeholder">
    <p>This section is not yet available.</p>
    <span>Coming soon</span>
  </div>
{/if}

<style>
  .placeholder {
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 8px;
    min-height: 100%;
  }

  .placeholder p {
    font-size: 15px;
    font-weight: 500;
    color: var(--text-primary);
  }

  .placeholder span {
    font-size: 12px;
    color: var(--navy);
    background: var(--navy-bg);
    padding: 4px 12px;
    border-radius: 6px;
  }
</style>
