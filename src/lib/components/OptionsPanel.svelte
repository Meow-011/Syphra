<script lang="ts">
  import type { DownloadOptions } from "../bindings/DownloadOptions";
  import type { VideoInfo } from "../bindings/VideoInfo";
  import { formatClock, formatClockPrecise, parseClock } from "../format";
  import { COMPATIBLE_MAX_HEIGHT, HEIGHT_CHOICES, heightText, isAudioPreset } from "../messages";
  import Icon from "./Icon.svelte";

  let {
    options = $bindable(),
    video = null,
    allowTrim = true,
    trimError = $bindable(null),
  }: {
    options: DownloadOptions;
    /** The fetched video, for its real resolutions, length and subtitle languages. */
    video?: VideoInfo | null;
    /** Off for playlists: a time range belongs to one video. */
    allowTrim?: boolean;
    /** Why the time range is invalid, or null. */
    trimError?: string | null;
  } = $props();

  const LANG = /^[A-Za-z0-9][A-Za-z0-9_-]{0,23}$/;

  const audio = $derived(isAudioPreset(options.preset));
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

  // ---- time range ----
  let trimOn = $state(false);
  let startText = $state("0:00");
  let endText = $state("");
  let precise = $state(false);
  let lastVideoId: string | null | undefined;

  // A new video starts without a time range, ending at its full length.
  $effect(() => {
    const id = video?.id ?? null;
    if (id === lastVideoId) return;
    lastVideoId = id;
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
  const subsBlocked = $derived(audio ? "ใช้ได้กับวิดีโอเท่านั้น" : trimOn ? "ปิดอยู่เมื่อตัดช่วงเวลา (คำบรรยายจะไม่ตรงกับคลิป)" : null);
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
    const embeds = [options.embedMetadata && "ข้อมูลวิดีโอ", options.embedThumbnail && "ภาพปก"].filter(Boolean);
    parts.push(embeds.length ? `ฝัง${embeds.join("และ")}` : "ไม่ฝังข้อมูล");
    return parts.join(" · ");
  });
</script>

{#if !audio}
  <div class="row">
    <label for="max-height" class="label">ความละเอียดสูงสุด</label>
    <select id="max-height" class="input select" bind:value={options.maxHeight}>
      <option value={null}>
        {options.preset === "compatible" ? `สูงสุดที่มี (ไม่เกิน ${COMPATIBLE_MAX_HEIGHT}p)` : "สูงสุดที่มี"}
      </option>
      {#each heights as h (h)}
        <option value={h}>{heightText(h)}</option>
      {/each}
    </select>
  </div>
{/if}

<details class="extras">
  <summary>
    <Icon name="chevronDown" size={14} class="chev" />
    <span class="label">ตัวเลือกเพิ่มเติม</span>
    <span class="muted summary">{summary}</span>
  </summary>

  <div class="groups">
    <div class="group">
      <label class="check">
        <input type="checkbox" bind:checked={trimOn} disabled={!allowTrim} />
        <Icon name="scissors" size={15} />
        <span>ตัดเฉพาะช่วงเวลา</span>
      </label>
      {#if !allowTrim}
        <p class="sub muted">เลือกช่วงเวลาได้เมื่อดาวน์โหลดทีละคลิป</p>
      {:else if trimOn}
        <div class="trim">
          <label>
            เริ่ม
            <input class="input time" type="text" inputmode="numeric" bind:value={startText} placeholder="0:00" />
          </label>
          <span class="muted">ถึง</span>
          <label>
            สิ้นสุด
            <input class="input time" type="text" inputmode="numeric" bind:value={endText} placeholder="1:30" />
          </label>
        </div>
        <label class="check sub">
          <input type="checkbox" bind:checked={precise} />
          <span>ตัดให้ตรงวินาที (เข้ารหัสใหม่ ช้ากว่า) ถ้าไม่เลือกจะตัดที่คีย์เฟรมใกล้ที่สุด อาจคลาดไปไม่กี่วินาที</span>
        </label>
        {#if trimError}
          <p class="sub invalid">{trimError}</p>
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
          <label for="sub-langs">ภาษา</label>
          <input id="sub-langs" class="input" type="text" bind:value={langsText} placeholder="th, en" spellcheck="false" />
          <label class="check">
            <input type="checkbox" bind:checked={options.autoSubtitles} />
            <span>ใช้คำบรรยายอัตโนมัติถ้าไม่มีแบบปกติ</span>
          </label>
        </div>
        {#if badLang}
          <p class="sub invalid">รหัสภาษาไม่ถูกต้อง: {badLang} (ใช้รหัสอย่าง th, en, ja, zh-Hans คั่นด้วยจุลภาค ไม่เกิน 10 ภาษา)</p>
        {/if}
        {#if offered.length}
          <div class="sub chips">
            <span class="muted">คลิปนี้มี:</span>
            {#each offered as lang (lang)}
              <button
                type="button"
                class={["chip", { on: langs.includes(lang) }]}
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
</details>

<style>
  .row {
    display: flex;
    align-items: center;
    gap: 12px;
  }

  .label {
    font-size: 13px;
    font-weight: 600;
    color: var(--muted);
  }

  .select {
    height: 34px;
    min-width: 220px;
    cursor: pointer;
  }

  .extras {
    border: 1px solid var(--border);
    border-radius: var(--radius-sm);
  }

  summary {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 8px 12px;
    cursor: pointer;
    list-style: none;
    min-width: 0;
  }

  summary::-webkit-details-marker {
    display: none;
  }

  summary :global(.chev) {
    flex: none;
    color: var(--muted);
    transition: transform 0.15s;
    transform: rotate(-90deg);
  }

  details[open] summary :global(.chev) {
    transform: none;
  }

  .summary {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-size: 13px;
  }

  .groups {
    display: flex;
    flex-direction: column;
    gap: 14px;
    padding: 4px 14px 14px;
  }

  .group {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }

  .check {
    display: flex;
    align-items: flex-start;
    gap: 8px;
    cursor: pointer;
  }

  .check :global(svg) {
    flex: none;
    margin-top: 4px;
    color: var(--muted);
  }

  .check input {
    margin-top: 5px;
    accent-color: var(--accent);
  }

  .sub {
    margin-left: 24px;
    font-size: 13px;
  }

  .trim {
    display: flex;
    align-items: center;
    gap: 10px;
    margin-left: 24px;
    flex-wrap: wrap;
  }

  .trim label {
    display: flex;
    align-items: center;
    gap: 6px;
    font-size: 13px;
  }

  .time {
    width: 96px;
    height: 32px;
    font-variant-numeric: tabular-nums;
  }

  .langs {
    display: flex;
    align-items: center;
    gap: 8px;
    flex-wrap: wrap;
  }

  .langs .input {
    width: 160px;
    height: 32px;
  }

  .chips {
    display: flex;
    align-items: center;
    gap: 4px;
    flex-wrap: wrap;
  }

  .chip {
    height: 24px;
    padding: 0 8px;
    border: 1px solid var(--border);
    border-radius: 999px;
    background: var(--surface);
    font-size: 12px;
    cursor: pointer;
  }

  .chip.on {
    border-color: var(--accent);
    background: var(--accent-soft);
    color: var(--accent);
    font-weight: 600;
  }

  .invalid {
    color: var(--danger);
  }
</style>
