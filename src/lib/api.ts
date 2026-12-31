// Typed wrappers around the Rust commands in src-tauri/src/commands/.
// Types come from src/lib/bindings, generated from Rust (`npm run bindings`).
import { Channel, invoke } from "@tauri-apps/api/core";
import type { AppInfo } from "./bindings/AppInfo";
import type { AppUpdate } from "./bindings/AppUpdate";
import type { ChannelDetails } from "./bindings/ChannelDetails";
import type { Commands } from "./bindings/Commands";
import type { DependencyReport } from "./bindings/DependencyReport";
import type { DownloadRequest } from "./bindings/DownloadRequest";
import type { FetchResponse } from "./bindings/FetchResponse";
import type { FolderSpace } from "./bindings/FolderSpace";
import type { RecordingPlace } from "./bindings/RecordingPlace";
import type { InstalledTool } from "./bindings/InstalledTool";
import type { InstallProgress } from "./bindings/InstallProgress";
import type { JobPage } from "./bindings/JobPage";
import type { JobQuery } from "./bindings/JobQuery";
import type { JobUpdate } from "./bindings/JobUpdate";
import type { JobView } from "./bindings/JobView";
import type { PasswordPlace } from "./bindings/PasswordPlace";
import type { Settings } from "./bindings/Settings";
import type { SyphraError } from "./bindings/SyphraError";
import type { Tool } from "./bindings/Tool";
import type { ToolUpdate } from "./bindings/ToolUpdate";

/** A command the window can call: Rust's list of them (bindings/Commands.ts). */
export type Command = keyof Commands;
/** What a command is sent: the arguments it reads, by name. */
export type ArgsOf<C extends Command> = { [K in Commands[C]]: unknown };
/** A command and its arguments, if it takes any. */
type Call = { [C in Command]: [Commands[C]] extends [never] ? [command: C] : [command: C, args: ArgsOf<C>] }[Command];

/** `invoke`, held to Rust's list of commands: a command that isn't on it, or
 *  arguments it doesn't take (or misses), don't type-check. */
function call<T>(...[command, args]: Call): Promise<T> {
  return invoke<T>(command, args);
}

