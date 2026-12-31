// A stand-in for Syphra's Rust side, for the scenario tests (src/scenarios): the
// whole window runs in the test browser, and Tauri's mockIPC answers each command
// from memory, the way the app's commands do. Job updates go out through the
// channel the page gives subscribe_jobs, as Rust sends them, and links from the
// browser through the one it gives subscribe_links. Nothing touches real
// files, the network or the clipboard.
//
// What Rust would decide by itself later (a running download stopping, a stream
// starting) the test plays with `update`, `progress` and `remove`.
import { mockIPC } from "@tauri-apps/api/mocks";
import type { ArgsOf, Command } from "../lib/api";
import type { AppInfo } from "../lib/bindings/AppInfo";
import type { AudioLanguage } from "../lib/bindings/AudioLanguage";
import type { AudioStream } from "../lib/bindings/AudioStream";
import type { ChannelDetails } from "../lib/bindings/ChannelDetails";
import type { DependencyReport } from "../lib/bindings/DependencyReport";
import type { DownloadOptions } from "../lib/bindings/DownloadOptions";
import type { DownloadRequest } from "../lib/bindings/DownloadRequest";
import type { FetchResponse } from "../lib/bindings/FetchResponse";
import type { FolderSpace } from "../lib/bindings/FolderSpace";
import type { FormatPick } from "../lib/bindings/FormatPick";
import type { InstalledTool } from "../lib/bindings/InstalledTool";
import type { JobPage } from "../lib/bindings/JobPage";
import type { JobQuery } from "../lib/bindings/JobQuery";
import type { JobRecord } from "../lib/bindings/JobRecord";
import type { JobStatus } from "../lib/bindings/JobStatus";
import type { JobUpdate } from "../lib/bindings/JobUpdate";
import type { JobView } from "../lib/bindings/JobView";
import type { PasswordPlace } from "../lib/bindings/PasswordPlace";
import type { Preset } from "../lib/bindings/Preset";
import type { ProgressSnapshot } from "../lib/bindings/ProgressSnapshot";
import type { RecordingPlace } from "../lib/bindings/RecordingPlace";
import type { Settings } from "../lib/bindings/Settings";
import type { StatusCounts } from "../lib/bindings/StatusCounts";
import type { SyphraError } from "../lib/bindings/SyphraError";
import type { Tool } from "../lib/bindings/Tool";
import type { ToolStatus } from "../lib/bindings/ToolStatus";
import type { VideoInfo } from "../lib/bindings/VideoInfo";
import type { VideoStream } from "../lib/bindings/VideoStream";

export const DEST = "D:\\Videos\\Syphra";
const DATA_DIR = "C:\\Users\\tester\\AppData\\Local\\com.syphra.desktop";
const MINUTE = 60_000;

export function options(changes: Partial<DownloadOptions> = {}): DownloadOptions {
  return {
    preset: "compatible",
    maxHeight: null,
    videoCodec: null,
    audioLanguage: null,
    audioTracks: [],
    trim: null,
    subtitleLangs: [],
    autoSubtitles: true,
    embedMetadata: true,
    embedThumbnail: true,
    subtitleFiles: false,
    thumbnailFile: false,
    splitChapters: false,
    sponsorBlock: "off",
    ...changes,
  };
}

/** Settings as after the first download: the folder chosen, the reminder seen. */
export function settings(changes: Partial<Settings> = {}): Settings {
  return {
    destDir: DEST,
    defaults: options(),
    parallelDownloads: 2,
    resumeOnStartup: true,
    checkUpdatesOnStart: false,
    network: { cookieMode: "off", cookieSource: { kind: "browser", browser: "firefox", profile: null }, proxy: null },
    consentAccepted: true,
    notifyOnFinish: false,
    suggestClipboardLinks: false,
    fileNames: "titleId",
    playlistFolder: true,
    speedLimit: null,
    keepAwake: true,
    zoom: 1,
    concurrentFragments: 1,
    downloadRightAway: false,
    finishInBackground: false,
    ...changes,
  };
}

