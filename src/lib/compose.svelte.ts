// The link column: the link typed, pasted or dropped, its fetched details, the
// download options, and adding the download to the queue. The column's components
// show this state; the window's paste, drop and keyboard handlers call into it.
import { tick } from "svelte";
import { SvelteSet } from "svelte/reactivity";
import { api, toSyphraError } from "./api";
import { batch } from "./batch.svelte";
import type { DownloadOptions } from "./bindings/DownloadOptions";
import type { DownloadRequest } from "./bindings/DownloadRequest";
import type { FetchResponse } from "./bindings/FetchResponse";
import type { JobView } from "./bindings/JobView";
import type { SyphraError } from "./bindings/SyphraError";
import { isActive, jobs } from "./jobs.svelte";
import { isLiveStatus, plural } from "./messages";
import { fileNumberWidth, formatSummary } from "./options";
import { shortcut } from "./platform";
import { settings } from "./settings.svelte";
import { tools } from "./tools.svelte";
import { ui } from "./ui.svelte";

class ComposeStore {
  /** What's in the link box. */
  url = $state("");
  /** The link whose details (or fetch error) are shown. */
  fetchedUrl = $state("");
  fetching = $state(false);
  fetchError = $state<SyphraError | null>(null);
  info = $state<FetchResponse | null>(null);
  /** The playlist entries chosen, by index. */
  readonly selected = new SvelteSet<number>();
  /** An earlier download of the fetched video: still in the queue, or completed. */
  previous = $state<JobView | null>(null);

  /** Null until the settings have loaded. */
  options = $state<DownloadOptions | null>(null);
  trimError = $state<string | null>(null);
  folderError = $state<SyphraError | null>(null);
  enqueuing = $state(false);
  /** Briefly true after a download was queued, to confirm it on the button. */
  added = $state(false);
  /** The rights reminder, shown before the first download. */
  consentOpen = $state(false);

  /** A short note under the link box: no link in the clipboard, a file was dropped… */
  note = $state<string | null>(null);
  /** Links found in the clipboard when the window came to the front: offered, never fetched. */
  suggestion = $state<string[] | null>(null);

  /** The link box (LinkBar binds it), to focus and select. */
  input: HTMLInputElement | undefined;

  /** Counts fetches, so a reply that comes after a newer fetch (or a close) is dropped. */
  #seq = 0;
  #noteTimer: ReturnType<typeof setTimeout> | undefined;
  #addedTimer: ReturnType<typeof setTimeout> | undefined;
  #lastSuggested = "";
  #downloadAfterConsent = false;
  #savedDefaults = "";

  video = $derived(this.info?.result.kind === "video" ? this.info.result.data : null);
  playlist = $derived(this.info?.result.kind === "playlist" ? this.info.result.data : null);
  isLive = $derived(isLiveStatus(this.video?.liveStatus));
  /** A YouTube video opened from a playlist: that playlist's own page. */
  playlistUrl = $derived(this.video ? playlistLink(this.fetchedUrl) : null);
  selectedCount = $derived(
    this.playlist ? this.playlist.entries.filter((e) => e.available && this.selected.has(e.index)).length : 0,
  );
  /** Something to show under the link box: details, a list of links, a fetch or its error. */
  showCard = $derived(batch.active || this.fetching || this.info != null || this.fetchError != null);
  /** "MP4 · 1080p · ~245 MB", beside the Download button. */
  summary = $derived(this.options ? formatSummary(this.options, this.video) : "");

  /** Why the Download button is greyed out; null when it can be used. */
  blockReason = $derived.by(() => {
    if (!tools.report) return tools.loading ? "Checking tools…" : "Couldn't check tools";
    if (!tools.report.ready) return "Install the missing tools first";
    if (tools.installing) return "Wait for the tool install to finish";
    if (batch.active) {
      if (!batch.running && batch.remaining === 0) {
        return batch.queued === batch.items.length ? "All links are queued" : "No links left to queue";
      }
    } else {
      if (!this.info) return this.fetching ? "Fetching details…" : "Couldn't fetch details";
      if (this.isLive) return "Live streams aren't supported yet";
      if (this.playlist && this.selectedCount === 0) return "Select at least one video";
      if (this.trimError) return "Fix the time range first";
    }
    if (!settings.destDir) return "Choose a download folder first";
    return null;
  });

  downloadLabel = $derived.by(() => {
    if (batch.active) {
      return batch.remaining ? `Download ${batch.remaining} ${plural(batch.remaining, "link")}` : "Download";
    }
    return this.playlist ? `Download ${this.selectedCount} ${plural(this.selectedCount, "video")}` : "Download";
  });

  /** The Download button is shown and not greyed out; its shortcut follows the same rules. */
  get canDownload(): boolean {
    return this.showCard && !this.blockReason && !this.enqueuing && !batch.running;
  }

