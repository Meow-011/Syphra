<script lang="ts">
  // The Settings dialog: its tabs, and the errors of what was done in them. Each
  // tab is its own panel; the shared look of their forms is in app.css (.settings-pane).
  import { api, toSyphraError } from "../api";
  import { app } from "../app.svelte";
  import type { SyphraError } from "../bindings/SyphraError";
  import { settings } from "../settings.svelte";
  import { tools } from "../tools.svelte";
  import { type SettingsTab, ui } from "../ui.svelte";
  import AboutPanel from "./AboutPanel.svelte";
  import ErrorBox from "./ErrorBox.svelte";
  import GeneralPanel from "./GeneralPanel.svelte";
  import HelpPanel from "./HelpPanel.svelte";
  import Icon, { type IconName } from "./Icon.svelte";
  import LegalPanel from "./LegalPanel.svelte";
  import NetworkPanel from "./NetworkPanel.svelte";
  import ToolsPanel from "./ToolsPanel.svelte";

  const TABS: { id: SettingsTab; label: string; icon: IconName }[] = [
    { id: "general", label: "General", icon: "sliders" },
    { id: "tools", label: "Tools", icon: "wrench" },
    { id: "network", label: "Network & cookies", icon: "globe" },
    { id: "help", label: "Help", icon: "help" },
    { id: "legal", label: "Legal & privacy", icon: "scale" },
    { id: "about", label: "About", icon: "info" },
  ];

  let dialog = $state<HTMLDialogElement>();
  let content = $state<HTMLDivElement>();
  /** What went wrong with an action in a tab, such as a folder that wouldn't open. */
  let localError = $state<SyphraError | null>(null);

  $effect(() => {
    if (!dialog) return;
    if (ui.settingsOpen && !dialog.open) {
      dialog.showModal();
      localError = null;
      if (!app.info) void app.load();
    } else if (!ui.settingsOpen && dialog.open) {
      dialog.close();
    }
  });

  // Each tab starts at its top, not where the previous one was scrolled to, and
  // without the error of something done in the previous one.
  $effect(() => {
    void ui.settingsTab;
    localError = null;
    if (content) content.scrollTop = 0;
  });

  // Errors show at the top of the tab: one that appears is scrolled to, from
  // wherever the button that failed was.
  let errorShown = false;
  $effect(() => {
    const shown = Boolean(localError || settings.error);
    if (shown && !errorShown && content) content.scrollTop = 0;
    errorShown = shown;
  });

  /** Run an action from a tab; its error shows at the top of the dialog. */
  async function attempt(action: () => Promise<unknown>): Promise<void> {
    localError = null;
    try {
      await action();
    } catch (error) {
      localError = toSyphraError(error);
    }
  }

  function openLogs() {
    const dir = app.info?.logDir;
    if (dir) void attempt(() => api.openFolder(dir));
  }

  function reportProblem() {
    void attempt(() => api.openBugReport(tools.report?.ytDlp.version ?? null));
  }
</script>

<dialog
  bind:this={dialog}
  class="settings"
  aria-labelledby="settings-title"
  onclose={() => (ui.settingsOpen = false)}
  onclick={(e) => e.target === dialog && (ui.settingsOpen = false)}
>
  <header>
    <h2 id="settings-title">Settings</h2>
    <button type="button" class="btn btn-ghost btn-icon btn-sm" onclick={() => (ui.settingsOpen = false)} aria-label="Close">
      <Icon name="close" />
    </button>
  </header>

  <div class="layout">
    <nav aria-label="Settings sections">
      {#each TABS as t (t.id)}
        <button
          type="button"
          class={["tab", { selected: ui.settingsTab === t.id }]}
          aria-current={ui.settingsTab === t.id ? "page" : undefined}
          onclick={() => (ui.settingsTab = t.id)}
        >
          <Icon name={t.icon} size={15} class="tab-icon" />
          {t.label}
        </button>
      {/each}
    </nav>

    <div class="content" bind:this={content}>
      {#if settings.error}
        <ErrorBox error={settings.error} label="Couldn't save" variant="compact" />
      {/if}
      {#if localError}
        <ErrorBox error={localError} variant="compact" />
      {/if}

      {#if ui.settingsTab === "help"}
        <HelpPanel onOpenLogs={openLogs} onReport={reportProblem} />
      {:else if ui.settingsTab === "legal"}
        <LegalPanel />
      {:else if !settings.value}
        <p class="muted">Loading…</p>
      {:else if ui.settingsTab === "general"}
        <GeneralPanel {attempt} />
      {:else if ui.settingsTab === "tools"}
        <ToolsPanel />
      {:else if ui.settingsTab === "network"}
        <NetworkPanel {attempt} />
      {:else if ui.settingsTab === "about"}
        <AboutPanel {attempt} />
      {/if}
    </div>
  </div>
</dialog>

<style>
  .settings {
    width: min(880px, calc(100vw - 32px));
    height: min(720px, calc(100vh - 32px));
  }

  .settings[open] {
    display: flex;
    flex-direction: column;
  }

  header {
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding: 10px 12px 10px 18px;
    border-bottom: 1px solid var(--hairline);
  }

  header h2 {
    font-size: 16px;
    font-weight: 600;
  }

  .layout {
    flex: 1;
    min-height: 0;
    display: flex;
  }

  nav {
    flex: none;
    width: 196px;
    padding: 10px;
    border-right: 1px solid var(--hairline);
    display: flex;
    flex-direction: column;
    gap: 2px;
  }

  .tab {
    display: flex;
    align-items: center;
    gap: 9px;
    height: 36px;
    padding: 0 10px;
    border: 0;
    border-radius: var(--radius-sm);
    background: transparent;
    color: var(--muted);
    text-align: left;
    cursor: pointer;
  }

  .tab:hover {
    background: var(--field);
    color: var(--text);
  }

  .tab.selected {
    background: var(--field);
    color: var(--text);
    font-weight: 600;
  }

  .tab.selected :global(.tab-icon) {
    color: var(--accent-text);
  }

  .content {
    flex: 1;
    min-width: 0;
    overflow-y: auto;
    padding: 18px 22px 22px;
    display: flex;
    flex-direction: column;
    gap: 20px;
  }

  @media (max-width: 640px) {
    nav {
      width: 150px;
    }
  }
</style>
