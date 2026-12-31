<script lang="ts">
  import type { ErrorCode } from "../bindings/ErrorCode";
  import type { JobView } from "../bindings/JobView";
  import {
    formatBytes,
    formatClock,
    formatCount,
    formatDateTime,
    formatOrdinal,
    formatPercent,
    formatSpeed,
    formatStartsAt,
    formatWhen,
  } from "../format";
  import { clock } from "../clock.svelte";
  import { imageSrc } from "../images";
  import {
    canOpen,
    endedAt,
    isActive,
    isLiveJob,
    isRecording,
    isSavingRecording,
    jobs,
    rowActions,
  } from "../jobs.svelte";
  import {
    COOKIE_ERRORS,
    audioLanguageName,
    codecName,
    errorInfo,
    heightShort,
    isAudioPreset,
    plural,
    postprocessorText,
    presetTag,
    stageText,
  } from "../messages";
  import { extrasTags, trimText } from "../options";
  import { settings } from "../settings.svelte";
  import { ui } from "../ui.svelte";
  import ErrorBox from "./ErrorBox.svelte";
  import Icon, { type IconName } from "./Icon.svelte";
  import ProgressBar from "./ProgressBar.svelte";

  let {
    view,
    position = null,
    tabbable = false,
  }: {
    view: JobView;
    /** Place in line of a waiting download (0: starts next), when known. */
    position?: number | null;
    /** The row reached with Tab (the others with the arrow keys). */
    tabbable?: boolean;
  } = $props();

  /** The words for starting a download that isn't running again. */
  const AGAIN = { retry: "Retry", saveAgain: "Save again", downloadAgain: "Download again" } as const;
  /** Errors a newer yt-dlp or a missing tool can explain. */
  const TOOL_ERRORS: ErrorCode[] = ["dependencyMissing", "ffmpegMissing", "forbidden", "unknown"];

  const job = $derived(view.job);
  const progress = $derived(view.progress);
  const audioOnly = $derived(isAudioPreset(job.options.preset));
  const stopping = $derived(jobs.stopping[job.id]);
  const active = $derived(isActive(job));
  /** A live recording: it records until the stream ends or Stop, then is saved. */
  const live = $derived(isLiveJob(job));
  const recording = $derived(isRecording(view));
  /** A live recording being made into its file, after the stream ended or Stop. */
  const saving = $derived(isSavingRecording(view));
  /** What its buttons offer (the same as its menu and keys). */
  const actions = $derived(rowActions(view, { position, stopping }));
  /** A live recording whose stream hasn't started: when it's due, if the site said. */
  const startsAt = $derived(live && !recording && !saving ? (job.options.live?.startsAt ?? null) : null);
  const fileName = $derived(job.filePath?.split(/[\\/]/).pop() ?? "");
  const missingFile = $derived(job.status === "completed" && view.fileExists === false);
  /** Downloaded, but not moved into its folder: Save again moves it. */
  const kept = $derived(view.keptDownload);
  const confirming = $derived(jobs.confirmCancel === job.id);
  const rowError = $derived(jobs.rowErrors[job.id]);
  const placeText = $derived(
    position == null ? "Waiting" : position === 0 ? "Starts next" : `${formatOrdinal(position + 1)} in line`,
  );

  /** Where a failed download's fix is, if Syphra has a place for it. */
  const fix = $derived.by((): { label: string; icon: IconName; run: () => void } | null => {
    const code = job.status === "failed" ? job.error?.code : undefined;
    if (!code) return null;
    if (code === "notSaved") return { label: "Show file", icon: "folder", run: () => jobs.revealKept(view) };
    const cookiesOff = settings.value?.network.cookieMode === "off";
    // A bot check that cookies didn't stop may need fresher ones, so it keeps the button.
    if ((COOKIE_ERRORS.includes(code) && cookiesOff) || code === "botCheck" || code === "cookiesUnavailable") {
      return { label: "Cookie settings", icon: "cookie", run: () => ui.openSettings("network") };
    }
    if (code === "geoBlocked" || code === "proxy") {
      return { label: "Network settings", icon: "globe", run: () => ui.openSettings("network") };
    }
    if (TOOL_ERRORS.includes(code)) {
      return { label: "Check tools", icon: "wrench", run: () => ui.openSettings("tools") };
    }
    return null;
  });

  let confirmButton = $state<HTMLButtonElement>();
  let row = $state<HTMLElement>();

  // The question takes the focus when it's asked, so Enter answers it and Esc
  // keeps the download. When the row draws it again (running, then paused, or
  // the list drawn anew), it takes the focus back, unless that has gone
  // elsewhere since: the row never takes it from the link box or another row.
  $effect(() => {
    if (confirming && confirmButton && jobs.confirmFocus) confirmButton.focus();
  });

  /** The focus left the question: for good, unless the question went with it. */
  function onQuestionFocusOut(event: FocusEvent) {
    const question = event.currentTarget as HTMLElement;
    queueMicrotask(() => {
      if (question.isConnected && !question.contains(document.activeElement)) jobs.confirmFocus = false;
    });
  }

  function keep() {
    jobs.confirmCancel = null;
    row?.focus();
  }

  function onDoubleClick(event: MouseEvent) {
    if ((event.target as HTMLElement).closest("button, a, input")) return;
    if (actions.open) void jobs.open(view);
  }

  /** "MP4 · 1080p · Trim 1:00–2:00" */
  const format = $derived.by(() => {
    const o = job.options;
    const out = [presetTag[o.preset]];
    if (!audioOnly && o.maxHeight) out.push(heightShort(o.maxHeight));
    if (o.preset === "best" && o.videoCodec) out.push(codecName(o.videoCodec));
    // Its audio, as checked against the video (a playlist's videos aren't).
    if (o.audioTracks.length > 1 && !audioOnly) out.push(`${o.audioTracks.length} audio languages`);
    else if (o.audioTracks.length) out.push(`${audioLanguageName(o.audioTracks[0])} audio`);
    if (o.trim) out.push(`Trim ${trimText(o.trim)}`);
    if (o.live) out.push("Live");
    else if (!audioOnly && !o.trim && o.subtitleLangs.length) out.push(`Subtitles ${o.subtitleLangs.join(", ")}`);
    out.push(...extrasTags(o, job.url));
    return out.join(" · ");
  });

  // ---- what a finished download saved ----
  const saved = $derived(job.saved);
  /** Saved as one file per chapter: the path is their folder. */
  const chapterFolder = $derived(saved?.chapters != null);
  /** The name was taken, so a number was added: only then is the name worth showing.
   *  Downloads from before Syphra recorded it go by the name itself. */
  const renamed = $derived(saved ? saved.renamed : /\s\(\d+\)(\.[^.]+)?$/.test(fileName));
  /** "MP4 · 1080p", "MP3 · 12 chapters", "MKV · 4K · Clip 1:00–2:00". */
  const savedKind = $derived.by(() => {
    const ext = chapterFolder ? null : /\.([a-z0-9]{1,5})$/i.exec(fileName)?.[1];
    const parts = [ext ? ext.toUpperCase() : presetTag[job.options.preset]];
    if (saved?.height && !audioOnly) parts.push(heightShort(saved.height));
    if (saved?.chapters != null) parts.push(`${formatCount(saved.chapters)} ${plural(saved.chapters, "chapter")}`);
    if (job.options.trim) parts.push(`Clip ${trimText(job.options.trim)}`);
    if (job.options.live) parts.push("Live recording");
    return parts.join(" · ");
  });
  /** The path, and the files saved beside it. */
  const savedTitle = $derived.by(() => {
    const extras: string[] = [];
    const subs = saved?.subtitleFiles ?? 0;
    if (subs) extras.push(`${subs} ${plural(subs, "subtitle file")}`);
    if (saved?.thumbnailFile) extras.push("the thumbnail");
    return [job.filePath, extras.length ? `Also saved: ${extras.join(" and ")}` : ""].filter(Boolean).join("\n");
  });

  // ---- dragging a finished download out, into a folder or another app ----
  const draggable = $derived(canOpen(view));

  function onDragStart(event: DragEvent) {
    // The system's own drag of the file takes over from the page's.
    event.preventDefault();
    if (draggable) void jobs.dragOut(view);
  }

  const stageLine = $derived.by(() => {
    if (stopping === "pause") return "Pausing…";
    if (stopping === "cancel") return "Cancelling…";
    if (saving) return "Saving the recording";
    if (stopping === "finish") return "Stopping…";
    if (live && !recording) return startsAt != null ? "Waiting for the stream" : "Connecting to the stream";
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
  const when = $derived(formatWhen(endedAt(job), clock.now));

  /** The row's state in a few words: what screen readers hear after its title. */
  const uid = $props.id();
  const statusText = $derived.by(() => {
    switch (job.status) {
      case "running":
        if (live && progress?.recordedSecs != null) return `${stageLine}, ${formatClock(progress.recordedSecs)} recorded`;
        return percent != null ? `${stageLine}, ${formatPercent(percent)}` : stageLine;
      case "paused":
        return percent != null ? `Paused at ${formatPercent(percent)}` : "Paused";
      case "queued":
        return `Queued, ${placeText.toLowerCase()}`;
      case "completed":
        if (missingFile) return chapterFolder ? "The folder was moved or deleted" : "The file was moved or deleted";
        return `Completed ${when}`;
      case "failed":
        if (!job.error) return "Failed";
        return kept ? errorInfo(job.error).title : `Failed: ${errorInfo(job.error).title}`;
      case "cancelled":
        return `Cancelled ${when}`;
    }
  });

  const thumb = $derived(imageSrc(job.thumbnail));
  let thumbFailed = $state(false);
</script>

{#snippet confirmCancel()}
  <p class="confirm" onfocusout={onQuestionFocusOut}>
    <span class="confirm-text">
      {live ? "Cancel and delete what's been recorded so far?" : "Cancel and delete what's downloaded so far?"}
    </span>
    <button type="button" class="btn btn-xs danger" bind:this={confirmButton} onclick={() => jobs.cancel(view)}>
      {live ? "Delete recording" : "Cancel download"}
    </button>
    <button type="button" class="btn btn-xs" onclick={keep}>Keep</button>
  </p>
{/snippet}

<!-- Focusable for the queue's keyboard keys (JobList.svelte handles them). -->
<!-- svelte-ignore a11y_no_noninteractive_tabindex, a11y_no_noninteractive_element_interactions -->
<article
  class="job"
  data-status={job.status}
  data-id={job.id}
  tabindex={tabbable ? 0 : -1}
  aria-label={job.title}
  aria-describedby="{uid}-status"
  bind:this={row}
  draggable={draggable ? "true" : undefined}
  ondragstart={onDragStart}
  ondblclick={onDoubleClick}
  onkeydown={(e) => {
    if (confirming && e.key === "Escape") {
      e.preventDefault();
      e.stopPropagation();
      keep();
    }
  }}
>
  <div class="thumb">
    {#if thumb && !thumbFailed}
      <img src={thumb} alt="" loading="lazy" onerror={() => (thumbFailed = true)} />
    {:else}
      <Icon name={audioOnly ? "music" : "video"} size={20} />
    {/if}
  </div>

  <div class="body">
    <div class="head">
      <h3 title={job.title}>{job.title}</h3>
      {#if live && job.status === "running" && progress?.recordedSecs != null}
        <span class="percent num" title="Recorded so far">{formatClock(progress.recordedSecs)}</span>
      {:else if (job.status === "running" || job.status === "paused") && percent != null}
        <span class={["percent", "num", { muted: job.status === "paused" }]}>{formatPercent(percent)}</span>
      {/if}
    </div>

    {#if job.status === "running"}
      <ProgressBar {percent} label="Progress of {job.title}" />
      {#if confirming}
        {@render confirmCancel()}
      {:else}
        <p class="facts num">
          <span class={["strong", { rec: recording && !saving && !stopping }]}>{stageLine}</span>
          {#if live && progress?.recordedSecs != null}
            <span>{formatBytes(progress.downloadedBytes)}</span>
          {:else if startsAt != null}
            <span title={formatDateTime(startsAt)}>{formatStartsAt(startsAt, clock.now)}</span>
          {:else if downloading && progress}
            <span>{formatBytes(progress.downloadedBytes)} / {formatBytes(progress.totalBytes)}</span>
            <span>{formatSpeed(progress.speed)}</span>
            <span>{formatClock(progress.eta)} left</span>
          {:else if progress?.totalBytes}
            <span>{formatBytes(progress.totalBytes)}</span>
          {/if}
          <span class="fit" title={format}>{format}</span>
        </p>
      {/if}
    {:else if job.status === "paused"}
      {#if percent != null}
        <ProgressBar {percent} paused />
      {/if}
      {#if confirming}
        {@render confirmCancel()}
      {:else}
        <p class="facts num">
          <span class="paused-label"><Icon name="pause" size={12} /> Paused</span>
          {#if progress?.totalBytes}
            <span>{formatBytes(progress.downloadedBytes)} / {formatBytes(progress.totalBytes)}</span>
          {/if}
          <span class="fit" title={format}>{format}</span>
        </p>
      {/if}
    {:else if job.status === "queued"}
      <p class="facts num">
        <span class="strong"><Icon name="clock" size={13} /> Queued</span>
        <span class="place">{placeText}</span>
        <span class="fit" title={format}>{format}</span>
      </p>
    {:else if job.status === "completed"}
      <p class="facts num">
        {#if missingFile}
          <span class="strong">
            <Icon name="info" size={13} />
            {chapterFolder ? "The folder was moved or deleted" : "The file was moved or deleted"}
          </span>
        {:else}
          <span class="done"><Icon name="check" size={14} /></span>
          <span class="strong">Completed</span>
          <span class="fit kind" title={savedTitle}>{savedKind}</span>
          {#if job.fileSize != null}<span>{formatBytes(job.fileSize)}</span>{/if}
          {#if renamed}<span class="fit file" title={job.filePath}>Saved as {fileName}</span>{/if}
        {/if}
        <span title={formatDateTime(endedAt(job))}>{when}</span>
      </p>
    {:else if job.status === "failed" && job.error}
      <ErrorBox error={job.error} variant="inline" action={fix} />
    {:else if job.status === "cancelled"}
      <p class="facts num">
        <span class="strong">Cancelled</span>
        <span>Temporary files deleted</span>
        <span title={formatDateTime(endedAt(job))}>{when}</span>
      </p>
    {/if}
    {#if rowError}
      <ErrorBox error={rowError} variant="inline" />
    {/if}
    <span id="{uid}-status" class="sr-only">{statusText}</span>
  </div>

  <div class="actions">
    {#if active}
      {#if actions.moveToTop}
        <button
          type="button"
          class="btn btn-ghost btn-icon"
          onclick={() => jobs.moveToFront(view)}
          title="Move to top (start next)"
          aria-label="Move to top"
        >
          <Icon name="arrowUp" size={16} />
        </button>
      {/if}
      {#if actions.toggle?.action === "stop"}
        <button
          type="button"
          class="btn btn-sm"
          onclick={() => jobs.stopRecording(view)}
          disabled={actions.toggle.disabled}
          title="End the recording and save it"
        >
          <Icon name="stop" size={13} /> Stop
        </button>
      {:else if actions.toggle?.action === "resume"}
        <button type="button" class="btn btn-sm" onclick={() => jobs.resume(view)}>
          <Icon name="play" size={13} /> Resume
        </button>
      {:else if actions.toggle}
        <button
          type="button"
          class="btn btn-ghost btn-icon"
          onclick={() => jobs.pause(view)}
          disabled={actions.toggle.disabled}
          title="Pause"
          aria-label="Pause"
        >
          <Icon name="pause" size={16} />
        </button>
      {/if}
      <button
        type="button"
        class="btn btn-ghost btn-icon"
        onclick={() => jobs.requestCancel(view)}
        disabled={actions.cancel?.disabled || confirming}
        title="Cancel"
        aria-label="Cancel"
      >
        <Icon name="close" size={16} />
      </button>
    {:else}
      {#if actions.open}
        <button type="button" class="btn btn-sm" onclick={() => jobs.open(view)}>
          <Icon name="play" size={13} /> Open
        </button>
        <button
          type="button"
          class="btn btn-ghost btn-icon"
          onclick={() => jobs.reveal(view)}
          title="Show in folder"
          aria-label="Show in folder"
        >
          <Icon name="folder" size={16} />
        </button>
      {:else}
        <button type="button" class="btn btn-sm" onclick={() => jobs.retry(view)}>
          <Icon name="retry" size={13} />
          {AGAIN[actions.again ?? "retry"]}
        </button>
      {/if}
      <button
        type="button"
        class="btn btn-ghost btn-icon"
        onclick={() => jobs.remove(view)}
        title={kept ? "Remove from the list and delete the file Syphra kept" : "Remove from the list (the file stays)"}
        aria-label="Remove from the list"
      >
        <Icon name="trash" size={16} />
      </button>
    {/if}
  </div>
</article>

<style>
  /* Straight on the page with a rule between rows and no box around them, so
     the picture lines up with the queue's tabs and headings. */
  .job {
    display: flex;
    align-items: center;
    gap: 14px;
    padding: 12px 0;
    border-top: 1px solid var(--hairline);
    /* Room above the row when it is scrolled into view after "download". */
    scroll-margin: 16px;
  }

  .place {
    color: var(--text-2);
  }

  /* "Cancel and delete what's downloaded so far?" in place of the row's facts. */
  .confirm {
    display: flex;
    align-items: center;
    gap: 8px;
    min-width: 0;
    font-size: 12.5px;
  }

  .confirm-text {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    color: var(--text);
  }

  .confirm .btn {
    flex: none;
  }

  .danger {
    border-color: var(--danger);
    color: var(--danger);
  }

  .danger:hover:not(:disabled) {
    background: var(--danger-soft);
  }

  .job:first-child {
    border-top: 0;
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

  /* A live recording under way: a red dot before "Recording". */
  .rec::before {
    content: "";
    display: inline-block;
    width: 7px;
    height: 7px;
    margin-right: 6px;
    border-radius: 50%;
    background: var(--accent);
    vertical-align: 1px;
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
