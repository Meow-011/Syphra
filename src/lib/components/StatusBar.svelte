<script lang="ts">
  import { formatSpeed } from "../format";
  import { jobs } from "../jobs.svelte";
  import { tools } from "../tools.svelte";
  import Icon from "./Icon.svelte";
  import type { SettingsTab } from "./SettingsDialog.svelte";

  let {
    version,
    onOpenSettings,
  }: {
    /** Syphra's own version, once known. */
    version: string | null;
    onOpenSettings: (tab: SettingsTab) => void;
  } = $props();

  const running = $derived(jobs.items.filter((v) => v.job.status === "running"));

  /** Total speed, only when every running download is in the list (so none is left out). */
  const speed = $derived.by(() => {
    if (!jobs.counts.running || running.length !== jobs.counts.running) return null;
    const total = running.reduce((sum, v) => sum + (v.progress?.speed ?? 0), 0);
    return total > 0 ? total : null;
  });

  const activity = $derived.by(() => {
    const { running: now, queued, paused } = jobs.counts;
    const parts = [
      now ? `${now} downloading` : null,
      now && speed ? formatSpeed(speed) : null,
      queued ? `${queued} waiting` : null,
      paused ? `${paused} paused` : null,
    ].filter(Boolean);
    return parts.length ? parts.join(" · ") : "No downloads running";
  });

  const ytDlp = $derived.by(() => {
    const status = tools.report?.ytDlp;
    if (!status) return null;
    return status.found && status.version ? `yt-dlp ${status.version}` : "yt-dlp not installed";
  });

  const versions = $derived([version ? `Syphra ${version}` : null, ytDlp].filter(Boolean).join(" · "));
  const mod = $derived(tools.os === "macos" ? "⌘" : "Ctrl");
  const undoCount = $derived(jobs.undo?.ids.length ?? 0);
</script>

<footer class="statusbar">
  <div class="inner">
    <p class="activity num">
      <span class={["light", { on: jobs.counts.running > 0 }]} aria-hidden="true"></span>
      {activity}
    </p>
    <!-- What just happened, for a few seconds, in place of the versions. -->
    <div class="message" role="status">
      {#if jobs.undo}
        <p class="said">
          <span class="said-text">
            {#if undoCount === 1 && jobs.undo.title}
              Removed “{jobs.undo.title}”
            {:else}
              Removed <span class="num">{undoCount}</span> downloads
            {/if}
          </span>
          <button type="button" class="text-link link undo" onclick={() => jobs.undoRemove()} title="{mod}+Z">
            Undo
          </button>
        </p>
      {:else if jobs.notice}
        <p class="said"><Icon name="check" size={13} /> {jobs.notice}</p>
      {/if}
    </div>
    {#if versions && !jobs.undo && !jobs.notice}
      <p class="versions num">{versions}</p>
    {/if}
    <span class="spacer"></span>
    <p class="rights">
      <Icon name="shield" size={13} />
      Download only what you have the rights to
    </p>
    <nav class="links" aria-label="Help and legal">
      <button type="button" class="text-link link" onclick={() => onOpenSettings("help")}>Help</button>
      <button type="button" class="text-link link" onclick={() => onOpenSettings("legal")}>Legal & privacy</button>
    </nav>
  </div>
</footer>

<style>
  /* A thin bar at the bottom: what is downloading, the versions, help and legal. */
  .statusbar {
    flex: none;
    position: sticky;
    bottom: 0;
    z-index: 10;
    border-top: 1px solid var(--hairline);
    background: var(--bg);
    color: var(--muted);
    font-size: 12px;
  }

  .inner {
    max-width: var(--page);
    height: 32px;
    margin: 0 auto;
    padding: 0 20px;
    display: flex;
    align-items: center;
    gap: 16px;
    white-space: nowrap;
  }

  .activity {
    display: flex;
    align-items: center;
    gap: 8px;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    color: var(--text-2);
  }

  .light {
    flex: none;
    width: 7px;
    height: 7px;
    border-radius: 50%;
    background: var(--border-hover);
  }

  .light.on {
    background: var(--accent);
  }

  .versions {
    padding-left: 16px;
    border-left: 1px solid var(--hairline);
    line-height: 14px;
  }

  /* A box of its own (not display: contents), so screen readers keep its role. */
  .message {
    display: flex;
    min-width: 0;
  }

  /* "Removed ... Undo": plain text on the bar, set off by the same rule as the versions. */
  .said {
    display: flex;
    align-items: center;
    gap: 10px;
    min-width: 0;
    padding-left: 16px;
    border-left: 1px solid var(--hairline);
    line-height: 14px;
    color: var(--text-2);
  }

  .said :global(svg) {
    flex: none;
    color: var(--ok);
  }

  .said-text {
    min-width: 0;
    max-width: 420px;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .undo {
    flex: none;
    font-weight: 600;
  }

  .spacer {
    flex: 1;
  }

  .rights {
    display: flex;
    align-items: center;
    gap: 6px;
  }

  .rights :global(svg) {
    flex: none;
    color: var(--subtle);
  }

  .links {
    display: flex;
    gap: 14px;
  }

  /* Blood red like the scrollbars, brighter when touched. */
  .link {
    color: var(--blood);
    font-size: 12px;
  }

  .link:hover {
    color: var(--blood-hover);
  }

  .link:active {
    color: var(--blood-active);
  }

  @media (max-width: 1100px) {
    .rights {
      display: none;
    }
  }

  @media (max-width: 680px) {
    .versions {
      display: none;
    }
  }

  @media (max-width: 820px) {
    .inner {
      padding: 0 16px;
    }
  }
</style>
