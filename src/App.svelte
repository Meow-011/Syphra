<script lang="ts">
  import { onMount, tick } from "svelte";
  import { api, toSyphraError } from "./lib/api";
  import type { DependencyReport } from "./lib/bindings/DependencyReport";
  import type { FetchResponse } from "./lib/bindings/FetchResponse";
  import type { Preset } from "./lib/bindings/Preset";
  import type { SyphraError } from "./lib/bindings/SyphraError";
  import DependencyChips from "./lib/components/DependencyChips.svelte";
  import DependencyNotice from "./lib/components/DependencyNotice.svelte";
  import ErrorBox from "./lib/components/ErrorBox.svelte";
  import Icon from "./lib/components/Icon.svelte";
  import JobCard from "./lib/components/JobCard.svelte";
  import PresetPicker from "./lib/components/PresetPicker.svelte";
  import VideoCard from "./lib/components/VideoCard.svelte";
  import { jobs } from "./lib/jobs.svelte";
  import { presetOptions } from "./lib/messages";

  // Small UI preferences only; settings and history move to SQLite in the next step.
  const KEY = { consent: "syphra.consent.v1", destDir: "syphra.destDir", preset: "syphra.preset" };

  function savedPreset(): Preset {
    const saved = localStorage.getItem(KEY.preset);
    return presetOptions.find((p) => p.id === saved)?.id ?? "compatible";
  }

  let deps = $state<DependencyReport | null>(null);
  let depsLoading = $state(true);
  let depsError = $state<SyphraError | null>(null);

  let url = $state("");
  let fetching = $state(false);
  let fetchError = $state<SyphraError | null>(null);
  let info = $state<FetchResponse | null>(null);
  let fetchSeq = 0;

  let preset = $state<Preset>(savedPreset());
  let destDir = $state(localStorage.getItem(KEY.destDir) ?? "");
  let folderError = $state<SyphraError | null>(null);
  let consent = $state(localStorage.getItem(KEY.consent) === "1");
  let urlInput = $state<HTMLInputElement>();

  $effect(() => localStorage.setItem(KEY.preset, preset));
  $effect(() => {
    if (destDir) localStorage.setItem(KEY.destDir, destDir);
  });

  const video = $derived(info?.result.kind === "video" ? info.result.data : null);
  const isLive = $derived(
    ["is_live", "is_upcoming", "post_live"].includes(video?.liveStatus ?? ""),
  );
  const blockReason = $derived.by(() => {
    if (!consent) return "กด “รับทราบ” ที่แถบด้านบนก่อนเริ่มดาวน์โหลด";
    if (!deps) return depsLoading ? "กำลังตรวจสอบเครื่องมือ…" : "ตรวจสอบเครื่องมือไม่สำเร็จ";
    if (!deps.ready) return "ติดตั้งเครื่องมือที่ขาดก่อน";
    if (!info) return fetchError ? "ดึงข้อมูลไม่สำเร็จ" : "วางลิงก์แล้วกด “ดึงข้อมูล” ก่อน";
    if (!video) return "ยังไม่รองรับเพลย์ลิสต์";
    if (isLive) return "ยังไม่รองรับไลฟ์";
    if (!destDir) return "เลือกโฟลเดอร์ปลายทางก่อน";
    return null;
  });

  onMount(() => {
    urlInput?.focus();
    void refreshDeps();
    if (!destDir) {
      api
        .defaultDownloadDir()
        .then((dir) => {
          if (!destDir) destDir = dir;
        })
        .catch(() => {});
    }
  });

  async function refreshDeps() {
    depsLoading = true;
    depsError = null;
    try {
      deps = await api.checkDependencies();
    } catch (error) {
      depsError = toSyphraError(error);
    } finally {
      depsLoading = false;
    }
  }

  async function fetchInfo() {
    const target = url.trim();
    if (!target) return;
    const seq = ++fetchSeq;
    fetching = true;
    fetchError = null;
    info = null;
    try {
      const response = await api.fetchInfo(target);
      if (seq === fetchSeq) info = response;
    } catch (error) {
      if (seq === fetchSeq) fetchError = toSyphraError(error);
    } finally {
      if (seq === fetchSeq) fetching = false;
    }
  }

  function onSubmit(event: SubmitEvent) {
    event.preventDefault();
    void fetchInfo();
  }

  function onPaste() {
    // Let the pasted text land in the input, then fetch if it looks like one link.
    setTimeout(() => {
      if (/^\S+\.\S+$/.test(url.trim())) void fetchInfo();
    }, 0);
  }

  async function startDownload() {
    if (blockReason || !video || !info) return;
    jobs.start({
      url: video.webpageUrl,
      probeId: info.probeId,
      preset,
      destDir,
      title: video.title,
      thumbnail: video.thumbnail,
    });
    // Keep the card so another format can be queued; a paste replaces the link.
    urlInput?.select();
    // The list sits below the form: bring the new job into view, scrolling as little as possible.
    await tick();
    document.querySelector(".jobs .job")?.scrollIntoView({ behavior: "smooth", block: "nearest" });
  }

  async function chooseFolder() {
    folderError = null;
    try {
      const picked = await api.pickFolder(destDir || null);
      if (picked) destDir = picked;
    } catch (error) {
      folderError = toSyphraError(error);
    }
  }

  async function openDestination() {
    folderError = null;
    try {
      await api.openFolder(destDir);
    } catch (error) {
      folderError = toSyphraError(error);
    }
  }

  function acceptTerms() {
    consent = true;
    localStorage.setItem(KEY.consent, "1");
  }
