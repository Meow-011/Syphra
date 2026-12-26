<script lang="ts">
  import type { VideoInfo } from "../bindings/VideoInfo";
  import { formatClock } from "../format";
  import Icon from "./Icon.svelte";

  let {
    video,
    usedCookies = false,
    onOpenPlaylist,
  }: {
    video: VideoInfo;
    usedCookies?: boolean;
    /** Set when the link was a video inside a playlist: offers to open the playlist. */
    onOpenPlaylist?: () => void;
  } = $props();

  const live = $derived(["is_live", "is_upcoming", "post_live"].includes(video.liveStatus ?? ""));
  let thumbFailed = $state(false);
</script>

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
      {#if video.subtitleLangs.length}
        <span class="tag" title={video.subtitleLangs.join(", ")}>
          คำบรรยาย {video.subtitleLangs.length} ภาษา
        </span>
      {/if}
      {#if usedCookies}
        <span class="tag neutral" title="เว็บไซต์ตอบกลับเมื่อส่งคุกกี้เท่านั้น การดาวน์โหลดจะใช้คุกกี้ด้วย">
          ใช้คุกกี้
        </span>
      {/if}
      {#if live}
        <span class="tag warn">ไลฟ์ · ยังไม่รองรับ</span>
      {/if}
    </div>
    {#if onOpenPlaylist}
      <p class="playlist-hint">
        <Icon name="list" size={14} />
        ลิงก์นี้อยู่ในเพลย์ลิสต์
        <button type="button" class="btn btn-sm" onclick={onOpenPlaylist}>เลือกคลิปจากทั้งเพลย์ลิสต์</button>
      </p>
    {/if}
  </div>
</div>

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

  .tag.neutral {
    background: var(--surface-2);
    color: var(--muted);
  }

  .tag.warn {
    background: var(--warn-soft);
    color: var(--warn);
  }

  .playlist-hint {
    display: flex;
    align-items: center;
    gap: 8px;
    margin-top: 4px;
    color: var(--muted);
    font-size: 13px;
    flex-wrap: wrap;
  }
</style>