export const api = {
  getSettings: () => call<Settings>("get_settings"),
  saveSettings: (settings: Settings) => call<Settings>("save_settings", { settings }),
  appInfo: () => call<AppInfo>("app_info"),
  /** Where the proxy's password is kept, if it has one. */
  proxyPasswordPlace: () => call<PasswordPlace>("proxy_password_place"),
  /** Removes the proxy's password; returns the settings. */
  forgetProxyPassword: () => call<Settings>("forget_proxy_password"),
  defaultDownloadDir: () => call<string>("default_download_dir"),

  checkDependencies: () => call<DependencyReport>("check_dependencies"),
  /** Cached for an hour on the Rust side unless `force`. */
  checkToolUpdates: (force: boolean) => call<ToolUpdate[]>("check_tool_updates", { force }),
  /** A newer Syphra on GitHub, or null. Cached for an hour on the Rust side unless `force`. */
  checkAppUpdate: (force: boolean) => call<AppUpdate | null>("check_app_update", { force }),
  /** Download, verify and install the newer Syphra, which then opens instead of
   *  this one. On Windows the promise never settles when it works: the installer
   *  takes over and this window closes. */
  installAppUpdate: (onProgress: (progress: InstallProgress) => void) =>
    call<void>("install_app_update", { onProgress: new Channel<InstallProgress>(onProgress) }),
  /** Stops the update's download; past that point it can't be stopped. */
  cancelAppUpdate: () => call<boolean>("cancel_app_update"),
  installTool: (tool: Tool, onProgress: (progress: InstallProgress) => void) =>
    call<InstalledTool>("install_tool", {
      tool,
      onProgress: new Channel<InstallProgress>(onProgress),
    }),
  cancelInstall: () => call<boolean>("cancel_install"),

  fetchInfo: (url: string) => call<FetchResponse>("fetch_info", { url }),
  /** A YouTube channel's picture and badges (one quick request, no cookies). */
  fetchChannel: (url: string) => call<ChannelDetails>("fetch_channel", { url }),
  /** The links in pasted or dropped text, normalized and without repeats. */
  extractLinks: (text: string) => call<string[]>("extract_links", { text }),
  /** The links in the clipboard; nothing else of it is returned. */
  clipboardLinks: () => call<string[]>("clipboard_links"),
  /** Links sent from the browser (syphra://), checked as the link box checks one.
   *  One that came before goes to `onLink` at once; calling again (after a
   *  reload) replaces the previous channel. */
  subscribeLinks: (onLink: (link: string) => void) =>
    call<void>("subscribe_links", { channel: new Channel<string>(onLink) }),

  /** Live job updates; calling again (after a reload) replaces the previous channel. */
  subscribeJobs: (onUpdate: (update: JobUpdate) => void) =>
    call<void>("subscribe_jobs", { channel: new Channel<JobUpdate>(onUpdate) }),
  listJobs: (query: JobQuery) => call<JobPage>("list_jobs", { query }),
  /** Resolves with the new job ids, in order. */
  enqueueDownloads: (requests: DownloadRequest[]) =>
    call<string[]>("enqueue_downloads", { requests }),
  /** Earlier downloads of a link (whole videos), newest first. */
  previousDownloads: (urls: string[]) => call<JobView[]>("previous_downloads", { urls }),
  pauseJob: (id: string) => call<void>("pause_job", { id }),
  resumeJob: (id: string) => call<void>("resume_job", { id }),
  cancelJob: (id: string) => call<void>("cancel_job", { id }),
  /** End a live recording and save what it holds. */
  stopRecording: (id: string) => call<void>("stop_recording", { id }),
  retryJob: (id: string) => call<void>("retry_job", { id }),
  /** Resolves with how many failed downloads went back into the queue. */
  retryFailed: () => call<number>("retry_failed"),
  /** Make a waiting download the next to start. */
  moveJobToFront: (id: string) => call<void>("move_job_to_front", { id }),
  /** Resolves with the ids actually removed (running jobs are skipped). */
  removeJobs: (ids: string[]) => call<string[]>("remove_jobs", { ids }),
  /** Put back downloads removed in the last few minutes; resolves with their ids. */
  undoRemove: (ids: string[]) => call<string[]>("undo_remove", { ids }),
  clearFinished: () => call<string[]>("clear_finished"),
  /** Put a download's link on the clipboard (only that text). */
  copyJobLink: (id: string) => call<void>("copy_job_link", { id }),
  /** Open a download's web page in the default browser. */
  openJobPage: (id: string) => call<void>("open_job_page", { id }),
  pauseAll: () => call<void>("pause_all"),
  resumeAll: () => call<void>("resume_all"),

  pickFolder: (current: string | null) => call<string | null>("pick_folder", { current }),
  pickCookieFile: () => call<string | null>("pick_cookie_file"),
  revealPath: (path: string) => call<void>("reveal_path", { path }),
  revealKeptDownload: (id: string) => call<void>("reveal_kept_download", { id }),
  /** Play a finished download in the default player (video and audio files only),
   *  or open its folder when it was saved as one file per chapter. */
  openJobFile: (id: string) => call<void>("open_job_file", { id }),
  /** Start the system's drag of a finished download's file (or folder), to drop
   *  it in a folder or another app. Resolves when it is dropped or let go. */
  dragJobFile: (id: string) => call<void>("drag_job_file", { id }),
  /** Whether a download folder can be used, and the free space for it. */
  folderSpace: (path: string) => call<FolderSpace>("folder_space", { path }),
  /** Makes the folder, and a file in it that's deleted at once. */
  checkRecordingPlace: (path: string) => call<RecordingPlace>("check_recording_place", { path }),
  openFolder: (path: string) => call<void>("open_folder", { path }),
  /** The author's GitHub page, in the default browser. */
  openGithub: () => call<void>("open_github"),
  /** Syphra's source code on GitHub, in the default browser. */
  openRepository: () => call<void>("open_repository"),
  /** The page of the newest Syphra release, in the default browser. */
  openReleasesPage: () => call<void>("open_releases_page"),
  /** The developer's GitHub Sponsors page, in the default browser. */
  openSponsorPage: () => call<void>("open_sponsor_page"),
  /** Send to Syphra, the Firefox add-on, on Firefox Add-ons, in the default browser. */
  openFirefoxAddon: () => call<void>("open_firefox_addon"),
  /** GitHub's bug report form, with the versions and the system filled in, in the default browser. */
  openBugReport: (ytDlpVersion: string | null) => call<void>("open_bug_report", { ytDlpVersion }),
};

/** Commands reject with a SyphraError; anything else (IPC failure, bug) is wrapped. */
export function toSyphraError(error: unknown): SyphraError {
  if (error && typeof error === "object" && "code" in error && "message" in error) {
    return error as SyphraError;
  }
  return { code: "unknown", message: String(error), detail: null, retryable: true };
}