  /** Once the settings have loaded: the options start as last used, and changes are remembered. */
  init(): void {
    if (!settings.value || this.options) return;
    const defaults = $state.snapshot(settings.value.defaults) as DownloadOptions;
    this.options = { ...defaults, trim: null };
    this.#savedDefaults = defaultsKey(this.options);
    // Everything but the time range, half a second after the last change.
    $effect.root(() => {
      $effect(() => {
        if (!this.options) return;
        const key = defaultsKey(this.options);
        if (key === this.#savedDefaults) return;
        const timer = setTimeout(() => {
          this.#savedDefaults = key;
          void settings.update((d) => {
            d.defaults = { ...JSON.parse(key), trim: null };
          });
        }, 500);
        return () => clearTimeout(timer);
      });
    });
  }

  // ---- fetching details ----

  async fetchInfo(target = this.url.trim()): Promise<void> {
    if (!target || batch.running) return;
    batch.clear();
    this.suggestion = null;
    this.#reset();
    const seq = this.#seq;
    this.fetching = true;
    try {
      const response = await api.fetchInfo(target);
      if (seq !== this.#seq) return;
      this.info = response;
      this.fetchedUrl = target;
      // Playlists start with every available entry chosen.
      if (response.result.kind === "playlist") {
        for (const e of response.result.data.entries) if (e.available) this.selected.add(e.index);
      } else {
        void this.#checkPrevious(seq, [target, response.result.data.webpageUrl]);
      }
    } catch (error) {
      if (seq === this.#seq) {
        this.fetchError = toSyphraError(error);
        this.fetchedUrl = target;
      }
    } finally {
      if (seq === this.#seq) this.fetching = false;
    }
  }

  /** Put a link in the box and fetch its details. */
  open(link: string): void {
    this.url = link;
    void this.fetchInfo(link);
  }

  openPlaylist(): void {
    if (this.playlistUrl) this.open(this.playlistUrl);
  }

  /** "Try again" after a failed fetch. */
  retry(): void {
    void this.fetchInfo(this.fetchedUrl || this.url.trim());
  }

  /** The Fetch button. Several links typed or pasted into the box: treated as a list. */
  submit(): void {
    const text = this.url.trim();
    if (/\s/.test(text)) void this.takeText(text);
    else void this.fetchInfo(text);
  }

  /** Back to the empty state: no details, no list of links. */
  close(): void {
    if (batch.running) return;
    batch.clear();
    this.#reset();
    this.url = "";
    this.input?.focus();
  }

  /** Ctrl+L: the link box, its text selected. False when it can't take the focus. */
  focusLink(): boolean {
    const input = this.input;
    if (!input || input.disabled) return false;
    input.focus();
    input.select();
    return true;
  }

  /** Point out the earlier download in the queue: list that link's downloads, focus the row. */
  async showPrevious(): Promise<void> {
    const view = this.previous;
    if (!view) return;
    await jobs.showLink(view.job.url);
    const row = await findRow(view.job.id);
    row?.scrollIntoView({ behavior: "smooth", block: "nearest" });
    row?.focus({ preventScroll: true });
  }

  /** Forget the details shown; a reply still on its way is ignored. */
  #reset(): void {
    this.#seq++;
    this.fetching = false;
    this.info = null;
    this.fetchError = null;
    this.previous = null;
    this.selected.clear();
  }

  /** Mention a video that's in the queue or was downloaded before, before it's added again. */
  async #checkPrevious(seq: number, urls: string[]): Promise<void> {
    let found: JobView[] = [];
    try {
      found = await api.previousDownloads([...new Set(urls)]);
    } catch {
      // Only a hint: without it the download works the same.
    }
    if (seq !== this.#seq) return;
    this.previous = found.find((v) => isActive(v.job)) ?? found.find((v) => v.job.status === "completed") ?? null;
  }

  // ---- links from paste, drop and the clipboard ----

  showNote(text: string): void {
    this.note = text;
    clearTimeout(this.#noteTimer);
    this.#noteTimer = setTimeout(() => (this.note = null), 6000);
  }

  /** One link opens its details; several (or more for an open list) go to a list. */
  useLinks(links: string[]): void {
    this.suggestion = null;
    if (!links.length) return;
    if (links.length === 1 && !batch.active) {
      this.open(links[0]);
      return;
    }
    if (batch.running) {
      this.showNote("Wait until these links are queued before adding more.");
      return;
    }
    this.#reset();
    batch.add(links);
    this.url = "";
  }

  /** Pasted or dropped text: the links in it. */
  async takeText(text: string): Promise<void> {
    let links: string[] = [];
    try {
      links = await api.extractLinks(text);
    } catch {
      // Treated as no links.
    }
    if (links.length) this.useLinks(links);
    else this.showNote("No links found in that text. Try copying the link from your browser's address bar.");
  }

  /** The Paste button. */
  async pasteFromClipboard(): Promise<void> {
    let links: string[];
    try {
      links = await api.clipboardLinks();
    } catch {
      this.showNote(`Couldn't read the clipboard. Press ${shortcut("V")} in the link box instead.`);
      return;
    }
    if (links.length) this.useLinks(links);
    else this.showNote("There's no link in the clipboard. Copy the link of a video page first.");
  }

  /** The window came to the front: offer the links copied meanwhile (each clipboard content once). */
  async suggestFromClipboard(): Promise<void> {
    if (!settings.value?.suggestClipboardLinks || this.fetching || batch.running || ui.settingsOpen) return;
    let links: string[];
    try {
      links = await api.clipboardLinks();
    } catch {
      return;
    }
    if (!links.length) return;
    const key = links.join("\n");
    if (key === this.#lastSuggested) return;
    this.#lastSuggested = key;
    if (links.length === 1 && [this.fetchedUrl, this.url.trim()].includes(links[0])) return;
    this.suggestion = links;
  }

  // ---- downloading ----

  /** The Download button and its shortcut. The first time, the rights reminder comes first. */
  requestDownload(): void {
    if (this.blockReason || !this.options) return;
    if (!settings.value?.consentAccepted) {
      this.#downloadAfterConsent = true;
      this.consentOpen = true;
      return;
    }
    void this.#startDownload();
  }

  async acceptConsent(): Promise<void> {
    const waiting = this.#downloadAfterConsent;
    this.#downloadAfterConsent = false;
    if ((await settings.update((d) => (d.consentAccepted = true))) && waiting) void this.#startDownload();
  }

  async #startDownload(): Promise<void> {
    if (this.blockReason || !this.options) return;
    const options = $state.snapshot(this.options) as DownloadOptions;
    if (batch.active) {
      void batch.start(options, settings.destDir);
      return;
    }
    if (!this.info) return;
    const ownFolder = settings.value?.playlistFolder ?? true;
    const requests = downloadRequests(this.info, options, this.selected, settings.destDir, ownFolder);
    if (!requests.length) return;
    this.enqueuing = true;
    const ids = await jobs.enqueue(requests);
    this.enqueuing = false;
    if (!ids) return;
    this.added = true;
    clearTimeout(this.#addedTimer);
    this.#addedTimer = setTimeout(() => (this.added = false), 1800);
    // Keep the details so another format can be queued; a paste replaces the link.
    this.input?.select();
    // Bring the new row into view (it may be far down the queue), scrolling as little as possible.
    const row = ids[0] ? await findRow(ids[0]) : null;
    row?.scrollIntoView({ behavior: "smooth", block: "nearest" });
  }

  async chooseFolder(): Promise<void> {
    this.folderError = null;
    try {
      await settings.pickDestDir();
    } catch (error) {
      this.folderError = toSyphraError(error);
    }
  }
}

export const compose = new ComposeStore();

/** A YouTube video opened from a playlist: that playlist's own page. */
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

/** The options remembered for next time: all but the time range. */
function defaultsKey(options: DownloadOptions): string {
  const { trim: _trim, ...rest } = $state.snapshot(options) as DownloadOptions;
  return JSON.stringify(rest);
}

/** What to queue: the fetched video, or the chosen videos of a playlist. */
function downloadRequests(
  info: FetchResponse,
  options: DownloadOptions,
  chosen: ReadonlySet<number>,
  destDir: string,
  ownFolder: boolean,
): DownloadRequest[] {
  const common = { destDir, useCookies: info.usedCookies };
  if (info.result.kind === "video") {
    const video = info.result.data;
    return [
      {
        url: video.webpageUrl,
        playlistItem: null,
        title: video.title,
        thumbnail: video.thumbnail,
        probeId: info.probeId,
        options,
        ...common,
      },
    ];
  }
  const playlist = info.result.data;
  // Its own folder, the files numbered in playlist order: "01 - ...", or "001 - ..."
  // for a playlist of a hundred or more.
  const width = fileNumberWidth(Math.max(playlist.count ?? 0, ...playlist.entries.map((e) => e.index)));
  const subfolder = ownFolder ? (playlist.title ?? playlist.id) : null;
  return playlist.entries
    .filter((e) => e.available && chosen.has(e.index))
    .map((e) => ({
      url: e.url,
      playlistItem: e.playlistItem,
      title: e.title,
      thumbnail: e.thumbnail,
      probeId: null,
      options: { ...options, trim: null, ...(ownFolder ? { number: { value: e.index, width } } : {}) },
      ...(subfolder ? { subfolder } : {}),
      ...common,
    }));
}

/** A download's row in the queue, once the list shows it (its update can arrive just after the reply). */
async function findRow(id: string): Promise<HTMLElement | null> {
  for (let i = 0; i < 20; i++) {
    await tick();
    const row = document.querySelector<HTMLElement>(`.jobs .job[data-id="${CSS.escape(id)}"]`);
    if (row) return row;
    await new Promise((resolve) => setTimeout(resolve, 25));
  }
  return null;
}