export function progress(changes: Partial<ProgressSnapshot> = {}): ProgressSnapshot {
  return {
    stage: "downloading",
    percent: 42,
    downloadedBytes: 88_000_000,
    totalBytes: 207_000_000,
    speed: 6_400_000,
    eta: 19,
    streamIndex: 1,
    streamCount: 1,
    postprocessor: null,
    recordedSecs: null,
    ...changes,
  };
}

export function error(code: SyphraError["code"], message: string): SyphraError {
  return { code, message, detail: null, retryable: true };
}

let seq = 0;

/** Rust's rule for `JobView.keptDownload` (`JobManager::holds_kept`): failed as
 *  "not saved", or waiting or paused while its folder holds a finished download
 *  not moved into its folder yet (`onDisk`). */
function holdsKept(job: JobRecord, onDisk: boolean): boolean {
  if (job.status === "failed") return job.error?.code === "notSaved";
  return (job.status === "queued" || job.status === "paused") && onDisk;
}

/** A download in the history, `minutesAgo` old. `keptDownload`: its folder holds
 *  a finished download not moved into its folder yet. */
export function job(
  status: JobStatus,
  changes: Partial<JobRecord> & { progress?: ProgressSnapshot | null; minutesAgo?: number; keptDownload?: boolean } = {},
): JobView {
  const n = ++seq;
  const { progress: snapshot = null, minutesAgo = n, keptDownload: onDisk = false, ...record } = changes;
  const id = record.id ?? `job-${n}-${status}`;
  const created = Date.now() - minutesAgo * MINUTE;
  const done = status === "completed" || status === "failed" || status === "cancelled";
  const title = record.title ?? `Video ${n}`;
  const view: JobView = {
    job: {
      id,
      url: `https://example.org/watch/${id}`,
      playlistItem: null,
      title,
      thumbnail: null,
      options: options(),
      destDir: DEST,
      status,
      useCookies: false,
      filePath: status === "completed" ? `${DEST}\\${title}.mp4` : null,
      fileSize: status === "completed" ? 48_000_000 : null,
      saved:
        status === "completed"
          ? { renamed: false, height: 1080, chapters: null, subtitleFiles: 0, thumbnailFile: false }
          : null,
      error: null,
      createdAt: created,
      updatedAt: created,
      finishedAt: done ? created + MINUTE : null,
      queuedAt: created,
      ...record,
    },
    progress: snapshot,
    fileExists: status === "completed" ? true : null,
    keptDownload: false,
  };
  view.keptDownload = holdsKept(view.job, onDisk);
  return view;
}

/** The details of a video, as fetch_info returns them. */
export function video(url: string, changes: Partial<VideoInfo> = {}): VideoInfo {
  return {
    id: `v${url.length}`,
    title: "Spring, an open movie",
    channel: "Blender Studio",
    duration: 464,
    thumbnail: null,
    webpageUrl: url,
    extractor: "Vimeo",
    liveStatus: "not_live",
    startsAt: null,
    maxHeight: 1080,
    heights: [1080, 720, 480],
    hasVideo: true,
    subtitleLangs: ["en", "th"],
    autoCaptionLangs: [],
    license: null,
    picks: [],
    videoOffers: [],
    audioOffers: [],
    audioLanguages: [],
    published: "2019-04-04",
    viewCount: null,
    likeCount: null,
    commentCount: null,
    channelFollowers: null,
    description: null,
    chapters: [],
    categories: [],
    tags: [],
    ageLimit: null,
    availability: "public",
    language: "en",
    channelUrl: null,
    channelHandle: null,
    channelVerified: false,
    dislikeCount: null,
    music: null,
    heatmap: [],
    ...changes,
  };
}

/** A YouTube video in its original English, dubbed into Japanese and Thai, as
 *  fetch_info returns it: what each format gets with the original, the
 *  video-only formats another language comes with, and each language's tracks. */
