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
import type { JobRecord } from "./bindings/JobRecord";
import type { JobView } from "./bindings/JobView";
import type { SyphraError } from "./bindings/SyphraError";
import type { RecordingPlace } from "./bindings/RecordingPlace";
import { disk } from "./disk.svelte";
import { formatBytes } from "./format";
import { isActive, jobs } from "./jobs.svelte";
import { canRecord, isLiveStatus, isLongRateLimit, plural } from "./messages";
import { CLIP_PROXY_ERROR, estimatedBytes, ffmpegCanUseProxy, fileNumberWidth, formatSummary } from "./options";
import { shortcut } from "./platform";
import { settings } from "./settings.svelte";
import { tools } from "./tools.svelte";
import { ui } from "./ui.svelte";

/** A bot check or a site's request limit often passes within seconds (in Syphra's
 *  logs most fetches it stopped worked again within half a minute), so the fetch
 *  is tried again by itself: up to three times, waiting longer each time. In seconds. */
const RETRY_WAITS = [5, 10, 20];

/** Less room than this for a recording is pointed out: about two hours of a
 *  1080p stream. */
const LOW_FOR_RECORDING = 4 * 1024 ** 3;

/** Trying again by itself after a bot check: waiting for try `attempt` of `of`,
 *  that try under way, or all of them done without getting past the check. */
export type AutoRetry =
  | { phase: "waiting"; attempt: number; of: number; seconds: number; at: number }
  | { phase: "trying"; attempt: number; of: number }
  | { phase: "gaveUp"; of: number };

class ComposeStore {
  /** What's in the link box. */
  url = $state("");
  /** The link whose details (or fetch error) are shown. */
  fetchedUrl = $state("");
  fetching = $state(false);
  fetchError = $state<SyphraError | null>(null);
  /** The fetch error was a bot check: the automatic tries after it. The error
   *  stays shown while they run. */
  autoRetry = $state<AutoRetry | null>(null);
  info = $state<FetchResponse | null>(null);
  /** The playlist entries chosen, by index. */
  readonly selected = new SvelteSet<number>();
  /** An earlier download of the fetched video: still in the queue, or completed. */
  previous = $state<JobView | null>(null);

  /** Null until the settings have loaded. */
  options = $state<DownloadOptions | null>(null);
  /** Changes when `options` is replaced as a whole, so the options panel starts over. */
  optionsKey = $state(0);
  trimError = $state<string | null>(null);
  /** What's wrong with the subtitle languages written in the options panel. */
  langError = $state<string | null>(null);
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
  /** Ends the wait before an automatic try: true to try now, false to stop. */
  #endWait: ((go: boolean) => void) | null = null;
  #noteTimer: ReturnType<typeof setTimeout> | undefined;
  #addedTimer: ReturnType<typeof setTimeout> | undefined;
  #lastSuggested = "";
  #downloadAfterConsent = false;
  #savedDefaults = "";
  /** "Download right away" is fetching and queueing; links that come meanwhile wait here. */
  #quickBusy = false;
  #quickLinks: string[] = [];
  /** The look for an earlier download of the fetched video, which "Download right away" waits for. */
  #previousCheck: Promise<void> = Promise.resolve();

