<script lang="ts" module>
  import type { DownloadOptions as Options } from "../bindings/DownloadOptions";
  import type { VideoInfo as Video } from "../bindings/VideoInfo";
  import { formatBytes as bytes, formatClockPrecise as clock } from "../format";
  import { heightShort as short, isAudioPreset as isAudio, presetTag } from "../messages";

  /** What will be downloaded, in a few words: "MP4 · 1080p · ~245 MB". */
  export function formatSummary(options: Options, video: Video | null): string {
    const audio = isAudio(options.preset);
    const cap = audio ? null : options.maxHeight;
    const pick = video?.picks.find((e) => e.preset === options.preset && e.maxHeight === cap) ?? null;
    const parts = [presetTag[options.preset]];
    if (!audio) {
      const height = pick?.height ?? options.maxHeight;
      parts.push(height ? short(height) : "Highest");
    }
    const trim = options.trim;
    if (trim) parts.push(`${clock(trim.start)}–${clock(trim.end)}`);
    if (pick?.bytes != null) {
      const share = trim && video?.duration ? Math.min(1, Math.max(0, (trim.end - trim.start) / video.duration)) : 1;
      parts.push(`~${bytes(pick.bytes * share)}`);
    }
    return parts.join(" · ");
  }
</script>

<script lang="ts">
  import type { DownloadOptions } from "../bindings/DownloadOptions";
  import type { FormatPick } from "../bindings/FormatPick";
  import type { Preset } from "../bindings/Preset";
  import type { VideoInfo } from "../bindings/VideoInfo";
  import {
    formatBitrate,
    formatBytes,
    formatClock,
    formatClockPrecise,
    formatFps,
    formatSampleRate,
    parseClock,
  } from "../format";
  import {
    COMPATIBLE_MAX_HEIGHT,
    HEIGHT_CHOICES,
    channelsText,
    codecName,
    fileTypeText,
    heightShort,
    isAudioPreset,
    languageName,
    presetOptions,
  } from "../messages";
  import Icon from "./Icon.svelte";
  import PresetPicker from "./PresetPicker.svelte";
  import ResolutionSelect, { type Choice } from "./ResolutionSelect.svelte";

  let {
    options = $bindable(),
    video = null,
    allowTrim = true,
    trimError = $bindable(null),
  }: {
    options: DownloadOptions;
    /** The fetched video, for its real resolutions, sizes, length and subtitle languages. */
    video?: VideoInfo | null;
    /** Off for playlists and lists of links: a time range belongs to one video. */
    allowTrim?: boolean;
    /** Why the time range is invalid, or null. */
    trimError?: string | null;
  } = $props();

  const id = $props.id();
  const LANG = /^[A-Za-z0-9][A-Za-z0-9_-]{0,23}$/;

  const audio = $derived(isAudioPreset(options.preset));
  const presetDetail = $derived(presetOptions.find((p) => p.id === options.preset)?.detail ?? "");
  const heights = $derived.by(() => {
    let list = video?.heights.length ? video.heights : HEIGHT_CHOICES;
    if (options.preset === "compatible") list = list.filter((h) => h <= COMPATIBLE_MAX_HEIGHT);
    // Keep a remembered cap selectable even if this video doesn't offer that size.
    const cap = options.maxHeight;
    if (cap != null && !list.includes(cap)) list = [...list, cap].sort((a, b) => b - a);
    return list;
  });

  // The compatible preset tops out at 1080p; a higher cap would mean nothing there.
  $effect(() => {
    if (options.preset === "compatible" && (options.maxHeight ?? 0) > COMPATIBLE_MAX_HEIGHT) {
      options.maxHeight = null;
    }
  });

  // ---- size estimates (computed in Rust from the formats on offer) ----
  /** A time range keeps roughly that share of the file. */
  const share = $derived.by(() => {
    const t = options.trim;
    if (!t || !video?.duration) return 1;
    return Math.min(1, Math.max(0, (t.end - t.start) / video.duration));
  });

  function estimate(preset: Preset, cap: number | null): FormatPick | null {
    return video?.picks.find((e) => e.preset === preset && e.maxHeight === cap) ?? null;
  }

  function sizeText(e: FormatPick | null): string | null {
    return e?.bytes != null ? `~${formatBytes(e.bytes * share)}` : null;
  }

  const choices = $derived.by((): Choice[] => {
    const preset = options.preset;
    const top = estimate(preset, null);
    const topLabel = top?.height
      ? `Highest · ${heightShort(top.height)}`
      : preset === "compatible"
        ? `Highest (up to ${COMPATIBLE_MAX_HEIGHT}p)`
        : "Highest available";
    const out: Choice[] = [{ value: null, label: topLabel, hint: sizeText(top) }];
    for (const h of heights) {
      const e = estimate(preset, h);
      // The format chosen can be smaller than the cap (no H.264 at that size, say).
      const picked = e?.height && e.height !== h ? `gets ${heightShort(e.height)}` : null;
      const hint = [picked, sizeText(e)].filter(Boolean).join(" · ");
      out.push({ value: h, label: heightShort(h), hint: hint || null });
    }
    return out;
  });

  const audioSize = $derived(audio ? sizeText(estimate(options.preset, null)) : null);

  // ---- what the chosen preset and resolution would download ----
  const pick = $derived(estimate(options.preset, audio ? null : options.maxHeight));
  /** Several audio languages on offer: then the one picked is worth naming. */
  const dubbed = $derived(new Set(video?.audioOffers.map((a) => a.language)).size > 1);

  function streamText(codec: string | null, bitrate: number | null): string {
    return [codec && codecName(codec), bitrate && formatBitrate(bitrate)].filter(Boolean).join(" ");
  }

  /** "1920×1080 · 30 fps · H.264 4.5 Mbit/s · AAC 130 kbit/s stereo · MP4 file". */
  const spec = $derived.by((): string[] => {
    if (!pick) return [];
    const parts: string[] = [];
    const v = pick.video;
    if (v) {
      if (v.width && v.height) parts.push(`${v.width}×${v.height}`);
      else if (pick.height) parts.push(heightShort(pick.height));
      if (v.fps) parts.push(formatFps(v.fps));
      if (v.dynamicRange && v.dynamicRange.toUpperCase() !== "SDR") parts.push(v.dynamicRange);
      const stream = streamText(v.codec, v.bitrate);
      if (stream) parts.push(stream);
    }
    const a = pick.audio;
    if (a) {
      let stream = streamText(a.codec, a.bitrate);
      if (audio && a.sampleRate) stream = [stream, formatSampleRate(a.sampleRate)].filter(Boolean).join(", ");
      if (a.channels && stream) stream += ` ${channelsText(a.channels)}`;
      if (a.language && dubbed) stream = [stream, languageName(a.language)].filter(Boolean).join(", ");
      // MP3 is made from the best audio; what it starts from limits its quality.
      if (stream && options.preset === "mp3" && a.codec !== "mp3") stream = `Converted from ${stream}`;
      if (stream) parts.push(stream);
    }
    if (pick.ext) parts.push(fileTypeText(pick.ext));
    return parts;
  });

  /** Fills in a time range and opens More options (a chapter's "Download only this part"). */
  export function clipTo(start: number, end: number) {
    if (!allowTrim) return;
    startText = formatClockPrecise(start);
    endText = formatClockPrecise(end);
    trimOn = true;
    extrasOpen = true;
  }

  // ---- more options ----
  let extrasOpen = $state(false);

  // ---- time range ----
  let trimOn = $state(false);
  let startText = $state("0:00");
  let endText = $state("");
  let precise = $state(false);
  let lastVideoId: string | null | undefined;

  // A new video starts without a time range, ending at its full length.
  $effect(() => {
    const vid = video?.id ?? null;
    if (vid === lastVideoId) return;
    lastVideoId = vid;
    trimOn = false;
    precise = false;
    startText = "0:00";
    endText = video?.duration ? formatClock(video.duration) : "";
  });

  $effect(() => {
    if (!trimOn || !allowTrim) {
      options.trim = null;
      trimError = null;
      return;
    }
    const start = parseClock(startText);
    const end = parseClock(endText);
    let error: string | null = null;
    if (start == null || end == null) error = "Enter times as minutes:seconds, like 1:30 or 1:02:03";
    else if (end - start < 1) error = "The end must be at least 1 second after the start";
    else if (video?.duration && end > video.duration + 1) {
      error = `This video is ${formatClock(video.duration)} long`;
    }
    trimError = error;
    options.trim = error || start == null || end == null ? null : { start, end, precise };
  });

  // ---- subtitles ----
  /** The system's language, then English: "th, en" on a Thai system, "en" on an English one. */
  function systemLangs(): string {
    const own = (navigator.language || "en").split("-")[0].toLowerCase();
    return [...new Set([own, "en"])].filter((l) => LANG.test(l)).join(", ");
  }

  let subsOn = $state(options.subtitleLangs.length > 0);
  let langsText = $state(options.subtitleLangs.length ? options.subtitleLangs.join(", ") : systemLangs());

  const langs = $derived([
    ...new Set(
      langsText
        .split(/[\s,]+/)
        .map((l) => l.trim())
        .filter(Boolean),
    ),
  ]);
  const badLang = $derived(langs.find((l) => !LANG.test(l)) ?? (langs.length > 10 ? "…" : null));
  const subsBlocked = $derived(
    audio ? "Only for video" : trimOn ? "Off while trimming (the subtitles wouldn't match the clip)" : null,
  );
  const offered = $derived(
    video ? [...new Set([...video.subtitleLangs, ...video.autoCaptionLangs])].slice(0, 16) : [],
  );

  $effect(() => {
    options.subtitleLangs = subsOn && !badLang ? langs : [];
  });

  function toggleLang(lang: string) {
    const next = langs.includes(lang) ? langs.filter((l) => l !== lang) : [...langs, lang];
    langsText = next.join(", ");
    subsOn = next.length > 0;
  }

  const summary = $derived.by(() => {
    const parts: string[] = [];
    if (options.trim) {
      parts.push(`Trim ${formatClockPrecise(options.trim.start)}–${formatClockPrecise(options.trim.end)}`);
    }
    if (!audio && !trimOn && options.subtitleLangs.length) parts.push(`Subtitles ${options.subtitleLangs.join(", ")}`);
    if (options.embedThumbnail) parts.push("Thumbnail");
    if (options.embedMetadata) parts.push("Video info");
    return parts.length ? parts.join(" · ") : "Nothing embedded";
  });