export function dubbedVideo(url: string, changes: Partial<VideoInfo> = {}): VideoInfo {
  const picture = (codec: string, height: number): VideoStream => ({
    width: (height * 16) / 9,
    height,
    fps: 30,
    codec,
    dynamicRange: "SDR",
    bitrate: null,
  });
  const sound = (codec: string, language: string): AudioStream => ({
    codec,
    bitrate: 130,
    sampleRate: 48000,
    channels: 2,
    language,
  });
  const pick = (preset: Preset, changes: Partial<FormatPick>): FormatPick => ({
    preset,
    maxHeight: null,
    videoCodec: null,
    height: null,
    bytes: null,
    video: null,
    audio: null,
    ext: null,
    videoOnly: null,
    ...changes,
  });
  const language = (code: string, original: boolean, aac: number, opus: number): AudioLanguage => ({
    code,
    original,
    tracks: [
      { preset: "compatible", bytes: aac, audio: sound("aac", code), ext: null },
      { preset: "best", bytes: opus, audio: sound("opus", code), ext: null },
      { preset: "audioOriginal", bytes: aac, audio: sound("aac", code), ext: "m4a" },
      { preset: "mp3", bytes: 17_000_000, audio: sound("opus", code), ext: "mp3" },
    ],
  });
  return video(url, {
    extractor: "Youtube",
    maxHeight: 2160,
    heights: [2160, 1080],
    picks: [
      pick("compatible", {
        height: 1080,
        bytes: 110_000_000,
        video: picture("h264", 1080),
        audio: sound("aac", "en-US"),
        ext: "mp4",
        videoOnly: { height: 1080, bytes: 100_000_000, video: picture("h264", 1080) },
      }),
      pick("best", {
        height: 2160,
        bytes: 411_000_000,
        video: picture("av1", 2160),
        audio: sound("opus", "en-US"),
        ext: "mkv",
        videoOnly: { height: 2160, bytes: 400_000_000, video: picture("av1", 2160) },
      }),
      pick("audioOriginal", { bytes: 10_000_000, audio: sound("aac", "en-US"), ext: "m4a" }),
      pick("mp3", { bytes: 17_000_000, audio: sound("opus", "en-US"), ext: "mp3" }),
    ],
    audioLanguages: [
      language("en-US", true, 10_000_000, 11_000_000),
      language("ja", false, 9_000_000, 9_500_000),
      language("th", false, 8_000_000, 8_500_000),
    ],
    ...changes,
  });
}

const ACTIVE: JobStatus[] = ["queued", "running", "paused"];
const FINISHED: JobStatus[] = ["completed", "failed", "cancelled"];
const RANK: Partial<Record<JobStatus, number>> = { running: 0, queued: 1, paused: 2 };

function tool(name: string, version: string): ToolStatus {
  return { name, found: true, path: `${DATA_DIR}\\bin\\${name}.exe`, version, source: "app", error: null };
}

type Args = Record<string, unknown>;
/** How the fake answers a command: what Rust would return. */
type Answer<C extends Command> = (args: ArgsOf<C>) => unknown;
/** An answer to every command the window can call (bindings/Commands.ts). */
type Answers = { [C in Command]: Answer<C> };
type Internals = { runCallback(id: number, data: unknown): void };

export class FakeBackend {
  jobs: JobView[];
  settings: Settings;
  /** Every command the page sent, in order. */
  readonly calls: { cmd: Command; args: Args }[] = [];
  /** Answers that replace the usual ones, by command. */
  readonly answers: Partial<Answers> = {};
  #channel: { id: number } | null = null;
  #index = 0;
  #links: { id: number } | null = null;
  #linkIndex = 0;
  #trash: JobView[] = [];
  /** Jobs whose folder holds a finished download not moved into its folder yet. */
  #keptOnDisk = new Set<string>();