  video = $derived(this.info?.result.kind === "video" ? this.info.result.data : null);
  playlist = $derived(this.info?.result.kind === "playlist" ? this.info.result.data : null);
  /** Live now, not started yet, or just ended. */
  isLive = $derived(isLiveStatus(this.video?.liveStatus));
  /** Live now or not started yet: Download records it instead. */
  isRecording = $derived(canRecord(this.video?.liveStatus));
  /** For a recording, the download folder looked at, and which folder that was. */
  recordingPlace = $state<{ dir: string; place: RecordingPlace } | null>(null);
  /** What to know about the download folder before recording, if anything. */
  recordingNote = $derived.by(() => {
    const place = this.isRecording && !batch.active ? this.placeNow : null;
    if (!place) return null;
    if (!place.writable) {
      return "Syphra couldn't make a file in the download folder, so a recording couldn't be saved there. Choose another folder.";
    }
    if (place.scratchFree != null && place.scratchFree < LOW_FOR_RECORDING) {
      return `A recording is written as it goes to a drive with ${formatBytes(place.scratchFree)} free, so a long one may not fit.`;
    }
    if (!place.sameDrive && place.free != null && place.free < LOW_FOR_RECORDING) {
      return `The download folder's drive has ${formatBytes(place.free)} free, so a long recording may not fit when it's moved there.`;
    }
    if (place.drive === "removable") {
      return "The download folder is on a removable drive. The recording is moved there when it ends, so keep the drive plugged in until then.";
    }
    if (place.drive === "network") {
      return "The download folder is on a network drive. The recording is moved there when it ends, so keep it connected until then.";
    }
    return null;
  });
  /** A YouTube video opened from a playlist: that playlist's own page. */
  playlistUrl = $derived(this.video ? playlistLink(this.fetchedUrl) : null);
  selectedCount = $derived(
    this.playlist ? this.playlist.entries.filter((e) => e.available && this.selected.has(e.index)).length : 0,
  );
  /** Something to show under the link box: details, a list of links, a fetch or its error. */
  showCard = $derived(batch.active || this.fetching || this.info != null || this.fetchError != null);
  /** "MP4 · 1080p · ~245 MB", beside the Download button. */
  summary = $derived(this.options ? formatSummary(this.options, this.video) : "");
  /** About how big the video's download will be (one video, when the site lists sizes). */
  estimate = $derived(this.options && this.video && !batch.active ? estimatedBytes(this.options, this.video) : null);
  /** It won't fit in the free space: shown above the Download button. */
  shortfall = $derived(disk.shortfall(this.estimate));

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
      if (this.video?.liveStatus === "post_live") return "The stream just ended. Its video will be ready soon";
      // FFmpeg records live streams (`ffmpeg_can_use_proxy` in Rust).
      if (this.isRecording && !ffmpegCanUseProxy(settings.value?.network.proxy)) {
        return "Recording needs an http:// proxy";
      }
      if (this.playlist && this.selectedCount === 0) return "Select at least one video";
      if (this.trimError === CLIP_PROXY_ERROR) return "Clips need an http:// proxy";
      if (this.trimError) return "Fix the time range first";
    }
    // Rather than downloading without the subtitles asked for.
    if (this.langError) return "Fix the subtitle languages first";
    if (!settings.destDir) return "Choose a download folder first";
    if (disk.unreachable) return "Can't reach the download folder";
    if (this.isRecording && !batch.active && this.placeNow?.writable === false) {
      return "Can't save to the download folder";
    }
    return null;
  });

  /** The look at the download folder, if it's about the folder chosen now. */
  get placeNow(): RecordingPlace | null {
    return this.recordingPlace?.dir === settings.destDir ? this.recordingPlace.place : null;
  }

  /** Before a recording: try the download folder, which a recording is only
   *  written to when it ends, maybe hours later. */
  async checkRecordingPlace(dir: string): Promise<void> {
    let place: RecordingPlace | null = null;
    try {
      place = await api.checkRecordingPlace(dir);
    } catch {
      // Only a hint, like the free space: the recording is kept if it can't be moved.
    }
    if (settings.destDir === dir) this.recordingPlace = place ? { dir, place } : null;
  }

  /** Try the download folder again before a recording, as the window comes back:
   *  a drive may have been plugged in, or room made, meanwhile. */
  recheckRecordingPlace(): void {
    const dir = settings.destDir;
    if (this.isRecording && !batch.active && dir) void this.checkRecordingPlace(dir);
  }

  downloadLabel = $derived.by(() => {
    if (batch.active) {
      return batch.remaining ? `Download ${batch.remaining} ${plural(batch.remaining, "link")}` : "Download";
    }
    if (this.isRecording) return this.video?.liveStatus === "is_upcoming" ? "Record when it starts" : "Record";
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
    this.options = { ...defaults, ...PER_VIDEO };
    this.#savedDefaults = defaultsKey(this.options);
    // Everything but the per-video choices, half a second after the last change.
    $effect.root(() => {
      $effect(() => {
        if (!this.options) return;
        const key = defaultsKey(this.options);
        if (key === this.#savedDefaults) return;
        const timer = setTimeout(() => {
          this.#savedDefaults = key;
          void settings.update((d) => {
            d.defaults = { ...JSON.parse(key), ...PER_VIDEO };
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
    // The fetch, then up to RETRY_WAITS.length more after bot checks.
    for (let tries = 0; ; tries++) {
      this.fetching = true;
      let response: FetchResponse;
      try {
        response = await tools.lookingUp(() => api.fetchInfo(target));
      } catch (error) {
        if (seq !== this.#seq) return;
        this.fetching = false;
        this.fetchError = toSyphraError(error);
        this.fetchedUrl = target;
        // A limit that lasts an hour isn't helped by trying again in seconds.
        if (this.fetchError.code !== "botCheck" || isLongRateLimit(this.fetchError)) {
          this.autoRetry = null;
        } else if (tries === RETRY_WAITS.length) {
          this.autoRetry = { phase: "gaveUp", of: tries };
        } else if ((await this.#waitToRetry(tries + 1)) && seq === this.#seq) {
          this.autoRetry = { phase: "trying", attempt: tries + 1, of: RETRY_WAITS.length };
          continue;
        }
        return;
      }
      if (seq !== this.#seq) return;
      this.fetching = false;
      this.fetchError = null;
      this.autoRetry = null;
      this.info = response;
      this.fetchedUrl = target;
      // Playlists start with every available entry chosen.
      if (response.result.kind === "playlist") {
        for (const e of response.result.data.entries) if (e.available) this.selected.add(e.index);
      } else {
        this.#previousCheck = this.#checkPrevious(seq, [target, response.result.data.webpageUrl]);
      }
      // The free space is about to matter.
      void disk.refresh();
      return;
    }
  }

  /** The wait before automatic try `attempt`: true when it's time (or on "Try
   *  now"), false when it was cancelled, or the link was closed or replaced. */
  #waitToRetry(attempt: number): Promise<boolean> {
    const seconds = RETRY_WAITS[attempt - 1];
    this.autoRetry = { phase: "waiting", attempt, of: RETRY_WAITS.length, seconds, at: Date.now() + seconds * 1000 };
    return new Promise((resolve) => {
      const timer = setTimeout(() => end(true), seconds * 1000);
      const end = (go: boolean) => {
        clearTimeout(timer);
        if (this.#endWait === end) this.#endWait = null;
        resolve(go);
      };
      this.#endWait = end;
    });
  }

  /** "Try now": the automatic try that's waiting, at once. */
  retryNow(): void {
    this.#endWait?.(true);
  }

  /** "Cancel", while an automatic try is waiting: no more of them. The error
   *  stays, with "Try again". */
  stopRetrying(): void {
    this.#endWait?.(false);
    this.autoRetry = null;
  }

  /** Put a link in the box and fetch its details. */
  open(link: string): void {
    this.url = link;
    void this.fetchInfo(link);
  }

  /** A finished download's link and options back in the column ("Download with
   *  other options…"), to change them before downloading again. A time range and a
   *  playlist number belonged to that download only, so they aren't taken. */
  reopen(job: JobRecord): void {
    if (batch.running) return;
    this.open(job.url);
    const { number: _number, live: _live, ...options } = $state.snapshot(job.options) as DownloadOptions;
    this.options = { ...options, trim: null };
    // The options panel starts again from these (its subtitle box keeps its own text).
    this.optionsKey++;
    this.input?.scrollIntoView({ behavior: "smooth", block: "nearest" });
  }

  /** "Download right away" (General settings): fetch the link, then queue it at once
   *  with the options shown. Links that come meanwhile wait their turn instead of
   *  replacing this one, also while a bot check is tried again (fetchInfo). The
   *  details stay open instead when the link isn't a video that can go straight to
   *  the queue: a playlist (to choose its videos), an error, a live stream (recording
   *  one is asked for with its own button), a video in the queue or downloaded
   *  before, or anything else the Download button can't do yet. The column says why. */
  async quickDownload(link: string): Promise<void> {
    if (this.#quickBusy) {
      if (!this.#quickLinks.includes(link)) this.#quickLinks.push(link);
      return;
    }
    this.#quickBusy = true;
    try {
      for (let next: string | undefined = link; next; next = this.#quickLinks.shift()) {
        this.url = next;
        const fetched = this.fetchInfo(next);
        // fetchInfo() has counted this fetch already; a close or another link counts again.
        const seq = this.#seq;
        await fetched;
        await this.#previousCheck;
        if (seq !== this.#seq || !this.video || this.isLive || this.previous || this.blockReason) break;
        if (!settings.value?.consentAccepted) {
          // The rights reminder first; the download follows when it's accepted.
          this.requestDownload();
          break;
        }
        await this.#startDownload();
      }
    } finally {
      this.#quickBusy = false;
      const left = this.#quickLinks.length;
      this.#quickLinks = [];
      if (left) {
        this.showNote(
          left === 1
            ? "One more link wasn't added. Paste it again when you're done here."
            : `${left} more links weren't added. Paste them again when you're done here.`,
        );
      }
    }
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

  /** Forget the details shown; a reply still on its way is ignored, and an
   *  automatic try that's waiting doesn't start. */
  #reset(): void {
    this.#seq++;
    this.#endWait?.(false);
    this.autoRetry = null;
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

  /** One link opens its details; several (or more for an open list) go to a list.
   *  With "Download right away", either goes to the queue at once. */
  useLinks(links: string[]): void {
    this.suggestion = null;
    if (!links.length) return;
    const quick = settings.value?.downloadRightAway ?? false;
    if (links.length === 1 && !batch.active) {
      if (quick) void this.quickDownload(links[0]);
      else this.open(links[0]);
      return;
    }
    if (batch.running) {
      this.showNote("Wait until these links are queued before adding more.");
      return;
    }
    this.#reset();
    batch.add(links);
    this.url = "";
    if (quick && settings.value?.consentAccepted) this.requestDownload();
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
    // Not while someone is busy elsewhere, as they can be when "Download right
    // away" ends after they've moved on: typing in another box, or going through
    // the queue.
    const active = document.activeElement;
    const elsewhere = active && active !== document.body && active !== this.input && !active.closest(".dock");
    if (!elsewhere) this.input?.select();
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
/** Choices that belong to one video, so the next one doesn't start with them. */
const PER_VIDEO = { trim: null, splitChapters: false } satisfies Partial<DownloadOptions>;

/** The options as they're remembered for next time. */
function defaultsKey(options: DownloadOptions): string {
  return JSON.stringify({ ...($state.snapshot(options) as DownloadOptions), ...PER_VIDEO });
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
    // A live stream is recorded whole, and has no chapters yet.
    const live = canRecord(video.liveStatus) ? { startsAt: video.startsAt } : null;
    // Split only what has chapters to split by (the box is hidden otherwise).
    const splitChapters = !live && options.splitChapters && video.chapters.length > 1;
    return [
      {
        url: video.webpageUrl,
        playlistItem: null,
        title: video.title,
        thumbnail: video.thumbnail,
        probeId: info.probeId,
        options: { ...options, splitChapters, ...(live ? { trim: null, live } : {}) },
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
      options: {
        ...options,
        trim: null,
        splitChapters: false,
        ...(ownFolder ? { number: { value: e.index, width } } : {}),
      },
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
