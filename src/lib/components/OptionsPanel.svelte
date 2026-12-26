<script lang="ts">
  import type { DownloadOptions } from "../bindings/DownloadOptions";
  import type { Preset } from "../bindings/Preset";
  import type { SizeEstimate } from "../bindings/SizeEstimate";
  import type { VideoInfo } from "../bindings/VideoInfo";
  import { formatBytes, formatClock, formatClockPrecise, parseClock } from "../format";
  import { COMPATIBLE_MAX_HEIGHT, HEIGHT_CHOICES, heightShort, isAudioPreset, presetOptions } from "../messages";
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

  function estimate(preset: Preset, cap: number | null): SizeEstimate | null {
    return video?.sizeEstimates.find((e) => e.preset === preset && e.maxHeight === cap) ?? null;
  }

  function sizeText(e: SizeEstimate | null): string | null {
    return e ? `~${formatBytes(e.bytes * share)}` : null;
  }

  const choices = $derived.by((): Choice[] => {
    const preset = options.preset;
    const top = estimate(preset, null);
    const topLabel = top?.height
      ? `สูงสุด · ${heightShort(top.height)}`
      : preset === "compatible"
        ? `สูงสุด (ไม่เกิน ${COMPATIBLE_MAX_HEIGHT}p)`
        : "สูงสุดที่มี";
    const out: Choice[] = [{ value: null, label: topLabel, hint: sizeText(top) }];
    for (const h of heights) {
      const e = estimate(preset, h);
      // The format chosen can be smaller than the cap (no H.264 at that size, say).
      const picked = e?.height && e.height !== h ? `ได้ ${heightShort(e.height)}` : null;
      const hint = [picked, sizeText(e)].filter(Boolean).join(" · ");
      out.push({ value: h, label: heightShort(h), hint: hint || null });
    }
    return out;
  });

  const audioSize = $derived(audio ? sizeText(estimate(options.preset, null)) : null);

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
    if (start == null || end == null) error = "ใส่เวลาแบบ นาที:วินาที เช่น 1:30 หรือ 1:02:03";
    else if (end - start < 1) error = "เวลาสิ้นสุดต้องอยู่หลังเวลาเริ่มอย่างน้อย 1 วินาที";
    else if (video?.duration && end > video.duration + 1) {
      error = `วิดีโอนี้ยาว ${formatClock(video.duration)}`;
    }
    trimError = error;
    options.trim = error || start == null || end == null ? null : { start, end, precise };
  });

  // ---- subtitles ----
  let subsOn = $state(options.subtitleLangs.length > 0);
  let langsText = $state(options.subtitleLangs.length ? options.subtitleLangs.join(", ") : "th, en");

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
    audio ? "ใช้ได้กับวิดีโอเท่านั้น" : trimOn ? "ปิดอยู่เมื่อตัดช่วงเวลา (คำบรรยายจะไม่ตรงกับคลิป)" : null,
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
      parts.push(`ตัด ${formatClockPrecise(options.trim.start)}–${formatClockPrecise(options.trim.end)}`);
    }
    if (!audio && !trimOn && options.subtitleLangs.length) parts.push(`ซับ ${options.subtitleLangs.join(", ")}`);
    if (options.embedThumbnail) parts.push("ภาพปก");
    if (options.embedMetadata) parts.push("ข้อมูลวิดีโอ");
    return parts.length ? parts.join(" · ") : "ไม่ฝังข้อมูล";
  });
</script>

<div class="format">
  <div class="row">
    <PresetPicker bind:value={options.preset} describedby="{id}-detail" />
    {#if !audio}
      <div class="res">
        <span id="{id}-res" class="label">ความละเอียด</span>
        <ResolutionSelect bind:value={options.maxHeight} {choices} labelledby="{id}-res" />
      </div>
    {:else if audioSize}
      <p class="res muted">ขนาดประมาณ <span class="num">{audioSize}</span></p>
    {/if}
  </div>

  <div class="row">
    <p id="{id}-detail" class="detail">{presetDetail}</p>
    <button
      type="button"
      class="toggle"
      aria-expanded={extrasOpen}
      aria-controls={extrasOpen ? `${id}-extras` : undefined}
      onclick={() => (extrasOpen = !extrasOpen)}
    >
      ตัวเลือกเพิ่มเติม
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
          <span>ตัดเฉพาะช่วงเวลา</span>
        </label>
        {#if !allowTrim}
          <p class="sub muted">เลือกช่วงเวลาได้เมื่อดาวน์โหลดทีละคลิป</p>
        {:else if trimOn}
          <div class="trim sub">
            <label>
              เริ่ม
              <input class="input time num" type="text" inputmode="numeric" bind:value={startText} placeholder="0:00" />
            </label>
            <span class="muted">ถึง</span>
            <label>
              สิ้นสุด
              <input class="input time num" type="text" inputmode="numeric" bind:value={endText} placeholder="1:30" />
            </label>
          </div>
          <label class="check sub">
            <input type="checkbox" bind:checked={precise} />
            <span>
              ตัดให้ตรงวินาที (เข้ารหัสใหม่ ช้ากว่า)
              <span class="muted">ถ้าไม่เลือกจะตัดที่คีย์เฟรมใกล้ที่สุด อาจคลาดไปไม่กี่วินาที</span>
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
          <span>ฝังคำบรรยาย (ซับไตเติล)</span>
        </label>
        {#if subsBlocked}
          <p class="sub muted">{subsBlocked}</p>
        {:else if subsOn}
          <div class="sub langs">
            <label for="{id}-langs">ภาษา</label>
            <input id="{id}-langs" class="input" type="text" bind:value={langsText} placeholder="th, en" spellcheck="false" />
            <label class="check">
              <input type="checkbox" bind:checked={options.autoSubtitles} />
              <span>ใช้คำบรรยายอัตโนมัติถ้าไม่มีแบบปกติ</span>
            </label>
          </div>
          {#if badLang}
            <p class="sub invalid">
              <Icon name="alert" size={13} />
              รหัสภาษาไม่ถูกต้อง: {badLang} (ใช้รหัสอย่าง th, en, ja, zh-Hans คั่นด้วยจุลภาค ไม่เกิน 10 ภาษา)
            </p>
          {/if}
          {#if offered.length}
            <div class="sub offered">
              <span class="muted">คลิปนี้มี:</span>
              {#each offered as lang (lang)}
                <button
                  type="button"
                  class={["lang", { on: langs.includes(lang) }]}
                  aria-pressed={langs.includes(lang)}
                  onclick={() => toggleLang(lang)}
                  title={video?.subtitleLangs.includes(lang) ? "คำบรรยายปกติ" : "คำบรรยายอัตโนมัติ"}
                >
                  {lang}{video?.subtitleLangs.includes(lang) ? "" : "*"}
                </button>
              {/each}
            </div>
          {:else if video}
            <p class="sub muted">คลิปนี้ไม่มีคำบรรยาย</p>
          {/if}
        {/if}
      </div>

      <div class="group">
        <label class="check">
          <input type="checkbox" bind:checked={options.embedMetadata} />
          <Icon name="fileText" size={15} />
          <span>ฝังข้อมูลวิดีโอ (ชื่อ ช่อง วันที่ คำอธิบาย และบท)</span>
        </label>
        <label class="check">
          <input type="checkbox" bind:checked={options.embedThumbnail} />
          <Icon name="image" size={15} />
          <span>ฝังภาพปก</span>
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
    margin-left: auto;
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
