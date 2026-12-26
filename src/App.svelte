<script lang="ts">
  import { onMount, tick } from "svelte";
  import { SvelteSet } from "svelte/reactivity";
  import { api, toSyphraError } from "./lib/api";
  import type { DownloadOptions } from "./lib/bindings/DownloadOptions";
  import type { DownloadRequest } from "./lib/bindings/DownloadRequest";
  import type { FetchResponse } from "./lib/bindings/FetchResponse";
  import type { SyphraError } from "./lib/bindings/SyphraError";
  import DependencyChips from "./lib/components/DependencyChips.svelte";
  import DependencyNotice from "./lib/components/DependencyNotice.svelte";
  import ErrorBox from "./lib/components/ErrorBox.svelte";
  import Icon from "./lib/components/Icon.svelte";
  import JobList from "./lib/components/JobList.svelte";
  import OptionsPanel from "./lib/components/OptionsPanel.svelte";
  import PlaylistPicker from "./lib/components/PlaylistPicker.svelte";
  import PresetPicker from "./lib/components/PresetPicker.svelte";
  import SettingsDialog, { type SettingsTab } from "./lib/components/SettingsDialog.svelte";
  import VideoCard from "./lib/components/VideoCard.svelte";
  import { jobs } from "./lib/jobs.svelte";
  import { settings } from "./lib/settings.svelte";
  import { tools } from "./lib/tools.svelte";

  let url = $state("");
  let fetchedUrl = $state("");
  let fetching = $state(false);
  let fetchError = $state<SyphraError | null>(null);
  let info = $state<FetchResponse | null>(null);
  let fetchSeq = 0;

  let options = $state<DownloadOptions | null>(null);
  let trimError = $state<string | null>(null);
  const selected = new SvelteSet<number>();
  let enqueuing = $state(false);
  let folderError = $state<SyphraError | null>(null);
  let urlInput = $state<HTMLInputElement>();

  let settingsOpen = $state(false);
  let settingsTab = $state<SettingsTab>("general");

  const consent = $derived(settings.value?.consentAccepted ?? false);
  const video = $derived(info?.result.kind === "video" ? info.result.data : null);
  const playlist = $derived(info?.result.kind === "playlist" ? info.result.data : null);
  const isLive = $derived(["is_live", "is_upcoming", "post_live"].includes(video?.liveStatus ?? ""));
  const playlistUrl = $derived(video ? playlistLink(fetchedUrl) : null);
  const selectedCount = $derived(
    playlist ? playlist.entries.filter((e) => e.available && selected.has(e.index)).length : 0,
  );

  const blockReason = $derived.by(() => {
    if (!consent) return "กด “รับทราบ” ที่แถบด้านบนก่อนเริ่มดาวน์โหลด";
    if (!tools.report) return tools.loading ? "กำลังตรวจสอบเครื่องมือ…" : "ตรวจสอบเครื่องมือไม่สำเร็จ";
    if (!tools.report.ready) return "ติดตั้งเครื่องมือที่ขาดก่อน";
    if (tools.installing) return "รอติดตั้งเครื่องมือให้เสร็จก่อน";
    if (!info) return fetchError ? "ดึงข้อมูลไม่สำเร็จ" : "วางลิงก์แล้วกด “ดึงข้อมูล” ก่อน";
    if (isLive) return "ยังไม่รองรับไลฟ์";
    if (playlist && selectedCount === 0) return "เลือกอย่างน้อย 1 รายการ";
    if (trimError) return "ช่วงเวลาไม่ถูกต้อง";
    if (!settings.destDir) return "เลือกโฟลเดอร์ปลายทางก่อน";
    return null;
  });

  /** A YouTube video opened from a playlist → that playlist's own page. */
  function playlistLink(input: string): string | null {
    try {
      const u = new URL(input.includes("://") ? input : `https://${input}`);
      const list = u.searchParams.get("list");
      if (!list || u.pathname === "/playlist") return null;
      if (!/(^|\.)youtube\.com$|^youtu\.be$/.test(u.hostname)) return null;
      // Mixes ("RD…") are made per viewer and can't be opened as a playlist.
      if (list.startsWith("RD")) return null;
      return `https://www.youtube.com/playlist?list=${encodeURIComponent(list)}`;
    } catch {
      return null;
    }
  }

  // ---- remembered options (everything but the time range) ----
  let lastSavedDefaults = "";

  function defaultsKey(o: DownloadOptions): string {
    const { trim: _trim, ...rest } = $state.snapshot(o) as DownloadOptions;
    return JSON.stringify(rest);
  }

  $effect(() => {
    if (!options) return;
    const key = defaultsKey(options);
    if (key === lastSavedDefaults) return;
    const timer = setTimeout(() => {
      lastSavedDefaults = key;
      void settings.update((d) => {
        d.defaults = { ...JSON.parse(key), trim: null };
      });
    }, 500);
    return () => clearTimeout(timer);
  });

  onMount(() => {
    void (async () => {
      await settings.load();
      if (settings.value) {
        const defaults = $state.snapshot(settings.value.defaults) as DownloadOptions;
        options = { ...defaults, trim: null };
        lastSavedDefaults = defaultsKey(options);
        await tick();
        urlInput?.focus();
      }
      await tools.refresh();
      if (settings.value?.checkUpdatesOnStart) void tools.checkUpdates(false);
    })();
    void jobs.init().catch((error) => (jobs.error = toSyphraError(error)));
    api
      .appInfo()
      .then((i) => (tools.os = i.os))
      .catch(() => {});
  });

  async function fetchInfo(target = url.trim()) {
    if (!target) return;
    const seq = ++fetchSeq;
    fetching = true;
    fetchError = null;
    info = null;
    selected.clear();
    try {
      const response = await api.fetchInfo(target);
      if (seq !== fetchSeq) return;
      info = response;
      fetchedUrl = target;
      // Playlists start with every available entry chosen.
      if (response.result.kind === "playlist") {
        for (const e of response.result.data.entries) if (e.available) selected.add(e.index);
      }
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

  function openPlaylist() {
    if (!playlistUrl) return;
    url = playlistUrl;
    void fetchInfo(playlistUrl);
  }

  async function startDownload() {
    if (blockReason || !info || !options) return;
    const opts = $state.snapshot(options) as DownloadOptions;
    const common = { destDir: settings.destDir, useCookies: info.usedCookies };
    let requests: DownloadRequest[] = [];
    if (video) {
      requests = [
        {
          url: video.webpageUrl,
          playlistItem: null,
          title: video.title,
          thumbnail: video.thumbnail,
          probeId: info.probeId,
          options: opts,
          ...common,
        },
      ];
    } else if (playlist) {
      requests = playlist.entries
        .filter((e) => e.available && selected.has(e.index))
        .map((e) => ({
          url: e.url,
          playlistItem: e.playlistItem,
          title: e.title,
          thumbnail: e.thumbnail,
          probeId: null,
          options: { ...opts, trim: null },
          ...common,
        }));
    }
    if (!requests.length) return;
    enqueuing = true;
    const ok = await jobs.enqueue(requests);
    enqueuing = false;
    if (!ok) return;
    // Keep the details so another format can be queued; a paste replaces the link.
    urlInput?.select();
    // The list sits below the form: bring the new job into view, scrolling as little as possible.
    await tick();
    document.querySelector(".jobs .job")?.scrollIntoView({ behavior: "smooth", block: "nearest" });
  }

  async function chooseFolder() {
    folderError = null;
    try {
      const picked = await api.pickFolder(settings.destDir || null);
      if (picked) await settings.update((d) => (d.destDir = picked));
    } catch (error) {
      folderError = toSyphraError(error);
    }
  }

  async function openDestination() {
    folderError = null;
    try {
      await api.openFolder(settings.destDir);
    } catch (error) {
      folderError = toSyphraError(error);
    }
  }

  function openSettings(tab: SettingsTab) {
    settingsTab = tab;
    settingsOpen = true;
  }
</script>

<div class="app">
  <header class="topbar">
    <div class="brand">
      <span class="logo" aria-hidden="true"><Icon name="download" size={17} /></span>
      <span class="name">Syphra</span>
    </div>
    <div class="top-actions">
      <DependencyChips onOpen={() => openSettings("tools")} />
      <button
        type="button"
        class="btn btn-ghost btn-icon"
        onclick={() => openSettings("general")}
        title="การตั้งค่า"
        aria-label="การตั้งค่า"
      >
        <Icon name="settings" size={17} />
      </button>
    </div>
  </header>

  <main>
    {#if settings.value && !consent}
      <section class="consent" aria-label="เงื่อนไขการใช้งาน">
        <Icon name="shield" size={22} class="consent-icon" />
        <div class="consent-text">
          <p class="strong">ใช้ Syphra กับเนื้อหาที่คุณมีสิทธิ์ดาวน์โหลดเท่านั้น</p>
          <p>
            เช่น ผลงานของคุณเอง เนื้อหาที่เจ้าของอนุญาต หรือเผยแพร่ด้วยสัญญาอนุญาตที่เปิดให้ดาวน์โหลดได้
            โปรดเคารพลิขสิทธิ์และข้อกำหนดการใช้งานของแต่ละเว็บไซต์
          </p>
        </div>
        <button
          type="button"
          class="btn btn-primary"
          onclick={() => settings.update((d) => (d.consentAccepted = true))}
        >
          รับทราบ
        </button>
      </section>
    {/if}

    {#if tools.error}
      <ErrorBox error={tools.error} />
    {:else if tools.report}
      <DependencyNotice report={tools.report} onOpenTools={() => openSettings("tools")} />
    {/if}

    {#if !settings.value}
      {#if settings.error}
        <ErrorBox error={settings.error} />
      {/if}
    {:else if options}
      <section class="card panel">
        <form class="url-row" onsubmit={onSubmit}>
          <label for="url" class="sr-only">ลิงก์วิดีโอหรือเพลย์ลิสต์</label>
          <div class="url-field">
            <Icon name="link" class="url-icon" />
            <input
              id="url"
              class="input"
              type="text"
              inputmode="url"
              placeholder="วางลิงก์วิดีโอหรือเพลย์ลิสต์ เช่น https://www.youtube.com/watch?v=…"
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
          {#if ["loginRequired", "ageRestricted", "membersOnly", "botCheck"].includes(fetchError.code) && settings.value.network.cookieMode === "off"}
            <p class="cookie-tip">
              <button type="button" class="btn btn-sm" onclick={() => openSettings("network")}>
                <Icon name="cookie" size={14} /> ตั้งค่าคุกกี้
              </button>
            </p>
          {/if}
        {:else if fetching}
          <div class="skeleton" aria-hidden="true">
            <div class="sk-thumb"></div>
            <div class="sk-lines">
              <div class="sk-line wide"></div>
              <div class="sk-line"></div>
            </div>
          </div>
        {:else if video}
          {#key video.id}
            <VideoCard
              {video}
              usedCookies={info?.usedCookies}
              onOpenPlaylist={playlistUrl ? openPlaylist : undefined}
            />
          {/key}
        {:else if playlist}
          {#key playlist.id ?? fetchedUrl}
            <PlaylistPicker {playlist} {selected} />
          {/key}
        {/if}

        <div class="field">
          <h2 class="label">รูปแบบไฟล์</h2>
          <PresetPicker bind:value={options.preset} />
        </div>

        <OptionsPanel bind:options bind:trimError {video} allowTrim={!playlist} />

        <div class="field">
          <h2 class="label">บันทึกที่</h2>
          <div class="folder-row">
            <Icon name="folder" class="folder-icon" />
            <!-- RTL box + LTR text: long paths lose their start, not the folder name. -->
            <span class="path" title={settings.destDir}>
              <span dir="ltr">{settings.destDir || "ยังไม่ได้เลือกโฟลเดอร์"}</span>
            </span>
            <button type="button" class="btn btn-sm" onclick={chooseFolder}>เปลี่ยน…</button>
            <button
              type="button"
              class="btn btn-sm btn-ghost"
              onclick={openDestination}
              disabled={!settings.destDir}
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
            disabled={blockReason != null || enqueuing}
          >
            <Icon name="download" />
            {playlist ? `ดาวน์โหลด ${selectedCount} รายการ` : "ดาวน์โหลด"}
          </button>
        </div>
      </section>
    {/if}

    <JobList />
  </main>

  <footer class="muted">
    ใช้กับเนื้อหาที่คุณได้รับอนุญาตเท่านั้น · ทำงานด้วย yt-dlp และ FFmpeg
  </footer>
</div>

<SettingsDialog bind:open={settingsOpen} bind:tab={settingsTab} />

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

  .top-actions {
    display: flex;
    align-items: center;
    gap: 6px;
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

  .cookie-tip {
    margin-top: -8px;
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
