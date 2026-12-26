<script lang="ts">
  import { api, toSyphraError } from "../api";
  import type { JobView } from "../bindings/JobView";
  import type { SyphraError } from "../bindings/SyphraError";
  import {
    formatBytes,
    formatClock,
    formatClockPrecise,
    formatDateTime,
    formatPercent,
    formatSpeed,
    formatWhen,
  } from "../format";
  import { jobs } from "../jobs.svelte";
  import { heightShort, isAudioPreset, postprocessorText, presetTag, stageText } from "../messages";
  import ErrorBox from "./ErrorBox.svelte";
  import Icon from "./Icon.svelte";

  let { view }: { view: JobView } = $props();

  const job = $derived(view.job);
  const progress = $derived(view.progress);
  const audioOnly = $derived(isAudioPreset(job.options.preset));
  const stopping = $derived(jobs.stopping[job.id]);
  const active = $derived(job.status === "queued" || job.status === "running" || job.status === "paused");
  const fileName = $derived(job.filePath?.split(/[\\/]/).pop() ?? "");
  const missingFile = $derived(job.status === "completed" && view.fileExists === false);

  /** "MP4 · 1080p · Trim 1:00–2:00" */
  const format = $derived.by(() => {
    const o = job.options;
    const out = [presetTag[o.preset]];
    if (!audioOnly && o.maxHeight) out.push(heightShort(o.maxHeight));
    if (o.trim) out.push(`Trim ${formatClockPrecise(o.trim.start)}–${formatClockPrecise(o.trim.end)}`);
    if (!audioOnly && !o.trim && o.subtitleLangs.length) out.push(`Subtitles ${o.subtitleLangs.join(", ")}`);
    return out.join(" · ");
  });

  const stageLine = $derived.by(() => {
    if (stopping === "pause") return "Pausing…";
    if (stopping === "cancel") return "Cancelling…";
    if (!progress) return "Starting";
    const parts = [stageText[progress.stage]];
    if (progress.streamCount > 1 && progress.streamIndex > 0) {
      parts.push(`${progress.streamIndex}/${progress.streamCount}`);
    }
    const pp = postprocessorText(progress.postprocessor);
    if (pp) parts.push(`· ${pp}`);
    return parts.join(" ");
  });
  const downloading = $derived(
    progress != null && ["downloadingVideo", "downloadingAudio", "downloading"].includes(progress.stage),
  );
  const percent = $derived(progress?.percent ?? null);
  const when = $derived(formatWhen(job.finishedAt ?? job.createdAt));

  let localError = $state<SyphraError | null>(null);
  let thumbFailed = $state(false);

  async function attempt(action: () => Promise<unknown>) {
    localError = null;
    try {
      await action();
    } catch (error) {
      localError = toSyphraError(error);
    }
  }
</script>

