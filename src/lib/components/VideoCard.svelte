<script lang="ts">
  import type { ChannelDetails } from "../bindings/ChannelDetails";
  import type { VideoInfo } from "../bindings/VideoInfo";
  import { channelDetails } from "../channels";
  import { clock } from "../clock.svelte";
  import { imageSrc } from "../images";
  import {
    formatAge,
    formatClock,
    formatCompact,
    formatCount,
    formatDateTime,
    formatDay,
    formatStartsAt,
  } from "../format";
  import { heightShort, plural, siteName } from "../messages";
  import Icon, { type IconName } from "./Icon.svelte";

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

  const site = $derived(siteName(video.extractor, video.webpageUrl));
  const youtube = $derived(video.extractor.startsWith("Youtube"));
  const thumb = $derived(imageSrc(video.thumbnail));
  let thumbFailed = $state(false);

  // ---- the channel: picture and badges arrive a moment after the details (YouTube) ----
  let channel = $state<ChannelDetails | null>(null);
  let avatarFailed = $state(false);
  const avatar = $derived(imageSrc(channel?.avatar));

  $effect(() => {
    let current = true;
    void channelDetails(video).then((details) => {
      if (current) channel = details;
    });
    return () => {
      current = false;
    };
  });

  const followers = $derived(video.channelFollowers ?? channel?.followers ?? null);
  const verified = $derived(video.channelVerified || channel?.verified === true);
  const handle = $derived(video.channelHandle ?? channel?.handle ?? null);
  /** First letter of the channel's name, shown until (or instead of) its picture. */
  const initial = $derived(Array.from((video.channel ?? "").trim())[0]?.toUpperCase() ?? "?");
  const channelLine = $derived(
    [
      handle,
      followers != null ? `${formatCompact(followers)} ${plural(followers, youtube ? "subscriber" : "follower")}` : null,
      site,
    ]
      .filter(Boolean)
      .join(" · "),
  );
  const channelTitle = $derived(
    followers != null ? `${formatCount(followers)} ${plural(followers, youtube ? "subscriber" : "follower")}` : undefined,
  );

  // ---- views, likes, dislikes, comments, date ----
  interface Stat {
    icon: IconName;
    text: string;
    /** Read out after the text: "likes" next to a bare number. */
    spoken?: string;
    title?: string;
  }

  const stats = $derived.by((): Stat[] => {
    const out: Stat[] = [];
    const count = (n: number | null, icon: IconName, noun: string, showNoun: boolean) => {
      if (n == null) return;
      const words = plural(n, noun);
      out.push({
        icon,
        text: showNoun ? `${formatCompact(n)} ${words}` : formatCompact(n),
        spoken: showNoun ? undefined : ` ${words}`,
        title: `${formatCount(n)} ${words}`,
      });
    };
    count(video.viewCount, "eye", "view", true);
    count(video.likeCount, "thumbsUp", "like", false);
    if (video.dislikeCount != null) count(video.dislikeCount, "thumbsDown", "dislike", false);
    else if (youtube && video.likeCount != null) {
      out.push({
        icon: "thumbsDown",
        text: "Hidden",
        spoken: " dislike count",
        title: "YouTube stopped showing how many people dislike a video in 2021",
      });
    }
    count(video.commentCount, "comment", "comment", false);
    if (video.published) {
      const age = formatAge(video.published);
      out.push({
        icon: "calendar",
        text: formatDay(video.published),
        title: age ? `Published ${age}` : undefined,
      });
    }
    return out;
  });
</script>

