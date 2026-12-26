// Typed wrappers around the Rust commands in src-tauri/src/commands.rs.
// Types come from src/lib/bindings, generated from Rust (`npm run bindings`).
import { Channel, invoke } from "@tauri-apps/api/core";
import type { DependencyReport } from "./bindings/DependencyReport";
import type { DownloadRequest } from "./bindings/DownloadRequest";
import type { FetchResponse } from "./bindings/FetchResponse";
import type { JobEvent } from "./bindings/JobEvent";
import type { SyphraError } from "./bindings/SyphraError";

export const api = {
  checkDependencies: () => invoke<DependencyReport>("check_dependencies"),

  defaultDownloadDir: () => invoke<string>("default_download_dir"),

  fetchInfo: (url: string) => invoke<FetchResponse>("fetch_info", { url }),

  /** Resolves with the job id once queued; events keep arriving on `onEvent`. */
  startDownload: (request: DownloadRequest, onEvent: (event: JobEvent) => void) =>
    invoke<string>("start_download", { request, onEvent: new Channel<JobEvent>(onEvent) }),

  cancelDownload: (jobId: string) => invoke<boolean>("cancel_download", { jobId }),

  pickFolder: (current: string | null) => invoke<string | null>("pick_folder", { current }),

  revealPath: (path: string) => invoke<void>("reveal_path", { path }),

  openFolder: (path: string) => invoke<void>("open_folder", { path }),
};

/** Commands reject with a SyphraError; anything else (IPC failure, bug) is wrapped. */
export function toSyphraError(error: unknown): SyphraError {
  if (error && typeof error === "object" && "code" in error && "message" in error) {
    return error as SyphraError;
  }
  return { code: "unknown", message: String(error), detail: null, retryable: true };
}