<article class={["job", { failed: job.status === "failed" }]} data-status={job.status}>
  <div class="thumb">
    {#if job.thumbnail && !thumbFailed}
      <img src={job.thumbnail} alt="" loading="lazy" referrerpolicy="no-referrer" onerror={() => (thumbFailed = true)} />
    {:else}
      <Icon name={audioOnly ? "music" : "video"} size={20} />
    {/if}
  </div>

  <div class="body">
    <div class="head">
      <h3 title={job.title}>{job.title}</h3>
      {#if (job.status === "running" || job.status === "paused") && percent != null}
        <span class={["percent", "num", { muted: job.status === "paused" }]}>{formatPercent(percent)}</span>
      {/if}
    </div>

    {#if job.status === "running"}
      <div
        class={["bar", { indeterminate: percent == null }]}
        role="progressbar"
        aria-label="Progress of {job.title}"
        aria-valuemin={0}
        aria-valuemax={100}
        aria-valuenow={percent ?? undefined}
      >
        <div class="fill" style:width={percent != null ? `${percent}%` : null}></div>
      </div>
      <p class="facts num">
        <span class="strong">{stageLine}</span>
        {#if downloading && progress}
          <span>{formatBytes(progress.downloadedBytes)} / {formatBytes(progress.totalBytes)}</span>
          <span>{formatSpeed(progress.speed)}</span>
          <span>{formatClock(progress.eta)} left</span>
        {:else if progress?.totalBytes}
          <span>{formatBytes(progress.totalBytes)}</span>
        {/if}
        <span class="fit" title={format}>{format}</span>
      </p>
    {:else if job.status === "paused"}
      {#if percent != null}
        <div class="bar paused"><div class="fill" style:width="{percent}%"></div></div>
      {/if}
      <p class="facts num">
        <span class="paused-label"><Icon name="pause" size={12} /> Paused</span>
        {#if progress?.totalBytes}
          <span>{formatBytes(progress.downloadedBytes)} / {formatBytes(progress.totalBytes)}</span>
        {/if}
        <span class="fit" title={format}>{format}</span>
      </p>
    {:else if job.status === "queued"}
      <p class="facts num">
        <span class="strong"><Icon name="clock" size={13} /> Queued</span>
        <span>Starts when a slot is free</span>
        <span class="fit" title={format}>{format}</span>
      </p>
    {:else if job.status === "completed"}
      <p class="facts num">
        {#if missingFile}
          <span class="strong"><Icon name="info" size={13} /> The file was moved or deleted</span>
        {:else}
          <span class="done"><Icon name="check" size={14} /></span>
          <span class="strong">Completed</span>
          <span class="fit file" title={job.filePath}>{fileName}</span>
          {#if job.fileSize != null}<span>{formatBytes(job.fileSize)}</span>{/if}
        {/if}
        <span title={formatDateTime(job.finishedAt ?? job.createdAt)}>{when}</span>
      </p>
    {:else if job.status === "failed" && job.error}
      <ErrorBox error={job.error} variant="inline" />
    {:else if job.status === "cancelled"}
      <p class="facts num">
        <span class="strong">Cancelled</span>
        <span>Temporary files deleted</span>
        <span title={formatDateTime(job.finishedAt ?? job.createdAt)}>{when}</span>
      </p>
    {/if}
    {#if localError}
      <ErrorBox error={localError} variant="inline" />
    {/if}
  </div>

  <div class="actions">
    {#if active}
      {#if job.status === "paused"}
        <button type="button" class="btn btn-sm" onclick={() => jobs.resume(view)}>
          <Icon name="play" size={13} /> Resume
        </button>
      {:else}
        <button
          type="button"
          class="btn btn-ghost btn-icon"
          onclick={() => jobs.pause(view)}
          disabled={stopping != null}
          title="Pause"
          aria-label="Pause"
        >
          <Icon name="pause" size={16} />
        </button>
      {/if}
      <button
        type="button"
        class="btn btn-ghost btn-icon"
        onclick={() => jobs.cancel(view)}
        disabled={stopping === "cancel"}
        title="Cancel"
        aria-label="Cancel"
      >
        <Icon name="close" size={16} />
      </button>
    {:else}
      {#if job.status === "completed" && !missingFile}
        <button type="button" class="btn btn-sm" onclick={() => attempt(() => api.openJobFile(job.id))}>
          <Icon name="play" size={13} /> Open
        </button>
        <button
          type="button"
          class="btn btn-ghost btn-icon"
          onclick={() => job.filePath && attempt(() => api.revealPath(job.filePath!))}
          title="Show in folder"
          aria-label="Show in folder"
        >
          <Icon name="folder" size={16} />
        </button>
      {:else}
        <button type="button" class="btn btn-sm" onclick={() => jobs.retry(view)}>
          <Icon name="retry" size={13} />
          {job.status === "completed" ? "Download again" : "Retry"}
        </button>
      {/if}
      <button
        type="button"
        class="btn btn-ghost btn-icon"
        onclick={() => jobs.remove(view)}
        title="Remove from the list (the file stays)"
        aria-label="Remove from the list"
      >
        <Icon name="trash" size={16} />
      </button>
    {/if}
  </div>
</article>

<style>
  .job {
    display: flex;
    align-items: center;
    gap: 14px;
    padding: 12px 14px;
    border-top: 1px solid var(--divider);
    /* Room above the row when it is scrolled into view after "download". */
    scroll-margin: 16px;
  }

  .job:first-child {
    border-top: 0;
  }

  .job.failed {
    background: var(--failed-tint);
  }

  /* An opened error makes the row tall: keep the picture and buttons at the top. */
  .job:has(:global(.toggle[aria-expanded="true"])) {
    align-items: flex-start;
  }

  .thumb {
    position: relative;
    flex: none;
    width: 88px;
    height: 50px;
    border-radius: var(--radius-xs);
    overflow: hidden;
    background: var(--field);
    color: var(--subtle);
    display: grid;
    place-items: center;
  }

  /* Pinned to the frame, so tall or square pictures are cropped around their
     middle (as a grid item, height: 100% follows the picture's own height). */
  img {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    object-fit: cover;
  }

  .body {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 6px;
  }

  .head {
    display: flex;
    align-items: baseline;
    gap: 12px;
    min-width: 0;
  }

  h3 {
    flex: 1;
    min-width: 0;
    font-size: 14px;
    font-weight: 600;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .percent {
    flex: none;
    font-size: 13px;
    font-weight: 600;
  }

  .bar {
    position: relative;
    height: 4px;
    border-radius: 2px;
    background: var(--bar-track);
    overflow: hidden;
  }

  .fill {
    height: 100%;
    width: 0;
    background: var(--accent);
    transition: width 0.2s linear;
  }

  .bar.paused .fill {
    background: var(--bar-paused);
  }

  .indeterminate .fill {
    position: absolute;
    width: 30%;
    animation: slide 1.4s ease-in-out infinite;
  }

  @keyframes slide {
    from {
      left: -30%;
    }
    to {
      left: 100%;
    }
  }

  /* One line per row: the file name and format give way (…) before anything wraps. */
  .facts {
    display: flex;
    align-items: center;
    gap: 14px;
    min-width: 0;
    overflow: hidden;
    white-space: nowrap;
    color: var(--muted);
    font-size: 12.5px;
  }

  .facts > span {
    flex: none;
  }

  .facts > .fit {
    flex: 0 1 auto;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .facts :global(svg) {
    vertical-align: -2px;
  }

  .strong {
    color: var(--text);
  }

  .paused-label {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    color: var(--warn);
  }

  .done {
    display: inline-flex;
    margin-right: -8px;
    color: var(--ok);
  }

  .actions {
    flex: none;
    display: flex;
    align-items: center;
    gap: 2px;
  }
</style>
