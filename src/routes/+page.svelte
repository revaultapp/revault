<script lang="ts">
  import { activePage } from "#lib/stores/nav.ts";
  import DashboardPage from "#lib/components/DashboardPage.svelte";
  import SettingsPage from "#lib/components/SettingsPage.svelte";
  import ToolsPage from "#lib/components/ToolsPage.svelte";
  import PrivacyPage from "#lib/components/PrivacyPage.svelte";
  import AnalyzePage from "#lib/components/AnalyzePage.svelte";
  import VideoPage from "#lib/components/VideoPage.svelte";
  import PdfPage from "#lib/components/PdfPage.svelte";
</script>

{#if $activePage === "dashboard"}
  <DashboardPage />
{:else if $activePage === "optimize"}
  <ToolsPage />
{:else if $activePage === "duplicates"}
  <AnalyzePage />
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
