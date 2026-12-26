<script lang="ts">
  import { onMount, tick } from "svelte";
  import { SvelteSet } from "svelte/reactivity";
  import navbarLogo from "./assets/brand/Syphra-logo-navbar.svg";
  import { api, toSyphraError } from "./lib/api";
  import { batch } from "./lib/batch.svelte";
  import type { DownloadOptions } from "./lib/bindings/DownloadOptions";
  import type { DownloadRequest } from "./lib/bindings/DownloadRequest";
  import type { ErrorCode } from "./lib/bindings/ErrorCode";
  import type { FetchResponse } from "./lib/bindings/FetchResponse";
  import type { JobView } from "./lib/bindings/JobView";
  import type { SyphraError } from "./lib/bindings/SyphraError";
  import BatchPanel from "./lib/components/BatchPanel.svelte";
  import ConsentDialog from "./lib/components/ConsentDialog.svelte";
  import ContextMenu from "./lib/components/ContextMenu.svelte";
  import DependencyNotice from "./lib/components/DependencyNotice.svelte";
  import ErrorBox from "./lib/components/ErrorBox.svelte";
  import Icon from "./lib/components/Icon.svelte";
  import IntroPanel from "./lib/components/IntroPanel.svelte";
  import JobList from "./lib/components/JobList.svelte";
  import OptionsPanel, { formatSummary } from "./lib/components/OptionsPanel.svelte";
  import PlaylistPicker from "./lib/components/PlaylistPicker.svelte";
  import SettingsDialog, { type SettingsTab } from "./lib/components/SettingsDialog.svelte";
  import StatusBar from "./lib/components/StatusBar.svelte";
  import StatusButton from "./lib/components/StatusButton.svelte";
  import VideoCard from "./lib/components/VideoCard.svelte";
  import VideoDetails from "./lib/components/VideoDetails.svelte";
  import { contextMenu } from "./lib/contextmenu.svelte";
  import { formatDateTime, formatWhen } from "./lib/format";
  import { isActive, jobs } from "./lib/jobs.svelte";
  import { plural, shortLink } from "./lib/messages";
  import { settings } from "./lib/settings.svelte";
  import { tools } from "./lib/tools.svelte";
  import { ui } from "./lib/ui.svelte";

  /** Errors where signing in (cookies) is what helps. */
  const COOKIE_ERRORS: ErrorCode[] = ["loginRequired", "ageRestricted", "membersOnly", "botCheck"];

  let url = $state("");
  let fetchedUrl = $state("");
  let fetching = $state(false);
  let fetchError = $state<SyphraError | null>(null);
  let info = $state<FetchResponse | null>(null);
  let fetchSeq = 0;

  let options = $state<DownloadOptions | null>(null);
  let optionsPanel = $state<ReturnType<typeof OptionsPanel>>();
  let trimError = $state<string | null>(null);
  const selected = new SvelteSet<number>();
  let enqueuing = $state(false);
  /** Briefly true after a download was queued, to confirm it on the button. */
  let added = $state(false);
  let addedTimer: ReturnType<typeof setTimeout> | undefined;
  let folderError = $state<SyphraError | null>(null);
  let urlInput = $state<HTMLInputElement>();
  /** An earlier download of the fetched video: still in the queue, or completed. */
  let previous = $state<JobView | null>(null);

  let appVersion = $state<string | null>(null);
  let consentOpen = $state(false);
  let afterConsent: (() => void) | null = null;

  /** A short note under the link box: no link in the clipboard, a file was dropped… */
  let note = $state<string | null>(null);
  let noteTimer: ReturnType<typeof setTimeout> | undefined;
  /** Links found in the clipboard when the window came to the front: offered, never fetched. */
  let suggestion = $state<string[] | null>(null);
  let lastSuggested = "";
  let dragging = $state(false);
  let dragDepth = 0;

  const video = $derived(info?.result.kind === "video" ? info.result.data : null);
  const playlist = $derived(info?.result.kind === "playlist" ? info.result.data : null);
  const isLive = $derived(["is_live", "is_upcoming", "post_live"].includes(video?.liveStatus ?? ""));
  const playlistUrl = $derived(video ? playlistLink(fetchedUrl) : null);
  const selectedCount = $derived(
    playlist ? playlist.entries.filter((e) => e.available && selected.has(e.index)).length : 0,
  );
  const showCard = $derived(batch.active || fetching || info != null || fetchError != null);
  const mod = $derived(tools.os === "macos" ? "⌘" : "Ctrl");
  const pasteKeys = $derived(`${mod}${tools.os === "macos" ? "" : "+"}V`);
  /** "MP4 · 1080p · ~245 MB", beside the Download button. */
  const summary = $derived(options ? formatSummary(options, video) : "");

  const blockReason = $derived.by(() => {
    if (!tools.report) return tools.loading ? "Checking tools…" : "Couldn't check tools";
    if (!tools.report.ready) return "Install the missing tools first";
    if (tools.installing) return "Wait for the tool install to finish";
    if (batch.active) {
      if (!batch.running && batch.remaining === 0) {
        return batch.queued === batch.items.length ? "All links are queued" : "No links left to queue";
      }
    } else {
      if (!info) return fetching ? "Fetching details…" : "Couldn't fetch details";
      if (isLive) return "Live streams aren't supported yet";
      if (playlist && selectedCount === 0) return "Select at least one video";
      if (trimError) return "Fix the time range first";
    }
    if (!settings.destDir) return "Choose a download folder first";
    return null;
  });

  const downloadLabel = $derived.by(() => {
    if (batch.active) {
      return batch.remaining ? `Download ${batch.remaining} ${plural(batch.remaining, "link")}` : "Download";
    }
    return playlist ? `Download ${selectedCount} ${plural(selectedCount, "video")}` : "Download";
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
        void suggestFromClipboard();
      }
      await tools.refresh();
      if (settings.value?.checkUpdatesOnStart) void tools.checkUpdates(false);
    })();
    void jobs.init().catch((error) => (jobs.error = toSyphraError(error)));
    api
      .appInfo()
      .then((i) => {
        tools.os = i.os;
        appVersion = i.version;
      })
      .catch(() => {});
  });

  // ---- fetching details ----

  async function fetchInfo(target = url.trim()) {
    if (!target || batch.running) return;
    batch.clear();
    suggestion = null;
    const seq = ++fetchSeq;
    fetching = true;
    fetchError = null;
    info = null;
    previous = null;
    selected.clear();
    try {
      const response = await api.fetchInfo(target);
      if (seq !== fetchSeq) return;
      info = response;
      fetchedUrl = target;
      // Playlists start with every available entry chosen.
      if (response.result.kind === "playlist") {
        for (const e of response.result.data.entries) if (e.available) selected.add(e.index);
      } else {
        void checkPrevious(seq, [target, response.result.data.webpageUrl]);
      }
    } catch (error) {
      if (seq === fetchSeq) {
        fetchError = toSyphraError(error);
        fetchedUrl = target;
      }
    } finally {
      if (seq === fetchSeq) fetching = false;
    }
  }

  /** Mention a video that's in the queue or was downloaded before, before it's added again. */
  async function checkPrevious(seq: number, urls: string[]) {
    let found: JobView[] = [];
    try {
      found = await api.previousDownloads([...new Set(urls)]);
    } catch {
      // Only a hint: without it the download works the same.
    }
    if (seq !== fetchSeq) return;
    previous = found.find((v) => isActive(v.job)) ?? found.find((v) => v.job.status === "completed") ?? null;
  }

  /** Point out the earlier download in the queue: list that link's downloads, focus the row. */
  async function showPrevious() {
    const view = previous;
    if (!view) return;
    await jobs.showLink(view.job.url);
    const row = await rowFor(view.job.id);
    row?.scrollIntoView({ behavior: "smooth", block: "nearest" });
    row?.focus({ preventScroll: true });
  }

  /** Back to the empty state: no details, no list of links. */
  function closeCard() {
    if (batch.running) return;
    batch.clear();
    fetchSeq++;
    fetching = false;
    info = null;
    fetchError = null;
    previous = null;
    selected.clear();
    url = "";
    urlInput?.focus();
  }

  function onSubmit(event: SubmitEvent) {
    event.preventDefault();
    const text = url.trim();
    // Several links typed or pasted into the box: treat them as a list.
    if (/\s/.test(text)) void takeText(text);
    else void fetchInfo(text);
  }

  function openPlaylist() {
    if (!playlistUrl) return;
    url = playlistUrl;
    void fetchInfo(playlistUrl);
  }

  function openFromBatch(link: string) {
    url = link;
    void fetchInfo(link);
  }

  /** A chapter's scissors button: download just that part, shown in the format options. */
  async function clipChapter(start: number, end: number) {
    optionsPanel?.clipTo(start, end);
    await tick();
    document.querySelector(".format-part")?.scrollIntoView({ behavior: "smooth", block: "nearest" });
  }

  // ---- links from paste, drop and the clipboard ----

  function showNote(text: string) {
    note = text;
    clearTimeout(noteTimer);
    noteTimer = setTimeout(() => (note = null), 6000);
  }

  /** One link opens its details; several (or more for an open list) go to a list. */
  function useLinks(links: string[]) {
    suggestion = null;
    if (!links.length) return;
    if (links.length === 1 && !batch.active) {
      url = links[0];
      void fetchInfo(links[0]);
      return;
    }
    if (batch.running) {
      showNote("Wait until these links are queued before adding more.");
      return;
    }
    fetchSeq++;
    fetching = false;
    info = null;
    fetchError = null;
    batch.add(links);
    url = "";
  }

  async function takeText(text: string) {
    let links: string[] = [];
    try {
      links = await api.extractLinks(text);
    } catch {
      // Treated as no links.
    }
    if (links.length) useLinks(links);
    else showNote("No links found in that text. Try copying the link from your browser's address bar.");
  }

  function onInputPaste(event: ClipboardEvent) {
    const text = (event.clipboardData?.getData("text") ?? "").trim();
    if (batch.active || /\s/.test(text)) {
      // Several words or links: find the links instead of pasting the text.
      event.preventDefault();
      void takeText(text);
      return;
    }
    // One word: let it land in the box, then fetch if it looks like a link.
    setTimeout(() => {
      if (/^\S+\.\S+$/.test(url.trim())) void fetchInfo();
    }, 0);
  }

  function isEditable(target: EventTarget | null): boolean {
    return (
      target instanceof HTMLElement &&
      (target.isContentEditable || target.closest("input, textarea, select") != null)
    );
  }

  /** Ctrl+V with nothing editable focused pastes links too. */
  function onWindowPaste(event: ClipboardEvent) {
    if (event.defaultPrevented || isEditable(event.target) || ui.settingsOpen || consentOpen) return;
    const text = event.clipboardData?.getData("text") ?? "";
    if (!text.trim() || !settings.value) return;
    event.preventDefault();
    void takeText(text);
  }

  async function pasteFromClipboard() {
    let links: string[];
    try {
      links = await api.clipboardLinks();
    } catch {
      showNote(`Couldn't read the clipboard. Press ${pasteKeys} in the link box instead.`);
      return;
    }
    if (links.length) useLinks(links);
    else showNote("There's no link in the clipboard. Copy the link of a video page first.");
  }

  async function suggestFromClipboard() {
    if (!settings.value?.suggestClipboardLinks || fetching || batch.running || ui.settingsOpen) return;
    let links: string[];
    try {
      links = await api.clipboardLinks();
    } catch {
      return;
    }
    if (!links.length) return;
    // Each clipboard content is offered once.
    const key = links.join("\n");
    if (key === lastSuggested) return;
    lastSuggested = key;
    if (links.length === 1 && [fetchedUrl, url.trim()].includes(links[0])) return;
    suggestion = links;
  }

  function carriesLink(event: DragEvent): boolean {
    const types = event.dataTransfer?.types ?? [];
    return types.includes("text/uri-list") || types.includes("text/plain");
  }

  function onDragEnter(event: DragEvent) {
    event.preventDefault();
    dragDepth++;
    if (carriesLink(event) && settings.value && !batch.running) dragging = true;
  }

  // Always handled, so the webview never navigates to a dropped link or file.
  function onDragOver(event: DragEvent) {
    event.preventDefault();
    if (event.dataTransfer) event.dataTransfer.dropEffect = carriesLink(event) ? "copy" : "none";
  }

  function onDragLeave() {
    dragDepth = Math.max(0, dragDepth - 1);
    if (dragDepth === 0) dragging = false;
  }

  function onDrop(event: DragEvent) {
    event.preventDefault();
    dragDepth = 0;
    dragging = false;
    const data = event.dataTransfer;
    if (!data || !settings.value) return;
    // text/uri-list has one link per line; lines starting with "#" are comments.
    const uris = data
      .getData("text/uri-list")
      .split(/\r?\n/)
      .filter((line) => line && !line.startsWith("#"))
      .join("\n");
    const text = uris || data.getData("text/plain");
    if (text.trim()) void takeText(text);
    else if (data.files.length) showNote("Files can't be used here. Drag the link of a video page from your browser.");
  }

  // ---- downloading ----

  function requestDownload() {
    if (blockReason || !options) return;
    if (!settings.value?.consentAccepted) {
      afterConsent = () => void startDownload();
      consentOpen = true;
      return;
    }
    void startDownload();
  }

  async function acceptConsent() {
    const next = afterConsent;
    afterConsent = null;
    if (await settings.update((d) => (d.consentAccepted = true))) next?.();
  }

  async function startDownload() {
    if (blockReason || !options) return;
    const opts = $state.snapshot(options) as DownloadOptions;
    if (batch.active) {
      void batch.start(opts, settings.destDir);
      return;
    }
    if (!info) return;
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
      // Its own folder, the files numbered in playlist order: "01 - ...", or "001 - ..."
      // for a playlist of a hundred or more.
      const ownFolder = settings.value?.playlistFolder ?? true;
      const last = Math.max(playlist.count ?? 0, ...playlist.entries.map((e) => e.index));
      const width = Math.max(2, String(last).length);
      const subfolder = ownFolder ? (playlist.title ?? playlist.id) : null;
      requests = playlist.entries
        .filter((e) => e.available && selected.has(e.index))
        .map((e) => ({
          url: e.url,
          playlistItem: e.playlistItem,
          title: e.title,
          thumbnail: e.thumbnail,
          probeId: null,
          options: { ...opts, trim: null, ...(ownFolder ? { number: { value: e.index, width } } : {}) },
          ...(subfolder ? { subfolder } : {}),
          ...common,
        }));
    }
    if (!requests.length) return;
    enqueuing = true;
    const ids = await jobs.enqueue(requests);
    enqueuing = false;
    if (!ids) return;
    added = true;
    clearTimeout(addedTimer);
    addedTimer = setTimeout(() => (added = false), 1800);
    // Keep the details so another format can be queued; a paste replaces the link.
    urlInput?.select();
    // Bring the new row into view (it may be far down the queue), scrolling as little as possible.
    const row = ids[0] ? await rowFor(ids[0]) : null;
    row?.scrollIntoView({ behavior: "smooth", block: "nearest" });
  }

  /** A job's row, once the list shows it (its update can arrive just after the reply). */
  async function rowFor(id: string): Promise<HTMLElement | null> {
    for (let i = 0; i < 20; i++) {
      await tick();
      const row = document.querySelector<HTMLElement>(`.jobs .job[data-id="${CSS.escape(id)}"]`);
      if (row) return row;
      await new Promise((resolve) => setTimeout(resolve, 25));
    }
    return null;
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

  function openSettings(tab: SettingsTab) {
    ui.openSettings(tab);
  }

  // ---- keyboard, mouse wheel and right-click, for the whole window ----

  function onKeyDown(event: KeyboardEvent) {
    if (event.defaultPrevented) return;
    const ctrl = tools.os === "macos" ? event.metaKey : event.ctrlKey;
    if (!ctrl || event.altKey) return;
    // Zooming works everywhere, dialogs included.
    if (event.key === "=" || event.key === "+" || event.code === "NumpadAdd") {
      event.preventDefault();
      ui.stepZoom(1);
      return;
    }
    if (event.key === "-" || event.key === "_" || event.code === "NumpadSubtract") {
      event.preventDefault();
      ui.stepZoom(-1);
      return;
    }
    if ((event.key === "0" || event.code === "Numpad0") && !event.shiftKey) {
      event.preventDefault();
      ui.setZoom(1);
      return;
    }
    if (ui.settingsOpen || consentOpen || contextMenu.current || event.shiftKey) return;
    switch (event.key.toLowerCase()) {
      case "l":
        if (!urlInput || urlInput.disabled) return;
        urlInput.focus();
        urlInput.select();
        break;
      case "enter":
        // The button's own rules: nothing happens while it is greyed out.
        if (!showCard || blockReason || enqueuing || batch.running) return;
        requestDownload();
        break;
      case "f": {
        const search = document.querySelector<HTMLInputElement>(".queue-search");
        if (!search) return;
        search.focus();
        search.select();
        break;
      }
      case ",":
        ui.openSettings("general");
        break;
      case "z":
        // Typing has its own undo.
        if (!jobs.undo || isEditable(event.target)) return;
        void jobs.undoRemove();
        break;
      default:
        return;
    }
    event.preventDefault();
  }

  /** Ctrl + wheel zooms, a step per notch (a touchpad sends smaller steps, added up). */
  let wheelTotal = 0;
  function onWheel(event: WheelEvent) {
    const ctrl = tools.os === "macos" ? event.metaKey : event.ctrlKey;
    if (!ctrl) return;
    event.preventDefault();
    wheelTotal += event.deltaY;
    if (Math.abs(wheelTotal) < 50) return;
    ui.stepZoom(wheelTotal < 0 ? 1 : -1);
    wheelTotal = 0;
  }

  /** The webview's own menu is off. Text fields keep the system's (cut, copy, paste);
   *  selected text gets Copy. Queue rows have their own (JobList.svelte). */
  function onContextMenu(event: MouseEvent) {
    if (event.defaultPrevented || isEditable(event.target)) return;
    event.preventDefault();
    const text = window.getSelection()?.toString() ?? "";
    if (!text.trim()) return;
    contextMenu.show(event.clientX, event.clientY, [
      {
        label: "Copy",
        icon: "copy",
        keys: `${mod}${tools.os === "macos" ? "" : "+"}C`,
        run: async () => {
          try {
            await navigator.clipboard.writeText(text);
          } catch {
            document.execCommand("copy");
          }
        },
      },
    ], "Selected text");
  }

  onMount(() => {
    // Not passive: it has to stop the page from scrolling while zooming.
    window.addEventListener("wheel", onWheel, { passive: false });
    return () => window.removeEventListener("wheel", onWheel);
  });
</script>

<svelte:window
  onfocus={() => void suggestFromClipboard()}
  onkeydown={onKeyDown}
  oncontextmenu={onContextMenu}
  onpaste={onWindowPaste}
  ondragenter={onDragEnter}
  ondragover={onDragOver}
  ondragleave={onDragLeave}
  ondrop={onDrop}
/>

<div class="app">
  <header class="topbar">
    <div class="bar">
      <!-- Not draggable: dropped on the window, its address would be taken for a link. -->
      <h1 class="brand">
        <img src={navbarLogo} alt="Syphra" width="176" height="44" draggable="false" />
        <!-- The same logo lit up, seen only through a band that crosses it when pointed at. -->
        <img class="lit" src={navbarLogo} alt="" width="176" height="44" draggable="false" aria-hidden="true" />
      </h1>
      <div class="top-actions">
        <StatusButton onOpen={() => openSettings("tools")} />
        <button
          type="button"
          class="btn btn-ghost btn-icon settings-button"
          onclick={() => openSettings("general")}
          title="Settings"
          aria-label="Settings"
        >
          <Icon name="sliders" size={18} />
        </button>
      </div>
    </div>
  </header>

  <main>
    <!-- Wide windows: this column and the queue sit side by side and scroll separately. -->
    <div class="compose">
      {#if tools.error}
        <ErrorBox error={tools.error} label="Couldn't check tools" />
      {:else if tools.report}
        <DependencyNotice report={tools.report} onOpenTools={() => openSettings("tools")} />
      {/if}

      {#if !settings.value}
        {#if settings.error}
          <ErrorBox error={settings.error} label="Couldn't open settings" />
        {/if}
      {:else if options}
        <form class="url-row" onsubmit={onSubmit}>
          <div class="url-box">
            <Icon name="link" size={17} class="url-icon" />
            <label for="url" class="sr-only">Video or playlist link</label>
            <input
              id="url"
              type="text"
              inputmode="url"
              placeholder={batch.running ? "Adding links to the queue…" : "Paste a video or playlist link"}
              autocomplete="off"
              spellcheck="false"
              bind:value={url}
              bind:this={urlInput}
              onpaste={onInputPaste}
              disabled={batch.running}
            />
            <button
              type="button"
              class="paste"
              onclick={pasteFromClipboard}
              disabled={batch.running}
              title="Paste links from the clipboard"
            >
              <Icon name="clipboard" size={15} /> Paste
            </button>
          </div>
          <button type="submit" class="btn fetch" disabled={!url.trim() || fetching || batch.running}>
            {#if fetching}
              <Icon name="refresh" class="spin" /> Fetching
            {:else}
              Fetch
            {/if}
          </button>
        </form>

        {#if suggestion}
          <div class="suggest" role="status">
            <Icon name="clipboard" size={15} class="suggest-icon" />
            <span class="suggest-text">
              {#if suggestion.length === 1}
                Copied link: <span class="link-text">{shortLink(suggestion[0])}</span>
              {:else}
                <span class="num">{suggestion.length}</span> links in your clipboard
              {/if}
            </span>
            <button type="button" class="btn btn-xs" onclick={() => suggestion && useLinks(suggestion)}>
              {suggestion.length === 1 ? "Use it" : "Use all"}
            </button>
            <button
              type="button"
              class="btn btn-ghost btn-icon btn-xs"
              onclick={() => (suggestion = null)}
              title="Dismiss"
              aria-label="Dismiss the copied links"
            >
              <Icon name="close" size={14} />
            </button>
          </div>
        {:else if note}
          <p class="note" role="status"><Icon name="info" size={14} /> {note}</p>
        {/if}

        {#if showCard}
          <section
            class="preview"
            aria-label={batch.active ? "Multiple links" : playlist ? "Fetched playlist" : "Fetched video"}
          >
            <div class="part">
              {#if batch.active}
                <BatchPanel onOpen={openFromBatch} onClose={closeCard} />
              {:else if fetchError}
                <div class="fetch-error">
                  <ErrorBox error={fetchError} label="Couldn't fetch" />
                  <div class="error-actions">
                    <button type="button" class="btn btn-xs" onclick={() => fetchInfo(fetchedUrl || url.trim())}>
                      <Icon name="retry" size={13} /> Try again
                    </button>
                    {#if COOKIE_ERRORS.includes(fetchError.code) && settings.value.network.cookieMode === "off"}
                      <button type="button" class="btn btn-xs" onclick={() => openSettings("network")}>
                        <Icon name="cookie" size={14} /> Cookie settings
                      </button>
                    {/if}
                    <button type="button" class="btn btn-xs btn-ghost" onclick={closeCard}>Close</button>
                  </div>
                </div>
              {:else if fetching}
                <div class="skeleton" role="status" aria-label="Fetching details">
                  <div class="sk-thumb"></div>
                  <div class="sk-line wide"></div>
                  <div class="sk-channel">
                    <div class="sk-avatar"></div>
                    <div class="sk-lines">
                      <div class="sk-line"></div>
                      <div class="sk-line short"></div>
                    </div>
                  </div>
                  <div class="sk-line stats"></div>
                </div>
              {:else if video}
                {#key video.id}
                  <VideoCard
                    {video}
                    usedCookies={info?.usedCookies}
                    onOpenPlaylist={playlistUrl ? openPlaylist : undefined}
                    onClose={closeCard}
                  />
                {/key}
              {:else if playlist}
                {#key playlist.id ?? fetchedUrl}
                  <PlaylistPicker {playlist} {selected} onClose={closeCard} />
                {/key}
              {/if}
            </div>

            {#if !fetchError}
              <div class="part format-part">
                <OptionsPanel
                  bind:this={optionsPanel}
                  bind:options
                  bind:trimError
                  {video}
                  allowTrim={!playlist && !batch.active}
                />
              </div>
            {/if}

            <!-- In here so its rule follows the parts above. -->
            {#if video}
              {#key video.id}
                <VideoDetails {video} onClip={isLive ? undefined : clipChapter} />
              {/key}
            {/if}

            {#if !fetchError}
              {#if folderError}
                <div class="part">
                  <ErrorBox error={folderError} variant="compact" />
                </div>
              {/if}
              <!-- Last, and pinned to the bottom of the column: the details scroll under it,
                   so the folder and the Download button are always in reach. -->
              <div class="part dock">
                {#if previous && !batch.active}
                  <p class="seen">
                    <Icon name="info" size={14} />
                    <span class="seen-text">
                      {#if isActive(previous.job)}
                        This video is already in the queue.
                      {:else}
                        You downloaded this video
                        <span title={formatDateTime(previous.job.finishedAt ?? previous.job.createdAt)}
                          >{formatWhen(previous.job.finishedAt ?? previous.job.createdAt)}</span
                        >.
                      {/if}
                    </span>
                    <button type="button" class="text-link seen-link" onclick={showPrevious}>Show</button>
                  </p>
                {/if}
                <div class="actions-row">
                  <Icon name="folder" size={16} class="folder-icon" />
                  <!-- RTL box + LTR text: long paths lose their start, not the folder name. -->
                  <span class="path selectable" title={settings.destDir}>
                    <span dir="ltr">{settings.destDir || "No folder chosen"}</span>
                  </span>
                  <button type="button" class="btn btn-xs" onclick={chooseFolder}>Change…</button>
                  <span class="spacer"></span>
                  {#if batch.running}
                    <button type="button" class="btn btn-lg" onclick={() => batch.stop()}>
                      <Icon name="pause" size={15} /> Stop adding
                    </button>
                  {:else}
                    {#if blockReason}
                      <span class="reason">{blockReason}</span>
                    {:else if summary}
                      <span class="summary num" title="What will be downloaded">{summary}</span>
                    {/if}
                    <button
                      type="button"
                      class="btn btn-primary btn-lg"
                      onclick={requestDownload}
                      disabled={blockReason != null || enqueuing}
                      title="{mod}{tools.os === 'macos' ? '' : '+'}Enter"
                    >
                      <Icon name={added ? "check" : "download"} />
                      {added ? "Added to queue" : downloadLabel}
                    </button>
                  {/if}
                </div>
              </div>
            {/if}
          </section>
        {:else}
          <div class="intro-slot">
            <IntroPanel {options} {folderError} onChooseFolder={chooseFolder} onOpenSettings={openSettings} />
          </div>
        {/if}
      {/if}
    </div>

    <div class="queue">
      <JobList />
    </div>
  </main>

  <StatusBar version={appVersion} onOpenSettings={openSettings} />
  <!-- Read out by screen readers: a download finished or failed. In here, not after
       the app, where its 1px box would make the page scroll. -->
  <p class="sr-only" aria-live="polite">{jobs.announcement}</p>
</div>

{#if dragging}
  <div class="drop" aria-hidden="true">
    <div class="drop-inner">
      <Icon name="link" size={24} />
      <p>Drop links to fetch them</p>
      <p class="muted">Several links at once work too</p>
    </div>
  </div>
{/if}

<SettingsDialog bind:open={ui.settingsOpen} bind:tab={ui.settingsTab} />
<ContextMenu />
<ConsentDialog bind:open={consentOpen} onAccept={acceptConsent} />

<style>
  .app {
    /* Width of the page: one centered column, or two columns on wide windows. */
    --page: 920px;
    min-height: 100vh;
    display: flex;
    flex-direction: column;
  }

  .topbar {
    flex: none;
    height: 52px;
    border-bottom: 1px solid var(--hairline);
  }

  /* Lines the logo and buttons up with the page below. */
  .bar {
    height: 100%;
    max-width: var(--page);
    margin: 0 auto;
    padding: 0 20px;
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 16px;
  }

  /* The logo's artwork has a little room on its left; the margin lines the
     artwork itself up with the page below. */
  .brand {
    position: relative;
    flex: none;
    display: flex;
    margin-left: -5px;
  }

  .brand img {
    display: block;
    width: auto;
    height: 44px;
  }

  /* Pointed at: a sharp band of light crosses the logo once, left to right,
     lighting its dots like LEDs. The mask's hard stops make a band with clean
     edges, not a gradient: no blur, no glow. */
  .lit {
    position: absolute;
    top: 0;
    left: 0;
    filter: brightness(2.6);
    /* A fifth of the logo wide, parked just off its left end. */
    -webkit-mask-image: linear-gradient(90deg, transparent 46.67%, #000 46.67% 53.33%, transparent 53.33%);
    mask-image: linear-gradient(90deg, transparent 46.67%, #000 46.67% 53.33%, transparent 53.33%);
    -webkit-mask-size: 300% 100%;
    mask-size: 300% 100%;
    -webkit-mask-repeat: no-repeat;
    mask-repeat: no-repeat;
    -webkit-mask-position: 80% 0;
    mask-position: 80% 0;
    pointer-events: none;
  }

  .brand:hover .lit {
    animation: led-sweep 0.9s ease-in-out;
  }

  /* Ends just off the logo's right end. */
  @keyframes led-sweep {
    to {
      -webkit-mask-position: 20% 0;
      mask-position: 20% 0;
    }
  }

  /* Plays with system animations turned off too (app.css cuts them short),
     as the user asked: it is short and only follows the pointer. */
  @media (prefers-reduced-motion: reduce) {
    .brand:hover .lit {
      animation-duration: 0.9s !important;
    }
  }

  .top-actions {
    display: flex;
    align-items: center;
    gap: 6px;
  }

  /* Blood red like the scrollbars, brighter when touched. */
  .settings-button {
    color: var(--blood);
  }

  .settings-button:hover:not(:disabled) {
    color: var(--blood-hover);
  }

  .settings-button:active:not(:disabled) {
    color: var(--blood-active);
  }

  main {
    flex: 1;
    width: 100%;
    max-width: var(--page);
    margin: 0 auto;
    padding: 18px 20px 24px;
    display: flex;
    flex-direction: column;
    gap: 14px;
  }

  .compose {
    display: flex;
    flex-direction: column;
    gap: 14px;
  }

  /* The getting-started panel only fills the link column of the wide layout. */
  .intro-slot {
    display: none;
  }

  /* Narrow windows: a rule between the link column and the queue under it. */
  .queue {
    padding-top: 14px;
    border-top: 1px solid var(--hairline);
  }

  /* ---- wide windows: link column on the left, queue on the right ---- */

  @media (min-width: 1200px) {
    .app {
      --page: 1920px;
      height: 100vh;
      min-height: 0;
      overflow: hidden;
    }

    /* The queue's scrollbar sits at the window's edge, so no padding on the right. */
    main {
      min-height: 0;
      display: grid;
      /* +20px: the column also holds the room before its scrollbar. */
      grid-template-columns: clamp(540px, calc(46vw + 20px), 960px) minmax(0, 1fr);
      grid-template-rows: minmax(0, 1fr);
      /* None: the middle scrollbar sits right against the rule. */
      column-gap: 0;
      padding-top: 0;
      padding-right: 0;
      padding-bottom: 0;
    }

    .compose,
    .queue {
      min-height: 0;
      overflow-y: auto;
      scrollbar-gutter: stable;
    }

    /* Room between the link column and its scrollbar, the one in the middle.
       The 6px on the left, taken back by the margin, keeps the focus ring of
       a control at the column's edge from being cut off by the scroll box. */
    .compose {
      margin-left: -6px;
      padding: 18px 20px 24px 6px;
    }

    /* A rule between the columns. On the right, 8px plus the 12px scrollbar
       makes the page's usual 20px, so the cards line up with the top bar. */
    .queue {
      /* Room above the list; its sticky tab bar covers rows scrolled under it. */
      --queue-top: 18px;
      padding: 0 8px 24px 24px;
      border-top: 0;
      border-left: 1px solid var(--hairline);
      /* A new row scrolled into view stops below the tab bar, not under it. */
      scroll-padding-top: 48px;
    }

    .intro-slot {
      display: block;
    }
  }

  /* ---- link box ---- */

  .url-row {
    display: flex;
    gap: 8px;
  }

  .url-box {
    flex: 1;
    min-width: 0;
    height: 44px;
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 0 6px 0 12px;
    border: 1px solid var(--border-strong);
    border-radius: var(--radius);
    background: var(--surface);
    transition: border-color 0.12s;
  }

  .url-box:hover,
  .url-box:focus-within {
    border-color: var(--border-hover);
  }

  /* The link box is focused most of the time: a red border marks it, not a full ring. */
  .url-box:has(input:focus-visible) {
    border-color: var(--accent-text);
  }

  .url-box :global(.url-icon) {
    flex: none;
    color: var(--subtle);
  }

  .url-box input {
    flex: 1;
    min-width: 0;
    height: 100%;
    border: 0;
    background: transparent;
    font-size: 14px;
  }

  .url-box input:focus-visible {
    outline: none;
  }

  .url-box input::placeholder {
    color: var(--subtle);
  }

  .paste {
    flex: none;
    display: inline-flex;
    align-items: center;
    gap: 6px;
    height: 32px;
    padding: 0 10px;
    border: 0;
    border-radius: 7px;
    background: var(--field);
    color: var(--text-2);
    font-size: 13px;
    cursor: pointer;
  }

  .paste:hover:not(:disabled) {
    background: var(--field-hover);
    color: var(--text);
  }

  .paste:disabled {
    color: var(--disabled-text);
    cursor: not-allowed;
  }

  .fetch {
    height: 44px;
    min-width: 104px;
    padding: 0 18px;
    border-radius: var(--radius);
    font-weight: 600;
  }

  .suggest {
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 5px 6px 5px 12px;
    border: 1px solid var(--border);
    border-radius: var(--radius);
    background: var(--surface);
    color: var(--text-2);
    font-size: 13px;
  }

  .suggest :global(.suggest-icon) {
    flex: none;
    color: var(--accent-text);
  }

  .suggest-text {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .link-text {
    color: var(--text);
  }

  .note {
    display: flex;
    align-items: center;
    gap: 8px;
    color: var(--muted);
    font-size: 13px;
  }

  /* ---- the fetched video under the link box ---- */

  /* The fetched video, its options, the download row and the details sit
     straight on the page with rules between them: no box around them. */
  .preview {
    display: flex;
    flex-direction: column;
  }

  .part {
    padding: 16px 0;
  }

  .part:first-child {
    padding-top: 4px;
  }

  .part + .part {
    border-top: 1px solid var(--hairline);
  }

  .format-part {
    padding: 14px 0;
  }

  /* The download bar: at the end of the column, held at the bottom of the view while
     there is more above (the scroll box of the wide layout, or the window above the
     status bar in the narrow one). Plain page colour behind it, a rule above. */
  .dock {
    position: sticky;
    bottom: 33px;
    z-index: 4;
    display: flex;
    flex-direction: column;
    gap: 2px;
    padding: 4px 0 0;
    border-top: 1px solid var(--hairline);
    background: var(--bg);
  }

  /* Wide: the column is its own scroll box, ending at the status bar. Sticking
     happens inside its padding, so -24px (its bottom padding) puts the bar right
     at the bottom edge. (After the rule above, so it wins.) */
  @media (min-width: 1200px) {
    .dock {
      bottom: -24px;
    }
  }

  .actions-row {
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 8px 0 12px;
  }

  .summary {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    color: var(--text-2);
    font-size: 13px;
  }

  /* "You downloaded this video 3 days ago. Show" */
  .seen {
    display: flex;
    align-items: center;
    gap: 8px;
    padding-top: 6px;
    color: var(--muted);
    font-size: 13px;
  }

  .seen :global(svg) {
    flex: none;
    color: var(--accent-text);
  }

  .seen-text {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .seen-link {
    flex: none;
    color: var(--blood);
    font-size: 13px;
  }

  .seen-link:hover {
    color: var(--blood-hover);
  }

  .actions-row :global(.folder-icon) {
    flex: none;
    color: var(--subtle);
  }

  .path {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    direction: rtl;
    text-align: left;
    color: var(--text-2);
    font-size: 13px;
  }

  .spacer {
    flex: 1;
  }

  .reason {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    color: var(--muted);
    font-size: 13px;
  }

  .fetch-error {
    display: flex;
    flex-direction: column;
    gap: 10px;
  }

  .error-actions {
    display: flex;
    gap: 6px;
    flex-wrap: wrap;
  }

  /* The shape of the video card: picture, title, channel, numbers. */
  .skeleton {
    display: flex;
    flex-direction: column;
    gap: 14px;
  }

  .sk-thumb,
  .sk-line,
  .sk-avatar {
    border-radius: var(--radius-sm);
    background: var(--field);
    animation: pulse 1.4s ease-in-out infinite;
  }

  .sk-thumb {
    width: min(100%, calc(60vh * 16 / 9));
    margin-inline: auto;
    aspect-ratio: 16 / 9;
    border-radius: var(--radius);
  }

  .sk-channel {
    display: flex;
    align-items: center;
    gap: 12px;
  }

  .sk-avatar {
    flex: none;
    width: 40px;
    height: 40px;
    border-radius: 50%;
  }

  .sk-lines {
    flex: 1;
    display: flex;
    flex-direction: column;
    gap: 8px;
  }

  .sk-line {
    width: 40%;
    height: 13px;
  }

  .sk-line.wide {
    width: 75%;
    height: 20px;
  }

  .sk-line.short {
    width: 24%;
  }

  .sk-line.stats {
    width: 55%;
  }

  @keyframes pulse {
    50% {
      opacity: 0.45;
    }
  }

  /* ---- dragging a link over the window ---- */

  .drop {
    position: fixed;
    inset: 0;
    z-index: 50;
    padding: 12px;
    background: rgb(11 11 13 / 88%);
    pointer-events: none;
  }

  .drop-inner {
    height: 100%;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 6px;
    border: 2px dashed var(--accent-text);
    border-radius: var(--radius-lg);
    font-size: 16px;
    font-weight: 600;
  }

  .drop-inner :global(svg) {
    color: var(--accent-text);
  }

  .drop-inner .muted {
    font-size: 13px;
    font-weight: 400;
  }

  @media (max-width: 820px) {
    .bar,
    main {
      padding-left: 16px;
      padding-right: 16px;
    }
  }
</style>