</script>

<div class="format">
  <div class="row top">
    <PresetPicker bind:value={options.preset} describedby="{id}-detail" />
    {#if !audio}
      <div class="res">
        <span id="{id}-res" class="label">Resolution</span>
        <ResolutionSelect bind:value={options.maxHeight} {choices} labelledby="{id}-res" />
      </div>
    {:else if audioSize}
      <p class="res muted">Estimated size <span class="num">{audioSize}</span></p>
    {/if}
  </div>

  {#if spec.length}
    <p class="spec num" title="What the site lists for this choice. The finished file can differ a little.">
      <span class="spec-label">You'll get</span>
      {#each spec as part, i (i)}
        {#if i > 0}<span class="sep" aria-hidden="true">·</span>{/if}
        <span class="part">{part}</span>
      {/each}
    </p>
  {/if}

  <div class="row">
    <p id="{id}-detail" class="detail">{presetDetail}</p>
    <button
      type="button"
      class="toggle"
      aria-expanded={extrasOpen}
      aria-controls={extrasOpen ? `${id}-extras` : undefined}
      onclick={() => (extrasOpen = !extrasOpen)}
    >
      More options
      <span class="summary">{summary}</span>
      <Icon name="chevronDown" size={14} class={extrasOpen ? "chev open" : "chev"} />
    </button>
  </div>

  {#if extrasOpen}
    <div id="{id}-extras" class="groups">
      <div class="group">
        <label class="check">
          <input type="checkbox" bind:checked={trimOn} disabled={!allowTrim} />
          <Icon name="scissors" size={15} />
          <span>Trim to a time range</span>
        </label>
        {#if !allowTrim}
          <p class="sub muted">A time range can be set when downloading one video at a time.</p>
        {:else if trimOn}
          <div class="trim sub">
            <label>
              Start
              <input class="input time num" type="text" inputmode="numeric" bind:value={startText} placeholder="0:00" />
            </label>
            <span class="muted">to</span>
            <label>
              End
              <input class="input time num" type="text" inputmode="numeric" bind:value={endText} placeholder="1:30" />
            </label>
          </div>
          <label class="check sub">
            <input type="checkbox" bind:checked={precise} />
            <span>
              Cut at the exact second (re-encodes, slower)
              <span class="muted">Otherwise the cut falls on the nearest keyframe and may be a few seconds off.</span>
            </span>
          </label>
          {#if trimError}
            <p class="sub invalid"><Icon name="alert" size={13} /> {trimError}</p>
          {/if}
        {/if}
      </div>

      <div class="group">
        <label class="check">
          <input type="checkbox" bind:checked={subsOn} disabled={subsBlocked != null} />
          <Icon name="captions" size={15} />
          <span>Embed subtitles</span>
        </label>
        {#if subsBlocked}
          <p class="sub muted">{subsBlocked}</p>
        {:else if subsOn}
          <div class="sub langs">
            <label for="{id}-langs">Languages</label>
            <input id="{id}-langs" class="input" type="text" bind:value={langsText} placeholder="en, ja" spellcheck="false" />
            <label class="check">
              <input type="checkbox" bind:checked={options.autoSubtitles} />
              <span>Use automatic captions when there are no regular ones</span>
            </label>
          </div>
          {#if badLang}
            <p class="sub invalid">
              <Icon name="alert" size={13} />
              Invalid language code: {badLang} (use codes like en, ja or zh-Hans, separated by commas, up to 10)
            </p>
          {/if}
          {#if offered.length}
            <div class="sub offered">
              <span class="muted">This video has:</span>
              {#each offered as lang (lang)}
                <button
                  type="button"
                  class={["lang", { on: langs.includes(lang) }]}
                  aria-pressed={langs.includes(lang)}
                  onclick={() => toggleLang(lang)}
                  title={video?.subtitleLangs.includes(lang) ? "Subtitles" : "Automatic captions"}
                >
                  {lang}{video?.subtitleLangs.includes(lang) ? "" : "*"}
                </button>
              {/each}
            </div>
          {:else if video}
            <p class="sub muted">This video has no subtitles.</p>
          {/if}
        {/if}
      </div>

      <div class="group">
        <label class="check">
          <input type="checkbox" bind:checked={options.embedMetadata} />
          <Icon name="fileText" size={15} />
          <span>Embed video info (title, channel, date, description and chapters)</span>
        </label>
        <label class="check">
          <input type="checkbox" bind:checked={options.embedThumbnail} />
          <Icon name="image" size={15} />
          <span>Embed thumbnail</span>
        </label>
      </div>
    </div>
  {/if}
</div>

<style>
  .format {
    display: flex;
    flex-direction: column;
    gap: 10px;
  }

  /* Formats left, resolution right; in a narrow column the resolution wraps
     under the formats and starts at the left instead of hanging on the right. */
  .top {
    justify-content: space-between;
  }

  .row {
    display: flex;
    align-items: center;
    gap: 10px 12px;
    flex-wrap: wrap;
  }

  .res {
    display: flex;
    align-items: center;
    gap: 8px;
    font-size: 13px;
  }

  .label {
    color: var(--muted);
    font-size: 13px;
  }

  .detail {
    flex: 1;
    min-width: 240px;
    color: var(--muted);
    font-size: 13px;
  }

  /* One fact per piece; lines break between pieces, never inside one. */
  .spec {
    display: flex;
    flex-wrap: wrap;
    align-items: baseline;
    gap: 2px 7px;
    padding: 7px 10px;
    border: 1px solid var(--hairline);
    border-radius: var(--radius-sm);
    background: var(--well);
    color: var(--text-2);
    font-size: 13px;
  }

  .spec-label {
    margin-right: 3px;
    color: var(--muted);
  }

  .part {
    white-space: nowrap;
  }

  .sep {
    color: var(--subtle);
  }

  .toggle {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    max-width: 100%;
    height: 30px;
    margin-left: auto;
    padding: 0 6px 0 8px;
    border: 0;
    border-radius: 7px;
    background: transparent;
    font-size: 13px;
    font-weight: 500;
    cursor: pointer;
  }

  .toggle:hover {
    background: var(--field);
  }

  .summary {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    color: var(--muted);
    font-weight: 400;
  }

  .toggle :global(.chev) {
    flex: none;
    color: var(--subtle);
    transition: transform 0.15s;
  }

  .toggle :global(.chev.open) {
    transform: rotate(180deg);
  }

  .groups {
    display: flex;
    flex-direction: column;
    gap: 14px;
    padding: 14px;
    border: 1px solid var(--hairline);
    border-radius: var(--radius);
    background: var(--well);
  }

  .group {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }

  .check {
    display: flex;
    align-items: flex-start;
    gap: 8px;
    cursor: pointer;
  }

  .check :global(svg) {
    flex: none;
    margin-top: 3px;
    color: var(--muted);
  }

  .check input {
    flex: none;
    width: 16px;
    height: 16px;
    margin: 3px 0 0;
  }

  .check:has(input:disabled) {
    cursor: default;
    color: var(--muted);
  }

  .sub {
    margin-left: 24px;
    font-size: 13px;
  }

  .trim {
    display: flex;
    align-items: center;
    gap: 10px;
    flex-wrap: wrap;
  }

  .trim label {
    display: flex;
    align-items: center;
    gap: 6px;
  }

  .time {
    width: 96px;
    height: 32px;
  }

  .langs {
    display: flex;
    align-items: center;
    gap: 8px 10px;
    flex-wrap: wrap;
  }

  .langs .input {
    width: 160px;
    height: 32px;
  }

  .offered {
    display: flex;
    align-items: center;
    gap: 4px;
    flex-wrap: wrap;
  }

  .lang {
    height: 24px;
    padding: 0 8px;
    border: 1px solid var(--border-strong);
    border-radius: var(--radius-xs);
    background: transparent;
    color: var(--text-2);
    font-size: 12px;
    cursor: pointer;
  }

  .lang:hover {
    border-color: var(--border-hover);
  }

  .lang.on {
    border-color: var(--accent);
    background: var(--accent-soft);
    color: var(--text);
    font-weight: 600;
  }

  .invalid {
    display: flex;
    align-items: center;
    gap: 6px;
    color: var(--danger);
  }
</style>