<div class="video">
  <div class="thumb">
    {#if thumb && !thumbFailed}
      <img src={thumb} alt="" onerror={() => (thumbFailed = true)} />
    {:else}
      <Icon name={video.hasVideo ? "video" : "music"} size={40} />
    {/if}
    {#if video.duration}
      <span class="duration num">{formatClock(video.duration)}</span>
    {/if}
  </div>

  <div class="head">
    <h2 class="title selectable" title={video.title}>{video.title}</h2>
    {#if onClose}
      <button type="button" class="btn btn-ghost btn-icon btn-sm close" onclick={onClose} title="Close" aria-label="Close video details">
        <Icon name="close" size={16} />
      </button>
    {/if}
  </div>

  {#if video.channel}
    <div class="channel">
      <span class="avatar" aria-hidden="true">
        {#if avatar && !avatarFailed}
          <img src={avatar} alt="" onerror={() => (avatarFailed = true)} />
        {:else}
          {initial}
        {/if}
      </span>
      <div class="channel-text">
        <p class="channel-name">
          <span class="name" title={video.channel}>{video.channel}</span>
          {#if verified}
            <span class="verified" title="Verified channel">
              <Icon name="verified" size={15} /><span class="sr-only">Verified channel</span>
            </span>
          {/if}
        </p>
        {#if channelLine}
          <p class="channel-line num" title={channelTitle}>{channelLine}</p>
        {/if}
      </div>
    </div>
  {:else}
    <p class="channel-line">{[site, video.duration ? formatClock(video.duration) : null].filter(Boolean).join(" · ")}</p>
  {/if}

  {#if stats.length}
    <ul class="stats" aria-label="Statistics">
      {#each stats as stat (stat.icon)}
        <li title={stat.title}>
          <Icon name={stat.icon} size={15} />
          <span class="num">{stat.text}</span>{#if stat.spoken}<span class="sr-only">{stat.spoken}</span>{/if}
        </li>
      {/each}
    </ul>
  {/if}

  <div class="chips">
    {#if video.liveStatus === "is_live"}
      <span class="chip chip-live"><Icon name="radio" size={13} /> Live now</span>
    {:else if video.liveStatus === "is_upcoming"}
      <span class="chip chip-live" title={video.startsAt != null ? formatDateTime(video.startsAt) : undefined}>
        <Icon name="clock" size={13} />
        {video.startsAt != null ? formatStartsAt(video.startsAt, clock.now) : "Hasn't started yet"}
      </span>
    {:else if video.liveStatus === "post_live"}
      <span class="chip" title="The site is still making the stream's video. Try again in a while.">
        <Icon name="clock" size={13} /> Just ended
      </span>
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

<style>
  .video {
    display: flex;
    flex-direction: column;
    gap: 12px;
  }

  /* The whole picture, as large as the card allows (and no taller than 60% of
     the window): wide thumbnails fill it, tall or square ones (TikTok, music
     covers) sit in the middle. */
  .thumb {
    position: relative;
    width: min(100%, calc(60vh * 16 / 9));
    margin-inline: auto;
    aspect-ratio: 16 / 9;
    border-radius: var(--radius);
    overflow: hidden;
    background: var(--well);
    color: var(--subtle);
    display: grid;
    place-items: center;
  }

  /* Pinned to the frame: as a grid item, height: 100% would follow the
     picture's own height and crop anything taller than 16:9. */
  .thumb img {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    object-fit: contain;
  }

  .duration {
    position: absolute;
    right: 8px;
    bottom: 8px;
    padding: 0 7px;
    border-radius: 5px;
    background: #000;
    color: #fff;
    font-size: 12.5px;
    font-weight: 500;
    line-height: 22px;
  }

  .head {
    display: flex;
    align-items: flex-start;
    gap: 10px;
  }

  .title {
    flex: 1;
    min-width: 0;
    font-size: 18px;
    font-weight: 600;
    line-height: 1.45;
    display: -webkit-box;
    -webkit-line-clamp: 2;
    line-clamp: 2;
    -webkit-box-orient: vertical;
    overflow: hidden;
    overflow-wrap: anywhere;
  }

  /* Reaches 4px past the edge, no more: the page keeps 8px there (App.svelte). */
  .close {
    flex: none;
    margin: -2px -4px 0 0;
  }

  /* ---- channel ---- */

  .channel {
    display: flex;
    align-items: center;
    gap: 12px;
    min-width: 0;
  }

  .avatar {
    position: relative;
    flex: none;
    display: grid;
    place-items: center;
    width: 40px;
    height: 40px;
    border-radius: 50%;
    overflow: hidden;
    background: var(--accent-soft);
    color: var(--accent-text);
    font-size: 16px;
    font-weight: 600;
  }

  .avatar img {
    position: absolute;
    inset: 0;
    width: 100%;
    height: 100%;
    object-fit: cover;
  }

  .channel-text {
    min-width: 0;
  }

  .channel-name {
    display: flex;
    align-items: center;
    gap: 5px;
    min-width: 0;
    font-weight: 600;
  }

  .name {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .verified {
    flex: none;
    display: inline-flex;
    color: var(--muted);
  }

  .channel-line {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    color: var(--muted);
    font-size: 13px;
  }

  /* ---- statistics ---- */

  .stats {
    list-style: none;
    margin: 0;
    padding: 0;
    display: flex;
    flex-wrap: wrap;
    gap: 6px 18px;
    color: var(--text-2);
    font-size: 13px;
  }

  .stats li {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    white-space: nowrap;
  }

  .stats :global(svg) {
    flex: none;
    color: var(--muted);
  }

  .chips {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
  }

  .chip-live {
    border-color: transparent;
    background: var(--accent-soft);
    color: var(--accent-text);
  }

  .chips:empty {
    display: none;
  }

  .playlist-hint {
    display: flex;
    align-items: center;
    gap: 8px;
    color: var(--muted);
    font-size: 13px;
    flex-wrap: wrap;
  }
</style>