</script>

<div class="app">
  <header class="topbar">
    <div class="brand">
      <span class="logo" aria-hidden="true"><Icon name="download" size={17} /></span>
      <span class="name">Syphra</span>
    </div>
    <DependencyChips report={deps} loading={depsLoading} onRefresh={refreshDeps} />
  </header>

  <main>
    {#if !consent}
      <section class="consent" aria-label="เงื่อนไขการใช้งาน">
        <Icon name="shield" size={22} class="consent-icon" />
        <div class="consent-text">
          <p class="strong">ใช้ Syphra กับเนื้อหาที่คุณมีสิทธิ์ดาวน์โหลดเท่านั้น</p>
          <p>
            เช่น ผลงานของคุณเอง เนื้อหาที่เจ้าของอนุญาต หรือเผยแพร่ด้วยสัญญาอนุญาตที่เปิดให้ดาวน์โหลดได้
            โปรดเคารพลิขสิทธิ์และข้อกำหนดการใช้งานของแต่ละเว็บไซต์
          </p>
        </div>
        <button type="button" class="btn btn-primary" onclick={acceptTerms}>รับทราบ</button>
      </section>
    {/if}

    {#if depsError}
      <ErrorBox error={depsError} />
    {:else if deps}
      <DependencyNotice report={deps} />
    {/if}

    <section class="card panel">
      <form class="url-row" onsubmit={onSubmit}>
        <label for="url" class="sr-only">ลิงก์วิดีโอ</label>
        <div class="url-field">
          <Icon name="link" class="url-icon" />
          <input
            id="url"
            class="input"
            type="text"
            inputmode="url"
            placeholder="วางลิงก์วิดีโอ เช่น https://www.youtube.com/watch?v=…"
            autocomplete="off"
            spellcheck="false"
            bind:value={url}
            bind:this={urlInput}
            onpaste={onPaste}
          />
        </div>
        <button type="submit" class="btn btn-primary" disabled={!url.trim() || fetching}>
          {#if fetching}
            <Icon name="refresh" class="spin" /> กำลังดึงข้อมูล
          {:else}
            ดึงข้อมูล
          {/if}
        </button>
      </form>

      {#if fetchError}
        <ErrorBox error={fetchError} />
      {:else if fetching}
        <div class="skeleton" aria-hidden="true">
          <div class="sk-thumb"></div>
          <div class="sk-lines">
            <div class="sk-line wide"></div>
            <div class="sk-line"></div>
          </div>
        </div>
      {:else if info}
        <VideoCard result={info.result} />
      {/if}

      <div class="field">
        <h2 class="label">รูปแบบไฟล์</h2>
        <PresetPicker bind:value={preset} />
      </div>

      <div class="field">
        <h2 class="label">บันทึกที่</h2>
        <div class="folder-row">
          <Icon name="folder" class="folder-icon" />
          <!-- RTL box + LTR text: long paths lose their start, not the folder name. -->
          <span class="path" title={destDir}><span dir="ltr">{destDir || "ยังไม่ได้เลือกโฟลเดอร์"}</span></span>
          <button type="button" class="btn btn-sm" onclick={chooseFolder}>เปลี่ยน…</button>
          <button
            type="button"
            class="btn btn-sm btn-ghost"
            onclick={openDestination}
            disabled={!destDir}
          >
            <Icon name="folderOpen" size={14} /> เปิด
          </button>
        </div>
        {#if folderError}
          <ErrorBox error={folderError} compact />
        {/if}
      </div>

      <div class="download-row">
        {#if blockReason}
          <p class="muted">{blockReason}</p>
        {/if}
        <button
          type="button"
          class="btn btn-primary download"
          onclick={startDownload}
          disabled={blockReason != null}
        >
          <Icon name="download" /> ดาวน์โหลด
        </button>
      </div>
    </section>

    <section class="jobs" aria-label="รายการดาวน์โหลด">
      <div class="jobs-head">
        <h2>
          รายการดาวน์โหลด
          {#if jobs.items.length}<span class="count">{jobs.items.length}</span>{/if}
        </h2>
        {#if jobs.hasFinished}
          <button type="button" class="btn btn-sm btn-ghost" onclick={() => jobs.clearFinished()}>
            ล้างรายการที่จบแล้ว
          </button>
        {/if}
      </div>
      {#each jobs.items as job (job.key)}
        <JobCard {job} />
      {:else}
        <p class="empty muted">ยังไม่มีรายการ วางลิงก์ด้านบนเพื่อเริ่ม</p>
      {/each}
    </section>
  </main>

  <footer class="muted">
    ใช้กับเนื้อหาที่คุณได้รับอนุญาตเท่านั้น · ทำงานด้วย yt-dlp และ FFmpeg
  </footer>
</div>

<style>
  .app {
    min-height: 100vh;
    display: flex;
    flex-direction: column;
  }

  .topbar {
    position: sticky;
    top: 0;
    z-index: 10;
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 16px;
    padding: 10px 24px;
    border-bottom: 1px solid var(--border);
    background: color-mix(in srgb, var(--bg) 85%, transparent);
    backdrop-filter: blur(8px);
  }

  .brand {
    display: flex;
    align-items: center;
    gap: 10px;
  }

  .logo {
    display: grid;
    place-items: center;
    width: 30px;
    height: 30px;
    border-radius: 9px;
    background: var(--accent);
    color: var(--on-accent);
  }

  .name {
    font-size: 17px;
    font-weight: 700;
    letter-spacing: 0.2px;
  }

  main {
    flex: 1;
    width: 100%;
    max-width: 880px;
    margin: 0 auto;
    padding: 20px 24px 8px;
    display: flex;
    flex-direction: column;
    gap: 16px;
  }

  .consent {
    display: flex;
    align-items: center;
    gap: 14px;
    padding: 14px 16px;
    border: 1px solid color-mix(in srgb, var(--accent) 35%, transparent);
    border-radius: var(--radius);
    background: var(--accent-soft);
  }

  .consent :global(.consent-icon) {
    flex: none;
    color: var(--accent);
  }

  .consent-text {
    flex: 1;
    min-width: 0;
  }

  .strong {
    font-weight: 600;
  }

  .panel {
    padding: 18px;
    display: flex;
    flex-direction: column;
    gap: 16px;
  }

  .url-row {
    display: flex;
    gap: 8px;
  }

  .url-field {
    position: relative;
    flex: 1;
    display: flex;
    min-width: 0;
  }

  .url-field :global(.url-icon) {
    position: absolute;
    left: 12px;
    top: 50%;
    transform: translateY(-50%);
    color: var(--muted);
    pointer-events: none;
  }

  .url-field .input {
    flex: 1;
    padding-left: 36px;
  }

  .url-row .btn {
    height: 40px;
    min-width: 112px;
  }

  .skeleton {
    display: flex;
    gap: 16px;
  }

  .sk-thumb,
  .sk-line {
    border-radius: var(--radius-sm);
    background: linear-gradient(90deg, var(--surface-2) 25%, var(--border) 50%, var(--surface-2) 75%);
    background-size: 200% 100%;
    animation: shimmer 1.2s linear infinite;
  }

  .sk-thumb {
    width: 160px;
    aspect-ratio: 16 / 9;
  }

  .sk-lines {
    flex: 1;
    display: flex;
    flex-direction: column;
    gap: 10px;
    padding-top: 4px;
  }

  .sk-line {
    height: 14px;
    width: 40%;
  }

  .sk-line.wide {
    width: 80%;
    height: 18px;
  }

  @keyframes shimmer {
    to {
      background-position: -200% 0;
    }
  }

  .field {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }

  .label {
    font-size: 13px;
    font-weight: 600;
    color: var(--muted);
  }

  .folder-row {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 6px 6px 6px 12px;
    border: 1px solid var(--border);
    border-radius: var(--radius-sm);
    background: var(--surface-2);
  }

  .folder-row :global(.folder-icon) {
    flex: none;
    color: var(--muted);
  }

  .path {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    direction: rtl;
    text-align: left;
  }

  .download-row {
    display: flex;
    align-items: center;
    justify-content: flex-end;
    gap: 12px;
  }

  .download {
    height: 42px;
    padding: 0 22px;
    font-size: 15px;
  }

  .jobs {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }

  .jobs-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    min-height: 32px;
  }

  .jobs-head h2 {
    font-size: 15px;
    font-weight: 600;
    display: flex;
    align-items: center;
    gap: 8px;
  }

  .count {
    padding: 0 8px;
    border-radius: 999px;
    background: var(--surface-2);
    color: var(--muted);
    font-size: 12px;
  }

  .empty {
    padding: 24px;
    border: 1px dashed var(--border-strong);
    border-radius: var(--radius);
    text-align: center;
  }

  footer {
    padding: 14px 24px 18px;
    text-align: center;
    font-size: 12px;
  }

  @media (max-width: 820px) {
    .topbar,
    main {
      padding-left: 16px;
      padding-right: 16px;
    }
  }
</style>
