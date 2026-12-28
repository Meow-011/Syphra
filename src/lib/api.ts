// Typed wrappers around the Rust commands in src-tauri/src/commands/.
// Types come from src/lib/bindings, generated from Rust (`npm run bindings`).
import { Channel, invoke } from "@tauri-apps/api/core";
import type { AppInfo } from "./bindings/AppInfo";
import type { AppUpdate } from "./bindings/AppUpdate";
import type { ChannelDetails } from "./bindings/ChannelDetails";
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

export const api = {
  getSettings: () => invoke<Settings>("get_settings"),
  saveSettings: (settings: Settings) => invoke<Settings>("save_settings", { settings }),
  appInfo: () => invoke<AppInfo>("app_info"),
  /** Where the proxy's password is kept, if it has one. */
  proxyPasswordPlace: () => invoke<PasswordPlace>("proxy_password_place"),
  /** Removes the proxy's password; returns the settings. */
  forgetProxyPassword: () => invoke<Settings>("forget_proxy_password"),
  defaultDownloadDir: () => invoke<string>("default_download_dir"),

  checkDependencies: () => invoke<DependencyReport>("check_dependencies"),
  /** Cached for an hour on the Rust side unless `force`. */
  checkToolUpdates: (force: boolean) => invoke<ToolUpdate[]>("check_tool_updates", { force }),
  /** A newer Syphra on GitHub, or null. Cached for an hour on the Rust side unless `force`. */
  checkAppUpdate: (force: boolean) => invoke<AppUpdate | null>("check_app_update", { force }),
  /** Download, verify and install the newer Syphra, which then opens instead of
   *  this one. On Windows the promise never settles when it works: the installer
   *  takes over and this window closes. */
  installAppUpdate: (onProgress: (progress: InstallProgress) => void) =>
    invoke<void>("install_app_update", { onProgress: new Channel<InstallProgress>(onProgress) }),
  /** Stops the update's download; past that point it can't be stopped. */
  cancelAppUpdate: () => invoke<boolean>("cancel_app_update"),
  installTool: (tool: Tool, onProgress: (progress: InstallProgress) => void) =>
    invoke<InstalledTool>("install_tool", {
      tool,
      onProgress: new Channel<InstallProgress>(onProgress),
    }),
  cancelInstall: () => invoke<boolean>("cancel_install"),

  fetchInfo: (url: string) => invoke<FetchResponse>("fetch_info", { url }),
  /** A YouTube channel's picture and badges (one quick request, no cookies). */
  fetchChannel: (url: string) => invoke<ChannelDetails>("fetch_channel", { url }),
  /** The links in pasted or dropped text, normalized and without repeats. */
  extractLinks: (text: string) => invoke<string[]>("extract_links", { text }),
  /** The links in the clipboard; nothing else of it is returned. */
  clipboardLinks: () => invoke<string[]>("clipboard_links"),

  /** Live job updates; calling again (after a reload) replaces the previous channel. */
  subscribeJobs: (onUpdate: (update: JobUpdate) => void) =>
    invoke<void>("subscribe_jobs", { channel: new Channel<JobUpdate>(onUpdate) }),
  listJobs: (query: JobQuery) => invoke<JobPage>("list_jobs", { query }),
  /** Resolves with the new job ids, in order. */
  enqueueDownloads: (requests: DownloadRequest[]) =>
    invoke<string[]>("enqueue_downloads", { requests }),
  /** Earlier downloads of a link (whole videos), newest first. */
  previousDownloads: (urls: string[]) => invoke<JobView[]>("previous_downloads", { urls }),
  pauseJob: (id: string) => invoke<void>("pause_job", { id }),
  resumeJob: (id: string) => invoke<void>("resume_job", { id }),
  cancelJob: (id: string) => invoke<void>("cancel_job", { id }),
  /** End a live recording and save what it holds. */
  stopRecording: (id: string) => invoke<void>("stop_recording", { id }),
  retryJob: (id: string) => invoke<void>("retry_job", { id }),
  /** Resolves with how many failed downloads went back into the queue. */
  retryFailed: () => invoke<number>("retry_failed"),
  /** Make a waiting download the next to start. */
  moveJobToFront: (id: string) => invoke<void>("move_job_to_front", { id }),
  /** Resolves with the ids actually removed (running jobs are skipped). */
  removeJobs: (ids: string[]) => invoke<string[]>("remove_jobs", { ids }),
  /** Put back downloads removed in the last few minutes; resolves with their ids. */
  undoRemove: (ids: string[]) => invoke<string[]>("undo_remove", { ids }),
  clearFinished: () => invoke<string[]>("clear_finished"),
  /** Put a download's link on the clipboard (only that text). */
  copyJobLink: (id: string) => invoke<void>("copy_job_link", { id }),
  /** Open a download's web page in the default browser. */
  openJobPage: (id: string) => invoke<void>("open_job_page", { id }),
  pauseAll: () => invoke<void>("pause_all"),
  resumeAll: () => invoke<void>("resume_all"),

  pickFolder: (current: string | null) => invoke<string | null>("pick_folder", { current }),
  pickCookieFile: () => invoke<string | null>("pick_cookie_file"),
  revealPath: (path: string) => invoke<void>("reveal_path", { path }),
  revealKeptDownload: (id: string) => invoke<void>("reveal_kept_download", { id }),
  /** Play a finished download in the default player (video and audio files only),
   *  or open its folder when it was saved as one file per chapter. */
  openJobFile: (id: string) => invoke<void>("open_job_file", { id }),
  /** Start the system's drag of a finished download's file (or folder), to drop
   *  it in a folder or another app. Resolves when it is dropped or let go. */
  dragJobFile: (id: string) => invoke<void>("drag_job_file", { id }),
  /** Whether a download folder can be used, and the free space for it. */
  folderSpace: (path: string) => invoke<FolderSpace>("folder_space", { path }),
  /** Makes the folder, and a file in it that's deleted at once. */
  checkRecordingPlace: (path: string) => invoke<RecordingPlace>("check_recording_place", { path }),
  openFolder: (path: string) => invoke<void>("open_folder", { path }),
  /** The author's GitHub page, in the default browser. */
  openGithub: () => invoke<void>("open_github"),
  /** Syphra's source code on GitHub, in the default browser. */
  openRepository: () => invoke<void>("open_repository"),
  /** The page of the newest Syphra release, in the default browser. */
  openReleasesPage: () => invoke<void>("open_releases_page"),
  /** The developer's GitHub Sponsors page, in the default browser. */
  openSponsorPage: () => invoke<void>("open_sponsor_page"),
  /** GitHub's bug report form, with the versions and the system filled in, in the default browser. */
  openBugReport: (ytDlpVersion: string | null) => invoke<void>("open_bug_report", { ytDlpVersion }),
};

/** Commands reject with a SyphraError; anything else (IPC failure, bug) is wrapped. */
export function toSyphraError(error: unknown): SyphraError {
  if (error && typeof error === "object" && "code" in error && "message" in error) {
    return error as SyphraError;
  }
  return { code: "unknown", message: String(error), detail: null, retryable: true };
}
