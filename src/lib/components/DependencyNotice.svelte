<script lang="ts">
  import { formatBytes } from "../format";
  import { toolText } from "../messages";
  import { tools } from "../tools.svelte";
  import { ui } from "../ui.svelte";
  import ErrorBox from "./ErrorBox.svelte";
  import Icon from "./Icon.svelte";


  const report = $derived(tools.report);
  const missing = $derived(tools.missing);
  const autoInstallable = $derived(missing.filter((t) => tools.installable(t)));
  const manualOnly = $derived(missing.filter((t) => !tools.installable(t)));
  const required = $derived(tools.missingRequired);
  const progressText = $derived.by(() => {
    const state = tools.installing;
    if (!state) return "";
    const name = toolText[state.tool].name;
    const p = state.progress;
    if (p?.stage === "downloading") {
      return `Downloading ${name} ${formatBytes(p.received)}${p.total ? ` / ${formatBytes(p.total)}` : ""}`;
    }
    if (p?.stage === "verifying") return `Checking ${name} with SHA-256…`;
    if (p?.stage === "extracting" || p?.stage === "installing") return `Installing ${name}…`;
    return `Starting to install ${name}…`;
  });
  /** What screen readers announce: each step once, not every byte count. */
  const stepText = $derived.by(() => {
    const state = tools.installing;
    if (state?.progress?.stage === "downloading") return `Downloading ${toolText[state.tool].name}…`;
    return progressText;
  });
</script>

{#if report && (missing.length || report.ytDlpOutdated)}
  <div class={["notice", required.length ? "danger" : "warn"]}>
    <p class="sr-only" role="status">{stepText}</p>
    <Icon name="alert" size={18} class="icon" />
    <div class="body">
      {#if required.length}
        <p class="title">
          <span class="label">Can't download yet</span>
          Missing {required.map((t) => toolText[t].name).join(" and ")}
        </p>
      {:else if missing.includes("deno")}
        <p class="title">Deno not found</p>
        <p class="text">
          yt-dlp uses Deno for YouTube. Without it, some videos may not download, or only in low quality.
        </p>
      {:else}
        <p class="title">yt-dlp {report.ytDlp.version} is too old</p>
        <p class="text">Many YouTube videos won't download. Update to the latest version.</p>
      {/if}

      {#if tools.installing}
        <p class="progress" aria-hidden="true"><Icon name="refresh" size={14} class="spin" /> {progressText}</p>
      {:else if autoInstallable.length}
        <p class="text">
          Syphra can install {autoInstallable.length === 1 ? "it" : "them"} for you from the official GitHub releases,
          checked with SHA-256 before use.
        </p>
      {/if}
      {#if manualOnly.length}
        <p class="text">
          There's no ready-made {manualOnly.map((t) => toolText[t].name).join(" or ")} for this system. Install
          {manualOnly.length === 1 ? "it" : "them"} with your system's package manager, then check again.
        </p>
      {/if}
      {#if tools.installError}
        <ErrorBox error={tools.installError.error} label="Install failed" variant="compact" />
      {/if}

      <div class="actions">
        {#if autoInstallable.length && !tools.installing}
          <button type="button" class="btn btn-primary btn-sm" onclick={() => tools.installMissing()}>
            <Icon name="download" size={14} />
            Install {autoInstallable.map((t) => toolText[t].name).join(", ")}
          </button>
        {:else if report.ytDlpOutdated && !missing.length && !tools.installing}
          <button
            type="button"
            class="btn btn-primary btn-sm"
            onclick={() => tools.install("ytDlp")}
            disabled={tools.busy != null}
            title={tools.busy ?? ""}
          >
            <Icon name="arrowUp" size={14} /> Update yt-dlp
          </button>
        {/if}
        {#if tools.installing}
          <button type="button" class="btn btn-sm" onclick={() => tools.cancelInstall()}>Cancel</button>
        {:else}
          <button type="button" class="btn btn-sm" onclick={() => tools.refresh()} disabled={tools.loading}>
            <Icon name="refresh" size={14} class={tools.loading ? "spin" : ""} /> Check again
          </button>
        {/if}
        <button type="button" class="btn btn-sm btn-ghost" onclick={() => ui.openSettings("tools")}>Details</button>
      </div>
    </div>
  </div>
{/if}

<style>
  .notice {
    display: flex;
    gap: 12px;
    padding: 14px 16px;
    border: 1px solid;
    border-radius: var(--radius-lg);
  }

  .notice :global(.icon) {
    flex: none;
    margin-top: 3px;
  }

  .body {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 4px;
  }

  .danger {
    border-color: var(--danger-border);
    background: var(--danger-soft);
  }

  .danger :global(.icon),
  .label {
    color: var(--danger);
  }

  .warn {
    border-color: var(--warn-border);
    background: var(--warn-soft);
  }

  .warn :global(.icon) {
    color: var(--warn);
  }

  .title {
    display: flex;
    flex-wrap: wrap;
    gap: 0 8px;
    font-weight: 600;
  }

  .text {
    color: var(--text-2);
  }

  .progress {
    display: flex;
    align-items: center;
    gap: 6px;
    color: var(--text-2);
  }

  .actions {
    display: flex;
    gap: 6px;
    margin-top: 6px;
    flex-wrap: wrap;
  }
</style>
