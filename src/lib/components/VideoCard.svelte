<script lang="ts">
  import type { ProbeResult } from "../bindings/ProbeResult";
  import { formatClock } from "../format";
  import Icon from "./Icon.svelte";

  let { result }: { result: ProbeResult } = $props();

  const video = $derived(result.kind === "video" ? result.data : null);
  const playlist = $derived(result.kind === "playlist" ? result.data : null);
  const live = $derived(["is_live", "is_upcoming", "post_live"].includes(video?.liveStatus ?? ""));
  let thumbFailed = $state(false);
</script>

{#if video}
  <div class="video">
    <div class="thumb">
      {#if video.thumbnail && !thumbFailed}
        <img
          src={video.thumbnail}
          alt=""
          referrerpolicy="no-referrer"
          onerror={() => (thumbFailed = true)}
        />
      {:else}
        <Icon name={video.hasVideo ? "video" : "music"} size={32} />
      {/if}
      {#if video.duration}
        <span class="duration">{formatClock(video.duration)}</span>
      {/if}
    </div>
    <div class="meta">
      <h2 class="title" title={video.title}>{video.title}</h2>
      <p class="muted">{video.channel ?? "ไม่ทราบชื่อช่อง"} · {video.extractor}</p>
      <div class="tags">
        {#if video.maxHeight}
          <span class="tag">สูงสุด {video.maxHeight}p</span>
        {/if}
        {#if !video.hasVideo}
          <span class="tag">มีเฉพาะเสียง</span>
        {/if}
        {#if live}
          <span class="tag warn">ไลฟ์ · ยังไม่รองรับ</span>
        {/if}
      </div>
    </div>
  </div>
{:else if playlist}
  <div class="video">
    <div class="thumb"><Icon name="list" size={32} /></div>
    <div class="meta">
      <h2 class="title">{playlist.title ?? "เพลย์ลิสต์"}</h2>
      <p class="muted">เพลย์ลิสต์{playlist.count != null ? ` · ${playlist.count} รายการ` : ""}</p>
      <div class="tags">
        <span class="tag warn">ยังไม่รองรับ: เลือกคลิปจากเพลย์ลิสต์จะมาในเฟส 2</span>
      </div>
    </div>
  </div>
{/if}

<style>
  .video {
    display: flex;
    gap: 16px;
    align-items: flex-start;
  }

  .thumb {
    position: relative;
    flex: none;
    width: 160px;
    aspect-ratio: 16 / 9;
    border-radius: var(--radius-sm);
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

  .duration {
    position: absolute;
    right: 6px;
    bottom: 6px;
    padding: 0 6px;
    border-radius: 4px;
    background: rgb(0 0 0 / 75%);
    color: #fff;
    font-size: 12px;
    font-variant-numeric: tabular-nums;
  }

  .meta {
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 4px;
  }

  .title {
    font-size: 16px;
    font-weight: 600;
    line-height: 1.5;
    display: -webkit-box;
    -webkit-line-clamp: 2;
    line-clamp: 2;
    -webkit-box-orient: vertical;
    overflow: hidden;
    overflow-wrap: anywhere;
  }

  .tags {
    display: flex;
    gap: 6px;
    flex-wrap: wrap;
    margin-top: 2px;
  }

  .tag {
    padding: 0 8px;
    border-radius: 999px;
    background: var(--accent-soft);
    color: var(--accent);
    font-size: 12px;
    font-weight: 600;
  }

  .tag.warn {
    background: var(--warn-soft);
    color: var(--warn);
  }
</style>
