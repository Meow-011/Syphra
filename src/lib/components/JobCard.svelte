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
  import { isAudioPreset, postprocessorText, presetTitle, stageText, statusText } from "../messages";
  import ErrorBox from "./ErrorBox.svelte";
  import Icon from "./Icon.svelte";

  let { view }: { view: JobView } = $props();

  const job = $derived(view.job);
  const progress = $derived(view.progress);
  const audioOnly = $derived(isAudioPreset(job.options.preset));
  const stopping = $derived(jobs.stopping[job.id]);
  const active = $derived(job.status === "queued" || job.status === "running" || job.status === "paused");

  const tags = $derived.by(() => {
    const o = job.options;
    const out = [presetTitle(o.preset)];
    if (!audioOnly && o.maxHeight) out.push(`≤${o.maxHeight}p`);
    if (o.trim) out.push(`${formatClockPrecise(o.trim.start)}–${formatClockPrecise(o.trim.end)}`);
    if (!audioOnly && !o.trim && o.subtitleLangs.length) out.push(`ซับ ${o.subtitleLangs.join(", ")}`);
    return out;
  });

  const stageLine = $derived.by(() => {
    if (stopping === "pause") return "กำลังหยุดชั่วคราว…";
    if (stopping === "cancel") return "กำลังยกเลิก…";
    if (!progress) return "กำลังเริ่ม";
    const parts = [stageText[progress.stage]];
    if (progress.streamCount > 1 && progress.streamIndex > 0) {
      parts.push(`(${progress.streamIndex}/${progress.streamCount})`);
    }
    const pp = postprocessorText(progress.postprocessor);
    if (pp) parts.push(`· ${pp}`);
    return parts.join(" ");
  });
  const downloading = $derived(
    progress != null &&
      ["downloadingVideo", "downloadingAudio", "downloading"].includes(progress.stage),
  );
  const when = $derived(formatWhen(job.finishedAt ?? job.createdAt));

  let localError = $state<SyphraError | null>(null);
  let thumbFailed = $state(false);

  async function reveal() {
    if (!job.filePath) return;
    localError = null;
    try {
      await api.revealPath(job.filePath);
    } catch (error) {
      localError = toSyphraError(error);
    }
  }
</script>

