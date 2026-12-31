<script lang="ts">
  import type { DownloadOptions } from "../bindings/DownloadOptions";
  import type { SponsorBlock } from "../bindings/SponsorBlock";
  import type { VideoCodec } from "../bindings/VideoCodec";
  import type { VideoInfo } from "../bindings/VideoInfo";
  import {
    formatBitrate,
    formatClock,
    formatClockPrecise,
    formatFps,
    formatSampleRate,
    parseClock,
  } from "../format";
  import {
    COMPATIBLE_MAX_HEIGHT,
    HEIGHT_CHOICES,
    audioLanguageName,
    channelsText,
    codecName,
    fileTypeText,
    heightShort,
    isAudioPreset,
    presetOptions,
  } from "../messages";
  import {
    CLIP_PROXY_ERROR,
    audioTracksFor,
    expectedPick,
    ffmpegCanUseProxy,
    sizeText,
    trimShare,
    trimText,
  } from "../options";
  import { settings } from "../settings.svelte";
  import Icon from "./Icon.svelte";
  import PresetPicker from "./PresetPicker.svelte";
  import Select, { type Choice } from "./Select.svelte";

  let {
    options = $bindable(),
    video = null,
    allowTrim = true,
    live = false,
    trimError = $bindable(null),
    langError = $bindable(null),
  }: {
    options: DownloadOptions;
    /** The fetched video, for its real resolutions, sizes, length and subtitle languages. */
    video?: VideoInfo | null;
    /** Off for playlists and lists of links: a time range belongs to one video. */
    allowTrim?: boolean;
    /** A live stream, to be recorded: whole, without subtitles, chapters or
     *  SponsorBlock (none of them exist for it yet). Rust leaves them out too. */
    live?: boolean;
    /** Why the time range is invalid, or null. */
    trimError?: string | null;
    /** What's wrong with the subtitle languages written, or null. */
    langError?: string | null;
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
  const share = $derived(trimShare(options.trim, video?.duration));

  const choices = $derived.by((): Choice<number | null>[] => {
    const preset = options.preset;
    const top = expectedPick(video, options, null);
    const topLabel = top?.height
      ? `Highest · ${heightShort(top.height)}`
      : preset === "compatible"
        ? `Highest (up to ${COMPATIBLE_MAX_HEIGHT}p)`
        : "Highest available";
    const out: Choice<number | null>[] = [{ value: null, label: topLabel, hint: sizeText(top, share) }];
    for (const h of heights) {
      const e = expectedPick(video, options, h);
      // The format chosen can be smaller than the cap (no H.264 at that size, say).
      const picked = e?.height && e.height !== h ? `gets ${heightShort(e.height)}` : null;
      const hint = [picked, sizeText(e, share)].filter(Boolean).join(" · ");
      out.push({ value: h, label: heightShort(h), hint: hint || null });
    }
    return out;
  });

  const audioSize = $derived(audio ? sizeText(expectedPick(video, options), share) : null);

  // ---- audio language (dubbed videos; the one chosen is remembered as preferred) ----
  /** Not a language code: one track for every language. */
  const ALL = "*";
  const languages = $derived(live ? [] : (video?.audioLanguages ?? []));
  const original = $derived(languages.find((l) => l.original) ?? null);
  const audioChoices = $derived.by((): Choice<string | null>[] => {
    if (live) return [];
    if (!video) {
      // A playlist or a list of links (no time range for those), whose videos'
      // languages aren't known yet: the language preferred is kept for those that
      // have it, or dropped. Nothing while one video's details are on their way.
      const code = options.audioLanguage;
      return code && !allowTrim
        ? [
            { value: null, label: "Original" },
            { value: code, label: `${audioLanguageName(code)}, where offered` },
          ]
        : [];
    }
    if (languages.length < 2) return [];
    const head = { value: null, label: original ? `Original · ${audioLanguageName(original.code)}` : "Default" };
    const others = languages
      .filter((l) => l !== original)
      .map((l) => ({ value: l.code, label: audioLanguageName(l.code) }))
      .sort((a, b) => a.label.localeCompare(b.label));
    const all = audio ? [] : [{ value: ALL, label: `All ${languages.length} languages` }];
    return [head, ...others, ...all];
  });
  const audioValue = $derived.by((): string | null => {
    if (!video) return options.audioLanguage;
    const tracks = audioTracksFor(options, video);
    return tracks.length > 1 ? ALL : (tracks[0] ?? null);
  });

  /** All: the language preferred plays first, then the original, then the rest.
   *  Another: preferred from now on, for this video and the next. */
  function chooseAudio(value: string | null) {
    if (value !== ALL) {
      options.audioTracks = [];
      options.audioLanguage = value;
      return;
    }
    const preferred = audioTracksFor({ ...options, audioTracks: [] }, video);
    const codes = [...preferred, original?.code, ...languages.map((l) => l.code)];
    options.audioTracks = [...new Set(codes.filter((c): c is string => c != null))];
  }

  // ---- what the chosen preset, resolution, codec and audio would download ----
  const pick = $derived(expectedPick(video, options));
  /** Several audio languages on offer: then the one picked is worth naming. */
  const dubbed = $derived(languages.length > 1);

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
      if (pick.tracks > 1) stream = [stream, `${pick.tracks} languages`].filter(Boolean).join(", ");
      else if (a.language && dubbed) stream = [stream, audioLanguageName(a.language)].filter(Boolean).join(", ");
      // MP3 is made from the best audio; what it starts from limits its quality.
      if (stream && options.preset === "mp3" && a.codec !== "mp3") stream = `Converted from ${stream}`;
      if (stream) parts.push(stream);
    }
    if (pick.ext) parts.push(fileTypeText(pick.ext));
    return parts;
  });

  /** Fills in a time range and opens More options (a chapter's "Download only this chapter"). */
  export function clipTo(start: number, end: number) {
    if (!allowTrim || live) return;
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
    if (!trimOn || !allowTrim || live) {
      options.trim = null;
      trimError = null;
      return;
    }
    const start = parseClock(startText);
    const end = parseClock(endText);
    let error: string | null = null;
    if (!ffmpegCanUseProxy(settings.value?.network.proxy)) error = CLIP_PROXY_ERROR;
    else if (start == null || end == null) error = "Enter times as minutes:seconds, like 1:30 or 1:02:03";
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
  /** What's wrong with the languages written, if anything (Rust takes up to 10). */
  const langProblem = $derived.by(() => {
    const bad = langs.find((l) => !LANG.test(l));
    if (bad) return `Invalid language code: ${bad} (use codes like en, ja or zh-Hans, separated by commas)`;
    return langs.length > 10 ? `Up to 10 languages, not ${langs.length}` : null;
  });
  const subsBlocked = $derived(
    live
      ? "Not for a live recording"
      : audio
        ? "Only for video"
        : trimOn
          ? "Off while trimming (the subtitles wouldn't match the clip)"
          : null,
  );
  const offered = $derived(
    video ? [...new Set([...video.subtitleLangs, ...video.autoCaptionLangs])].slice(0, 16) : [],
  );

  $effect(() => {
    options.subtitleLangs = subsOn && !langProblem ? langs : [];
  });

  // A bad code holds Download back (compose.blockReason): the subtitles asked
  // for aren't left out without a word.
  $effect(() => {
    langError = subsOn && !subsBlocked ? langProblem : null;
  });

  function toggleLang(lang: string) {
    const next = langs.includes(lang) ? langs.filter((l) => l !== lang) : [...langs, lang];
    langsText = next.join(", ");
    subsOn = next.length > 0;
  }

  // ---- chapters and sponsor segments (their times are the whole video's) ----
  /** One file per chapter: offered for a video that has chapters. Playlists and
   *  lists of links never split (compose.svelte.ts leaves it off for them). */
  const chapterCount = $derived(video?.chapters.length ?? 0);
  const canSplit = $derived(!live && chapterCount > 1);
  // A video without chapters can't be split; nor can a clip of one. (Not while the
  // details are on their way: "Download with other options…" sets it beforehand.)
  $effect(() => {
    if (options.splitChapters && (trimOn || (video != null && !canSplit))) options.splitChapters = false;
  });

  // ---- video codec (best quality only; remembered with the other options) ----
  const CODEC_CHOICES: { id: VideoCodec | null; label: string }[] = [
    { id: null, label: "Any" },
    { id: "av1", label: codecName("av1") },
    { id: "vp9", label: codecName("vp9") },
    { id: "h264", label: codecName("h264") },
  ];
  /** Why the codec choice doesn't apply to this download, or null. */
  const codecBlocked = $derived(
    audio ? "Only for video" : options.preset !== "best" ? "Only for Best quality. MP4 video is always H.264." : null,
  );
  /** "AV1 up to 1080p · VP9 up to 4K · H.264 up to 1080p": the video's own, best first. */
  const codecsOffered = $derived.by(() => {
    const offers = video?.videoOffers ?? [];
    const parts = CODEC_CHOICES.flatMap(({ id, label }) => {
      const top = id ? offers.find((o) => o.codecs.includes(id)) : undefined;
      return top ? [`${label} up to ${heightShort(top.height)}`] : [];
    });
    return parts.length ? parts.join(" · ") : null;
  });

  const SPONSOR_CHOICES: { id: SponsorBlock; label: string }[] = [
    { id: "off", label: "Keep" },
    { id: "mark", label: "Mark as chapters" },
    { id: "remove", label: "Remove" },
  ];
  /** Why the sponsor choice can't be used for this download, or null. Kept as chosen
   *  for the next video either way, as it's remembered like the other extras. */
  const sponsorBlocked = $derived(
    live
      ? "Not for a live recording (no segments are marked yet)"
      : trimOn
        ? "Off while trimming (the segments' times are for the whole video)"
        : video && video.extractor !== "Youtube"
          ? "Only for YouTube videos"
          : null,
  );

  const summary = $derived.by(() => {
    const parts: string[] = [];
    if (options.trim) parts.push(`Trim ${trimText(options.trim)}`);
    if (canSplit && options.splitChapters) parts.push("By chapter");
    if (!codecBlocked && options.videoCodec) parts.push(codecName(options.videoCodec));
    if (!audio && !trimOn && !live && options.subtitleLangs.length) {
      parts.push(`Subtitles ${options.subtitleLangs.join(", ")}${options.subtitleFiles ? " + .srt" : ""}`);
    }
    if (!sponsorBlocked && options.sponsorBlock !== "off") {
      parts.push(options.sponsorBlock === "remove" ? "Sponsors removed" : "Sponsors marked");
    }
    if (options.embedThumbnail || options.thumbnailFile) parts.push("Thumbnail");
    if (options.embedMetadata) parts.push("Video info");
    return parts.length ? parts.join(" · ") : "Nothing extra";
  });
  /** What in here holds Download back, said beside the button even with these
   *  options folded away (the words compose.blockReason uses). */
  const problem = $derived(
    langError
      ? "Fix the subtitle languages"
      : trimError === CLIP_PROXY_ERROR
        ? "Clips need an http:// proxy"
        : trimError
          ? "Fix the time range"
          : null,
  );
</script>

<div class="format">
  <div class="row top">
    <PresetPicker bind:value={options.preset} describedby="{id}-detail" />
    <div class="picks">
      {#if !audio}
        <div class="res">
          <span id="{id}-res" class="label">Resolution</span>
          <Select bind:value={options.maxHeight} {choices} labelledby="{id}-res" />
        </div>
      {/if}
      {#if audioChoices.length}
        <div class="res">
          <span id="{id}-audio" class="label">Audio</span>
          <Select bind:value={() => audioValue, chooseAudio} choices={audioChoices} labelledby="{id}-audio" />
        </div>
      {/if}
      {#if audio && audioSize}
        <p class="res muted">Estimated size <span class="num">{audioSize}</span></p>
      {/if}
    </div>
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
      <span class={["summary", { problem }]}>{problem ?? summary}</span>
      <Icon name="chevronDown" size={14} class={extrasOpen ? "chev open" : "chev"} />
    </button>
  </div>

  {#if extrasOpen}
    <div id="{id}-extras" class="groups">
      <div class="group">
        <label class="check">
          <input type="checkbox" bind:checked={trimOn} disabled={!allowTrim || live} />
          <Icon name="scissors" size={15} />
          <span>Trim to a time range</span>
        </label>
        {#if live}
          <p class="sub muted">A recording keeps the stream from when it starts until it ends or you stop it.</p>
        {:else if !allowTrim}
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

      {#if canSplit}
        <div class="group">
          <label class="check">
            <input type="checkbox" bind:checked={options.splitChapters} disabled={trimOn} />
            <Icon name="files" size={15} />
            <span>
              One file per chapter
              <span class="muted">
                {chapterCount} files, numbered in order, in a folder named after the video.
              </span>
            </span>
          </label>
          {#if trimOn}
            <p class="sub muted">Off while trimming (a clip keeps its part of the video in one file)</p>
          {/if}
        </div>
      {/if}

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
            <input
              id="{id}-langs"
              class="input"
              type="text"
              bind:value={langsText}
              placeholder="en, ja"
              spellcheck="false"
              aria-invalid={langProblem ? "true" : undefined}
              aria-describedby={langProblem ? `${id}-langs-problem` : undefined}
            />
            <label class="check">
              <input type="checkbox" bind:checked={options.autoSubtitles} />
              <span>Use automatic captions when there are no regular ones</span>
            </label>
          </div>
          <label class="check sub">
            <input type="checkbox" bind:checked={options.subtitleFiles} />
            <span>
              Also save them as .srt files
              <span class="muted">Next to the video, for players and editors that read subtitle files.</span>
            </span>
          </label>
          {#if langProblem}
            <p class="sub invalid" id="{id}-langs-problem">
              <Icon name="alert" size={13} />
              {langProblem}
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
        <div class="line">
          <Icon name="video" size={15} />
          <span id="{id}-codec">Video codec</span>
        </div>
        <div class="sub choices" role="radiogroup" aria-labelledby="{id}-codec" aria-describedby="{id}-codec-hint">
          {#each CODEC_CHOICES as choice (choice.label)}
            <label class={["choice", { selected: options.videoCodec === choice.id, off: codecBlocked }]}>
              <input
                type="radio"
                name="{id}-codec"
                class="sr-only"
                checked={options.videoCodec === choice.id}
                onchange={() => (options.videoCodec = choice.id)}
                disabled={codecBlocked != null}
              />
              {choice.label}
            </label>
          {/each}
        </div>
        <p id="{id}-codec-hint" class="sub muted">
          {#if codecBlocked}
            {codecBlocked}
          {:else}
            AV1 makes the smallest files, but older devices can't play it. H.264 plays almost anywhere. A video
            without the codec chosen comes in the next best one.
            {#if codecsOffered}<span class="offers">This video has {codecsOffered}.</span>{/if}
          {/if}
        </p>
      </div>

      <div class="group">
        <div class="line">
          <Icon name="skip" size={15} />
          <span id="{id}-sponsor">Sponsored segments</span>
        </div>
        <!-- Native radios, like the formats: arrow keys move between the choices. -->
        <div class="sub choices" role="radiogroup" aria-labelledby="{id}-sponsor" aria-describedby="{id}-sponsor-hint">
          {#each SPONSOR_CHOICES as choice (choice.id)}
            <label class={["choice", { selected: options.sponsorBlock === choice.id, off: sponsorBlocked }]}>
              <input
                type="radio"
                name="{id}-sponsor"
                class="sr-only"
                value={choice.id}
                bind:group={options.sponsorBlock}
                disabled={sponsorBlocked != null}
              />
              {choice.label}
            </label>
          {/each}
        </div>
        <p id="{id}-sponsor-hint" class="sub muted">
          {#if sponsorBlocked}
            {sponsorBlocked}
          {:else}
            Sponsor reads, self-promotion and reminders to subscribe, as marked by SponsorBlock's viewers. YouTube
            videos only, and only looked up when you choose Mark or Remove.
          {/if}
        </p>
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
        <label class="check">
          <input type="checkbox" bind:checked={options.thumbnailFile} />
          <Icon name="download" size={15} />
          <span>
            Save the thumbnail as an image file
            <span class="muted">A .jpg next to the video.</span>
          </span>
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

  /* The resolution and audio menus stay together, wrapping as one. */
  .picks {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 10px 16px;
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

  .summary.problem {
    color: var(--danger);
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

  /* A heading for choices that aren't a checkbox: the icon where a box would be. */
  .line {
    display: flex;
    align-items: center;
    gap: 8px;
  }

  .line :global(svg) {
    flex: none;
    color: var(--muted);
  }

  /* Smaller than the formats' segments: a setting among the extras. */
  .choices {
    display: inline-flex;
    flex-wrap: wrap;
    width: fit-content;
    gap: 2px;
    padding: 3px;
    border: 1px solid var(--border);
    border-radius: 8px;
  }

  .choice {
    display: inline-flex;
    align-items: center;
    height: 26px;
    padding: 0 10px;
    border: 1px solid transparent;
    border-radius: 6px;
    color: var(--muted);
    white-space: nowrap;
    cursor: pointer;
    transition:
      color 0.12s,
      background-color 0.12s;
  }

  .choice:hover {
    color: var(--text);
  }

  .choice.selected {
    border-color: var(--accent);
    background: var(--accent-soft);
    color: var(--text);
    font-weight: 600;
  }

  .choice:has(:focus-visible) {
    outline: 2px solid var(--accent-text);
    outline-offset: 2px;
  }

  .choice.off {
    color: var(--disabled-text);
    cursor: default;
  }

  .choice.off.selected {
    border-color: var(--border-strong);
    background: transparent;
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

  .offers {
    display: block;
    margin-top: 2px;
  }
</style>
