<script lang="ts">
  import { api, toSyphraError } from "../api";
  import type { SyphraError } from "../bindings/SyphraError";
  import { formatBytes, formatClock, formatPercent, formatSpeed } from "../format";
  import { jobs, type JobItem } from "../jobs.svelte";
  import { postprocessorText, presetOptions, presetTitle, stageText } from "../messages";
  import ErrorBox from "./ErrorBox.svelte";
  import Icon from "./Icon.svelte";

  let { job }: { job: JobItem } = $props();

  const progress = $derived(job.progress);
  const audioOnly = $derived(presetOptions.find((p) => p.id === job.preset)?.audio ?? false);
  const stageLine = $derived.by(() => {
    if (job.cancelling) return "กำลังยกเลิก…";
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

  let revealError = $state<SyphraError | null>(null);

  async function reveal() {
    if (!job.completed) return;
    revealError = null;
    try {
      await api.revealPath(job.completed.filePath);
    } catch (error) {
      revealError = toSyphraError(error);
    }
  }
</script>

<article class="job card" data-status={job.status}>
  <div class="thumb">
    {#if job.thumbnail}
      <img src={job.thumbnail} alt="" referrerpolicy="no-referrer" />
    {:else}
      <Icon name={audioOnly ? "music" : "video"} size={22} />
    {/if}
  </div>

  <div class="body">
    <div class="head">
      <h3 title={job.title}>{job.title}</h3>
      <span class="preset">{presetTitle(job.preset)}</span>
    </div>

    {#if job.status === "active"}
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
    {:else if job.status === "completed" && job.completed}
      <p class="done">
        <Icon name="check" size={15} />
        <span class="file" title={job.completed.filePath}>{job.completed.fileName}</span>
        {#if job.completed.sizeBytes != null}
          <span class="muted">· {formatBytes(job.completed.sizeBytes)}</span>
        {/if}
      </p>
      {#if revealError}
        <ErrorBox error={revealError} compact />
      {/if}
    {:else if job.status === "failed" && job.error}
      <ErrorBox error={job.error} compact />
    {:else if job.status === "cancelled"}
      <p class="muted">ยกเลิกแล้ว ไฟล์ชั่วคราวถูกลบเรียบร้อย</p>
    {/if}
  </div>

  <div class="actions">
    {#if job.status === "active"}
      <button
        type="button"
        class="btn btn-sm"
        onclick={() => jobs.cancel(job)}
        disabled={job.cancelling || !job.jobId}
      >
        <Icon name="close" size={14} /> ยกเลิก
      </button>
    {:else}
      {#if job.status === "completed"}
        <button type="button" class="btn btn-sm" onclick={reveal}>
          <Icon name="folderOpen" size={14} /> แสดงในโฟลเดอร์
        </button>
      {:else}
        <button type="button" class="btn btn-sm" onclick={() => jobs.retry(job)}>
          <Icon name="retry" size={14} /> ลองใหม่
        </button>
      {/if}
      <button
        type="button"
        class="btn btn-ghost btn-icon"
        onclick={() => jobs.remove(job)}
        title="นำออกจากรายการ"
        aria-label="นำออกจากรายการ"
      >
        <Icon name="close" size={15} />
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
    gap: 6px;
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

  .preset {
    flex: none;
    color: var(--muted);
    font-size: 12px;
  }

  .status {
    display: flex;
    justify-content: space-between;
    gap: 8px;
    font-size: 13px;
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