<article class="job card" data-status={job.status}>
  <div class="thumb">
    {#if job.thumbnail && !thumbFailed}
      <img
        src={job.thumbnail}
        alt=""
        loading="lazy"
        referrerpolicy="no-referrer"
        onerror={() => (thumbFailed = true)}
      />
    {:else}
      <Icon name={audioOnly ? "music" : "video"} size={22} />
    {/if}
  </div>

  <div class="body">
    <div class="head">
      <h3 title={job.title}>{job.title}</h3>
    </div>
    <div class="tags">
      {#each tags as tag (tag)}<span class="tag">{tag}</span>{/each}
      <span class="when" title={formatDateTime(job.finishedAt ?? job.createdAt)}>{when}</span>
    </div>

    {#if job.status === "running"}
      <div class="status">
        <span>{stageLine}</span>
        <span class="num">{formatPercent(progress?.percent)}</span>
      </div>
      <div
        class={["bar", { indeterminate: progress?.percent == null }]}
        role="progressbar"
        aria-label="ความคืบหน้า"
        aria-valuemin={0}
        aria-valuemax={100}
        aria-valuenow={progress?.percent ?? undefined}
      >
        <div class="fill" style:width={progress?.percent != null ? `${progress.percent}%` : null}></div>
      </div>
      <!-- Always rendered so the card keeps its height when numbers appear. -->
      <div class="stats">
        {#if downloading && progress}
          <span>{formatBytes(progress.downloadedBytes)} / {formatBytes(progress.totalBytes)}</span>
          <span>{formatSpeed(progress.speed)}</span>
          <span>เหลือ {formatClock(progress.eta)}</span>
        {:else if progress?.totalBytes}
          <span>{formatBytes(progress.totalBytes)}</span>
        {/if}
      </div>
    {:else if job.status === "paused"}
      <div class="status muted">
        <span><Icon name="pause" size={13} /> หยุดชั่วคราว · ไฟล์ที่โหลดไว้แล้วจะใช้ต่อเมื่อกดดาวน์โหลดต่อ</span>
        <span class="num">{formatPercent(progress?.percent)}</span>
      </div>
      {#if progress?.percent != null}
        <div class="bar paused"><div class="fill" style:width={`${progress.percent}%`}></div></div>
      {/if}
    {:else if job.status === "queued"}
      <p class="status muted">{statusText.queued} · เริ่มเมื่อมีช่องว่าง</p>
    {:else if job.status === "completed"}
      {#if view.fileExists === false}
        <p class="status muted">ไฟล์ถูกย้ายหรือลบไปแล้ว</p>
      {:else}
        <p class="done">
          <Icon name="check" size={15} />
          <span class="file" title={job.filePath}>{job.filePath?.split(/[\\/]/).pop()}</span>
          {#if job.fileSize != null}
            <span class="muted">· {formatBytes(job.fileSize)}</span>
          {/if}
        </p>
      {/if}
    {:else if job.status === "failed" && job.error}
      <ErrorBox error={job.error} compact />
    {:else if job.status === "cancelled"}
      <p class="status muted">ยกเลิกแล้ว ไฟล์ชั่วคราวถูกลบเรียบร้อย</p>
    {/if}
    {#if localError}
      <ErrorBox error={localError} compact />
    {/if}
  </div>

  <div class="actions">
    {#if active}
      {#if job.status === "paused"}
        <button type="button" class="btn btn-sm" onclick={() => jobs.resume(view)}>
          <Icon name="play" size={14} /> ดาวน์โหลดต่อ
        </button>
      {:else}
        <button
          type="button"
          class="btn btn-ghost btn-icon"
          onclick={() => jobs.pause(view)}
          disabled={stopping != null}
          title="หยุดชั่วคราว"
          aria-label="หยุดชั่วคราว"
        >
          <Icon name="pause" size={15} />
        </button>
      {/if}
      <button
        type="button"
        class="btn btn-ghost btn-icon"
        onclick={() => jobs.cancel(view)}
        disabled={stopping === "cancel"}
        title="ยกเลิก"
        aria-label="ยกเลิก"
      >
        <Icon name="close" size={15} />
      </button>
    {:else}
      {#if job.status === "completed" && view.fileExists !== false}
        <button type="button" class="btn btn-sm" onclick={reveal}>
          <Icon name="folderOpen" size={14} /> แสดงในโฟลเดอร์
        </button>
      {:else}
        <button type="button" class="btn btn-sm" onclick={() => jobs.retry(view)}>
          <Icon name="retry" size={14} />
          {job.status === "completed" ? "ดาวน์โหลดอีกครั้ง" : "ลองใหม่"}
        </button>
      {/if}
      <button
        type="button"
        class="btn btn-ghost btn-icon"
        onclick={() => jobs.remove(view)}
        title="ลบออกจากประวัติ (ไม่ลบไฟล์)"
        aria-label="ลบออกจากประวัติ"
      >
        <Icon name="trash" size={15} />
      </button>
    {/if}
  </div>
</article>

<style>
  .job {
    display: flex;
    gap: 14px;
    align-items: flex-start;
    padding: 12px;
    /* Breathing room when scrolled into view after "download". */
    scroll-margin: 16px;
  }

  .thumb {
    flex: none;
    width: 96px;
    aspect-ratio: 16 / 9;
    border-radius: 6px;
    overflow: hidden;
    background: var(--surface-2);
    color: var(--muted);
    display: grid;
    place-items: center;
  }

  img {
    width: 100%;
    height: 100%;
    object-fit: cover;
  }

  .body {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 5px;
  }

  .head {
    display: flex;
    align-items: baseline;
    gap: 8px;
    min-width: 0;
  }

  h3 {
    font-size: 14px;
    font-weight: 600;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .tags {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 4px 6px;
    font-size: 12px;
  }

  .tag {
    padding: 0 7px;
    border-radius: 999px;
    background: var(--surface-2);
    color: var(--muted);
  }

  .when {
    color: var(--muted);
    margin-left: 2px;
  }

  .status {
    display: flex;
    justify-content: space-between;
    gap: 8px;
    font-size: 13px;
  }

  .status :global(svg) {
    vertical-align: -2px;
  }

  .num,
  .stats {
    font-variant-numeric: tabular-nums;
  }

  .bar {
    position: relative;
    height: 6px;
    border-radius: 999px;
    background: var(--surface-2);
    overflow: hidden;
  }

  .fill {
    height: 100%;
    width: 0;
    border-radius: inherit;
    background: var(--accent);
    transition: width 0.2s linear;
  }

  .bar.paused .fill {
    background: var(--border-strong);
  }

  .indeterminate .fill {
    position: absolute;
    width: 30%;
    animation: slide 1.3s ease-in-out infinite;
  }

  @keyframes slide {
    from {
      left: -30%;
    }
    to {
      left: 100%;
    }
  }

  .stats {
    display: flex;
    gap: 14px;
    min-height: 1.6em;
    color: var(--muted);
    font-size: 12px;
  }

  .done {
    display: flex;
    align-items: center;
    gap: 6px;
    min-width: 0;
    color: var(--ok);
    font-size: 13px;
  }

  .file {
    color: var(--text);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .actions {
    flex: none;
    display: flex;
    align-items: center;
    gap: 4px;
  }
</style>