  constructor(init: { jobs?: JobView[]; settings?: Settings } = {}) {
    this.jobs = init.jobs ?? [];
    for (const view of this.jobs) if (view.keptDownload) this.#keptOnDisk.add(view.job.id);
    this.settings = init.settings ?? settings();
    mockIPC((cmd, args) => this.#invoke(cmd, (args ?? {}) as Args));
  }

  /** The arguments of each time the page sent `cmd`. */
  sent<C extends Command>(cmd: C): ArgsOf<C>[] {
    return this.calls.filter((c) => c.cmd === cmd).map((c) => c.args as ArgsOf<C>);
  }

  find(id: string): JobView {
    const view = this.jobs.find((v) => v.job.id === id);
    if (!view) throw new Error(`no job ${id}`);
    return view;
  }

  /** Send an update to the page, as Rust does through the job channel. */
  push(update: JobUpdate): void {
    if (!this.#channel) throw new Error("the page hasn't subscribed to job updates");
    const internals = (window as unknown as { __TAURI_INTERNALS__: Internals }).__TAURI_INTERNALS__;
    internals.runCallback(this.#channel.id, { message: structuredClone(update), index: this.#index++ });
  }

  /** A link sent from the browser (syphra://), as Rust passes it on once it's
   *  checked: the page has to be listening. */
  sendLink(link: string): void {
    if (!this.#links) throw new Error("the page isn't listening for links from the browser");
    const internals = (window as unknown as { __TAURI_INTERNALS__: Internals }).__TAURI_INTERNALS__;
    internals.runCallback(this.#links.id, { message: link, index: this.#linkIndex++ });
  }

  /** The job's folder now holds a finished download not moved into its folder
   *  yet, as while a download is moved there or saved again. */
  keep(id: string): void {
    this.#keptOnDisk.add(id);
  }

  /** Change a job the way Rust does: the stored record first, then an upsert. */
  update(id: string, changes: Partial<JobRecord>, snapshot?: ProgressSnapshot | null): JobView {
    const view = this.find(id);
    Object.assign(view.job, changes, { updatedAt: Math.max(Date.now(), view.job.updatedAt + 1) });
    if (snapshot !== undefined) view.progress = snapshot;
    // Not saved, the download stays; any other end takes the job's folder with it.
    if (holdsKept(view.job, false)) this.#keptOnDisk.add(id);
    else if (FINISHED.includes(view.job.status)) this.#keptOnDisk.delete(id);
    view.keptDownload = holdsKept(view.job, this.#keptOnDisk.has(id));
    this.push({ type: "upsert", data: view });
    return view;
  }

  /** Remove jobs, as another window or the startup sweep could. */
  remove(ids: string[]): void {
    this.jobs = this.jobs.filter((v) => !ids.includes(v.job.id));
    this.push({ type: "removed", data: ids });
  }

  counts(): StatusCounts {
    const counts: StatusCounts = {
      all: 0,
      active: 0,
      queued: 0,
      running: 0,
      recording: 0,
      paused: 0,
      completed: 0,
      failed: 0,
      cancelled: 0,
    };
    for (const { job, progress } of this.jobs) {
      counts.all++;
      counts[job.status]++;
      if (ACTIVE.includes(job.status)) counts.active++;
      if (job.status === "running" && progress?.recordedSecs != null) counts.recording++;
    }
    return counts;
  }

  /** In the orders Rust lists in (store.rs): the queue as it runs, finished
   *  downloads most recently finished first, everything else newest first. */
  listJobs({ search, filter, limit, before }: JobQuery): JobPage {
    const words = (search ?? "").trim().toLowerCase();
    const order = filter === "all" ? "created" : filter === "active" ? "queue" : "finished";
    const max = limit === 0 ? 500 : Math.min(limit, 500);
    const ended = (job: JobRecord) => job.finishedAt ?? job.createdAt;
    const matching = this.jobs.filter(({ job }) => {
      const active = ACTIVE.includes(job.status);
      if (filter === "active" && !active) return false;
      if (filter === "finished" && active) return false;
      if (!["all", "active", "finished"].includes(filter) && job.status !== filter) return false;
      if (words && !job.title.toLowerCase().includes(words) && !job.url.toLowerCase().includes(words)) return false;
      return before == null || order === "queue" || (order === "created" ? job.createdAt : ended(job)) < before;
    });
    matching.sort(
      order === "queue"
        ? (a, b) => (RANK[a.job.status] ?? 2) - (RANK[b.job.status] ?? 2) || a.job.queuedAt - b.job.queuedAt
        : order === "finished"
          ? (a, b) => ended(b.job) - ended(a.job)
          : (a, b) => b.job.createdAt - a.job.createdAt,
    );
    return { jobs: structuredClone(matching.slice(0, max)), counts: this.counts(), hasMore: matching.length > max };
  }

  #invoke(cmd: string, args: Args): unknown {
    // The window calls commands through api.ts, typed against Rust's list; this
    // catches a call made some other way.
    if (!Object.hasOwn(this.#commands, cmd)) throw new Error(`the window called ${cmd}, which Rust doesn't have`);
    const command = cmd as Command;
    this.calls.push({ cmd: command, args });
    const answer = (this.answers[command] ?? this.#commands[command]) as (args: Args) => unknown;
    return answer(args);
  }

  // A running download only gets the signal: it stops a moment later, and then
  // Rust announces it (the test plays that part with `update`).
  #pause(id: string): void {
    if (this.find(id).job.status === "queued") this.update(id, { status: "paused" });
  }

  #resume(id: string): void {
    if (this.find(id).job.status === "paused") this.update(id, { status: "queued", queuedAt: Date.now() });
  }

  #retry(id: string): void {
    this.update(id, { status: "queued", error: null, finishedAt: null, queuedAt: Date.now() }, null);
  }

  /** Take finished downloads off the list, into the trash Undo takes them back from. */
  #remove(ids: string[]): string[] {
    this.#trash.push(...this.jobs.filter((v) => ids.includes(v.job.id)));
    if (ids.length) this.remove(ids);
    return ids;
  }

  #enqueue(requests: DownloadRequest[]): string[] {
    return requests.map((request) => {
      const view = job("queued", { title: request.title, url: request.url, options: request.options, minutesAgo: 0 });
      this.jobs.unshift(view);
      // Rust announces each new job before the command returns.
      this.push({ type: "upsert", data: view });
      return view.job.id;
    });
  }

  readonly #commands: Answers = {
    get_settings: () => structuredClone(this.settings),
    save_settings: (args) => {
      this.settings = structuredClone(args.settings as Settings);
      return structuredClone(this.settings);
    },
    proxy_password_place: (): PasswordPlace => "none",
    forget_proxy_password: () => structuredClone(this.settings),
    app_info: (): AppInfo => ({
      version: "1.2.0",
      dataDir: DATA_DIR,
      logDir: `${DATA_DIR}\\logs`,
      binDir: `${DATA_DIR}\\bin`,
      os: "windows",
      arch: "x86_64",
      historyProblem: null,
    }),
    default_download_dir: () => "D:\\Videos",
    check_dependencies: (): DependencyReport => ({
      ytDlp: tool("yt-dlp", "2026.12.20"),
      ffmpeg: tool("ffmpeg", "N-122340-g1a2b3c4"),
      ffprobe: tool("ffprobe", "N-122340-g1a2b3c4"),
      deno: tool("deno", "2.6.3"),
      ytDlpOutdated: false,
      ready: true,
      binDir: `${DATA_DIR}\\bin`,
    }),
    check_tool_updates: () => [],
    // Syphra is up to date.
    check_app_update: () => null,
    install_app_update: () => null,
    cancel_app_update: () => false,
    install_tool: (args): InstalledTool => ({
      tool: args.tool as Tool,
      version: "2026.12.20",
      asset: "yt-dlp.exe",
      sha256: "0".repeat(64),
      installedAt: Date.now(),
    }),
    cancel_install: () => false,
    subscribe_jobs: (args) => {
      this.#channel = args.channel as { id: number };
      this.#index = 0;
      return null;
    },
    list_jobs: (args) => this.listJobs(args.query as JobQuery),
    subscribe_links: (args) => {
      this.#links = args.channel as { id: number };
      this.#linkIndex = 0;
      return null;
    },
    fetch_info: (args): FetchResponse => {
      const url = String(args.url);
      return { probeId: "probe-1", usedCookies: false, result: { kind: "video", data: video(url) } };
    },
    fetch_channel: (): ChannelDetails => ({ avatar: null, verified: false, handle: null, followers: null }),
    extract_links: (args) => [...new Set(String(args.text).match(/https?:\/\/[^\s"'<>]+/g) ?? [])],
    clipboard_links: () => [],
    previous_downloads: () => [],
    enqueue_downloads: (args) => this.#enqueue(args.requests as DownloadRequest[]),
    pause_job: (args) => {
      this.#pause(String(args.id));
      return null;
    },
    resume_job: (args) => {
      this.#resume(String(args.id));
      return null;
    },
    cancel_job: (args) => {
      const view = this.find(String(args.id));
      if (view.keptDownload) {
        // A finished download waiting to be moved is kept, to save again.
        const kept = error("notSaved", "cancelled before the download was moved into its folder; the file is kept");
        this.update(view.job.id, { status: "failed", error: kept, finishedAt: Date.now() }, null);
      } else if (view.job.status === "queued" || view.job.status === "paused") {
        this.update(view.job.id, { status: "cancelled", finishedAt: Date.now() }, null);
      }
      return null;
    },
    // Like a pause: it is saved a moment later.
    stop_recording: () => null,
    retry_job: (args) => {
      this.#retry(String(args.id));
      return null;
    },
    retry_failed: () => {
      const failed = this.jobs.filter((v) => v.job.status === "failed");
      for (const view of failed) this.#retry(view.job.id);
      return failed.length;
    },
    move_job_to_front: (args) => {
      const waiting = this.jobs.filter((v) => v.job.status === "queued");
      const first = Math.min(...waiting.map((v) => v.job.queuedAt));
      const view = this.find(String(args.id));
      if (view.job.status === "queued" && view.job.queuedAt > first) this.update(view.job.id, { queuedAt: first - 1 });
      return null;
    },
    pause_all: () => {
      for (const view of this.jobs) this.#pause(view.job.id);
      return null;
    },
    resume_all: () => {
      for (const view of this.jobs) this.#resume(view.job.id);
      return null;
    },
    remove_jobs: (args) => {
      const ids = (args.ids as string[]).filter((id) => {
        const view = this.jobs.find((v) => v.job.id === id);
        return view && !ACTIVE.includes(view.job.status);
      });
      return this.#remove(ids);
    },
    // A download kept to save again stays.
    clear_finished: () =>
      this.#remove(this.jobs.filter((v) => FINISHED.includes(v.job.status) && !v.keptDownload).map((v) => v.job.id)),
    undo_remove: (args) => {
      const back = this.#trash.filter((v) => (args.ids as string[]).includes(v.job.id));
      this.#trash = this.#trash.filter((v) => !back.includes(v));
      for (const view of back) {
        this.jobs.push(view);
        this.push({ type: "upsert", data: view });
      }
      return back.map((v) => v.job.id);
    },
    copy_job_link: () => null,
    folder_space: (): FolderSpace => ({ reachable: true, free: 120_000_000_000, scratchFree: null }),
    check_recording_place: (): RecordingPlace => ({
      writable: true,
      drive: "fixed",
      free: 120_000_000_000,
      scratchFree: null,
      sameDrive: true,
    }),
    // Nothing opens here: no window, file, folder or web page, and a dialog is
    // closed without a choice.
    open_job_page: () => null,
    pick_folder: () => null,
    pick_cookie_file: () => null,
    reveal_path: () => null,
    reveal_kept_download: () => null,
    open_job_file: () => null,
    drag_job_file: () => null,
    open_folder: () => null,
    open_github: () => null,
    open_repository: () => null,
    open_releases_page: () => null,
    open_sponsor_page: () => null,
    open_firefox_addon: () => null,
    open_bug_report: () => null,
  };
}
