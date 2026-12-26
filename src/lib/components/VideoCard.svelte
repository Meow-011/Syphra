<script lang="ts">
  import type { VideoInfo } from "../bindings/VideoInfo";
  import { formatClock } from "../format";
  import { heightShort, plural, siteName } from "../messages";
  import Icon from "./Icon.svelte";

  let {
    video,
    usedCookies = false,
    onOpenPlaylist,
    onClose,
  }: {
    video: VideoInfo;
    usedCookies?: boolean;
    /** Set when the link was a video inside a playlist: offers to open the playlist. */
    onOpenPlaylist?: () => void;
    onClose?: () => void;
  } = $props();

  const live = $derived(["is_live", "is_upcoming", "post_live"].includes(video.liveStatus ?? ""));
  const meta = $derived(
    [video.channel, siteName(video.extractor, video.webpageUrl), video.duration ? formatClock(video.duration) : null]
      .filter(Boolean)
      .join(" · "),
  );
  let thumbFailed = $state(false);
</script>

<div class="video">
  <div class="thumb">
    {#if video.thumbnail && !thumbFailed}
      <img src={video.thumbnail} alt="" referrerpolicy="no-referrer" onerror={() => (thumbFailed = true)} />
    {:else}
      <Icon name={video.hasVideo ? "video" : "music"} size={28} />
    {/if}
    {#if video.duration}
      <span class="duration num">{formatClock(video.duration)}</span>
    {/if}
  </div>

  <div class="meta">
    <h2 class="title" title={video.title}>{video.title}</h2>
    <p class="muted line">{meta}</p>
    <div class="chips">
      {#if live}
        <span class="chip chip-warn"><Icon name="alert" size={13} /> Live · not supported yet</span>
      {/if}
      {#if video.maxHeight && video.hasVideo}
        <span class="chip">Up to {heightShort(video.maxHeight)}</span>
      {/if}
      {#if !video.hasVideo}
        <span class="chip">Audio only</span>
      {/if}
      {#if video.subtitleLangs.length}
        <span class="chip" title={video.subtitleLangs.join(", ")}>
          Subtitles in {video.subtitleLangs.length} {plural(video.subtitleLangs.length, "language")}
        </span>
      {/if}
      {#if video.license?.reusable}
        <span class="chip chip-ok" title={video.license.raw}>
          <Icon name="check" size={13} />
          {video.license.label} · reuse allowed
        </span>
      {:else if video.license}
        <span class="chip" title={video.license.raw}>License: {video.license.label}</span>
      {/if}
      {#if usedCookies}
        <span class="chip" title="The site only answered when cookies were sent, so the download will use them too.">
          <Icon name="cookie" size={13} /> Used cookies
        </span>
      {/if}
    </div>
    {#if onOpenPlaylist}
      <p class="playlist-hint">
        <Icon name="list" size={14} />
        This video is part of a playlist
        <button type="button" class="btn btn-xs" onclick={onOpenPlaylist}>Choose from the playlist</button>
      </p>
    {/if}
  </div>

  {#if onClose}
    <button type="button" class="btn btn-ghost btn-icon btn-sm close" onclick={onClose} title="Close" aria-label="Close video details">
      <Icon name="close" size={16} />
    </button>
  {/if}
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
    width: 176px;
    height: 99px;
    border-radius: var(--radius-sm);
    overflow: hidden;
    background: var(--field);
    color: var(--subtle);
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
    background: #000;
    color: #fff;
    font-size: 12px;
    line-height: 20px;
  }

  .meta {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 4px;
  }

  .title {
    font-size: 17px;
    font-weight: 600;
    line-height: 1.45;
    display: -webkit-box;
    -webkit-line-clamp: 2;
    line-clamp: 2;
    -webkit-box-orient: vertical;
    overflow: hidden;
    overflow-wrap: anywhere;
  }

  .line {
    font-size: 13px;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .chips {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
    margin-top: 6px;
  }

  .playlist-hint {
    display: flex;
    align-items: center;
    gap: 8px;
    margin-top: 6px;
    color: var(--muted);
    font-size: 13px;
    flex-wrap: wrap;
  }

  .close {
    flex: none;
    margin: -6px -6px 0 0;
  }
</style>
