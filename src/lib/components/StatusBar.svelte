<script lang="ts">
  import { app } from "../app.svelte";
  import { formatSpeed } from "../format";
  import { isLiveJob, isRecording, jobs } from "../jobs.svelte";
  import { historyProblemText, plural } from "../messages";
  import { shortcut } from "../platform";
  import { tools } from "../tools.svelte";
  import { ui } from "../ui.svelte";
  import Icon from "./Icon.svelte";

  const running = $derived(jobs.items.filter((v) => v.job.status === "running"));

  /** Total speed, only when every running download is in the list (so none is left out). */
  const speed = $derived.by(() => {
    if (!jobs.counts.running || running.length !== jobs.counts.running) return null;
    const total = running.reduce((sum, v) => sum + (v.progress?.speed ?? 0), 0);
    return total > 0 ? total : null;
  });

  const activity = $derived.by(() => {
    const { running: now, queued, paused } = jobs.counts;
    // Of the running ones listed: live recordings under way, and ones still
    // waiting for their stream to start (they count as waiting).
    const recording = running.filter(isRecording).length;
    const forStream = running.filter((v) => isLiveJob(v.job) && !isRecording(v)).length;
    const downloading = Math.max(0, now - recording - forStream);
    const waiting = queued + forStream;
    const parts = [
      recording ? `${recording} ${plural(recording, "recording")}` : null,
      downloading ? `${downloading} downloading` : null,
      downloading && speed ? formatSpeed(speed) : null,
      waiting ? `${waiting} waiting` : null,
      paused ? `${paused} paused` : null,
    ].filter(Boolean);
    return parts.length ? parts.join(" · ") : "No downloads running";
  });

  /** What updating would do to what's running: downloads pause, recordings are
   *  stopped and saved. */
  const updateCost = $derived.by(() => {
    const recording = running.filter(isRecording).length;
    const others = Math.max(0, jobs.counts.running - recording);
    const parts = [
      recording ? `${recording} ${plural(recording, "recording")} will stop and be saved` : null,
      others ? `${others} ${plural(others, "download")} will pause` : null,
    ].filter(Boolean);
    return `${parts.join(", and ")} while Syphra updates`;
  });

  const ytDlp = $derived.by(() => {
    const status = tools.report?.ytDlp;
    if (!status) return null;
    return status.found && status.version ? `yt-dlp ${status.version}` : "yt-dlp not installed";
  });

  const history = $derived.by(() => {
    const problem = app.info?.historyProblem;
    return problem && !app.historyHidden ? historyProblemText(problem) : null;
  });

  const version = $derived(app.info?.version);
  const versions = $derived([version ? `Syphra ${version}` : null, ytDlp].filter(Boolean).join(" · "));
  const undoCount = $derived(jobs.undo?.ids.length ?? 0);

  function getUpdate(): void {
    app.openReleasesPage().catch((error) => console.error("couldn't open the release page", error));
  }

  function startUpdate(): void {
    app.requestUpdate(jobs.counts.running);
  }

  /** Put the notice (or the failed update's) away until Syphra starts again. */
  function hideUpdate(): void {
    app.installError = null;
    app.updateHidden = true;
  }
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
          <button type="button" class="text-link link undo" onclick={() => jobs.undoRemove()} title={shortcut("Z")}>
            Undo
          </button>
        </p>
      {:else if jobs.notice}
        <p class="said"><Icon name={jobs.noticeIcon} size={13} /> {jobs.notice}</p>
      {/if}
    </div>
    {#if app.update && app.updateStep !== "idle"}
      <!-- Updating comes before everything else here, so the question is seen. -->
      <p class="update">
        {#if app.updateStep === "confirm"}
          <Icon name="arrowUp" size={13} />
          <span class="update-text num">{updateCost}</span>
          <button type="button" class="text-link link strong" onclick={() => app.installUpdate()}>Update now</button>
          <button type="button" class="text-link link" onclick={() => app.cancelUpdate()}>Not now</button>
        {:else if app.updateStep === "working"}
          <Icon name="refresh" size={13} class="spin" />
          <span class="update-text">
            {app.updateActivity} Syphra <span class="num">{app.update.version}</span>{#if app.updateAmount}
              {" · "}<span class="num">{app.updateAmount}</span>{:else}…{/if}
          </span>
          {#if app.updateCancellable}
            <button type="button" class="text-link link" onclick={() => app.cancelUpdate()}>Cancel</button>
          {/if}
        {:else}
          <Icon name="refresh" size={13} class="spin" />
          <span class="update-text">Restarting Syphra…</span>
        {/if}
      </p>
    {:else if !jobs.undo && !jobs.notice}
      <!-- A problem with the history first, then a newer Syphra, take the
           versions' place until they're put away. -->
      {#if history}
        <p class="update">
          <Icon name="alert" size={13} />
          <span class="update-text" title={history.more}>{history.text}</span>
          <button
            type="button"
            class="hide"
            onclick={() => (app.historyHidden = true)}
            aria-label="Hide until Syphra starts again"
            title="Hide until Syphra starts again"
          >
            <Icon name="close" size={12} />
          </button>
        </p>
      {:else if app.update && app.installError && !app.updateHidden}
        <p class="update">
          <Icon name="alert" size={13} />
          <span class="update-text" title={app.installErrorText}>Couldn't update Syphra</span>
          {#if app.installError.code !== "unsupportedPlatform"}
            <button type="button" class="text-link link" onclick={startUpdate}>Try again</button>
          {/if}
          <button type="button" class="text-link link" onclick={getUpdate} title="Opens the release page in your browser">
            Get it
          </button>
          <button
            type="button"
            class="hide"
            onclick={hideUpdate}
            aria-label="Hide until Syphra starts again"
            title="Hide until Syphra starts again"
          >
            <Icon name="close" size={12} />
          </button>
        </p>
      {:else if app.update && !app.updateHidden}
        <p class="update">
          <Icon name="arrowUp" size={13} />
          <span class="update-text">Syphra <span class="num">{app.update.version}</span> is available</span>
          {#if app.update.installable}
            <button
              type="button"
              class="text-link link"
              onclick={startUpdate}
              title="Downloads and installs it, then opens the new version"
            >
              Update
            </button>
          {:else}
            <button type="button" class="text-link link" onclick={getUpdate} title="Opens the release page in your browser">
              Get it
            </button>
          {/if}
          <button
            type="button"
            class="hide"
            onclick={hideUpdate}
            aria-label="Hide until Syphra starts again"
            title="Hide until Syphra starts again"
          >
            <Icon name="close" size={12} />
          </button>
        </p>
      {:else if versions}
        <p class="versions num">{versions}</p>
      {/if}
    {/if}
    <span class="spacer"></span>
    <p class="rights">
      <Icon name="shield" size={13} />
      Download only what you have the rights to
    </p>
    <nav class="links" aria-label="Help and legal">
      <button type="button" class="text-link link" onclick={() => ui.openSettings("help")}>Help</button>
      <button type="button" class="text-link link" onclick={() => ui.openSettings("legal")}>Legal & privacy</button>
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

  /* "Syphra 1.2.0 is available · Get it": set off by the same rule as the versions. */
  .update {
    display: flex;
    align-items: center;
    gap: 8px;
    min-width: 0;
    padding-left: 16px;
    border-left: 1px solid var(--hairline);
    line-height: 14px;
    color: var(--text-2);
  }

  .update :global(svg) {
    flex: none;
  }

  .update > :global(svg) {
    color: var(--accent);
  }

  .update-text {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  /* The words give way first; the buttons keep their size. */
  .update .link {
    flex: none;
  }

  .strong {
    font-weight: 600;
  }

  /* Put away by color alone, like the other quiet controls on the bar. */
  .hide {
    flex: none;
    display: inline-flex;
    padding: 2px;
    border: 0;
    background: none;
    color: var(--subtle);
    cursor: pointer;
  }

  .hide:hover {
    color: var(--text);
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
</style>
