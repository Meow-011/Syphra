// This copy of Syphra and the computer it runs on: version, system, and the
// folders it keeps its files in. Fetched once at startup (App.svelte). Also
// whether a newer Syphra has been published, and installing it.
import { api, toSyphraError } from "./api";
import type { AppInfo } from "./bindings/AppInfo";
import type { AppUpdate } from "./bindings/AppUpdate";
import type { InstallProgress } from "./bindings/InstallProgress";
import type { SyphraError } from "./bindings/SyphraError";
import { formatBytes } from "./format";

/** Where installing the newer Syphra has got to. */
export type UpdateStep =
  /** Nothing happening. */
  | "idle"
  /** Downloads are running: asking whether to pause them and go ahead. */
  | "confirm"
  /** Downloading, checking the signature, then starting the installer. */
  | "working"
  /** Installed: Syphra is closing and the new version opening. */
  | "restarting";

class AppStore {
  info = $state<AppInfo | null>(null);

  /** A newer version on GitHub, once a check has found one. */
  update = $state<AppUpdate | null>(null);
  /** A check finished, with or without finding one. */
  updateChecked = $state(false);
  checkingUpdate = $state(false);
  updateError = $state<SyphraError | null>(null);
  /** The status bar's notice was put away until Syphra starts again. */
  updateHidden = $state(false);
  /** The notice about the history database, likewise. */
  historyHidden = $state(false);

  updateStep = $state<UpdateStep>("idle");
  /** How the download is going, while `updateStep` is "working". */
  updateProgress = $state<InstallProgress | null>(null);
  /** Why the last try to install the update failed. */
  installError = $state<SyphraError | null>(null);

  /** `windows`, `macos` or `linux`; empty until known. */
  get os(): string {
    return this.info?.os ?? "";
  }

  async load(): Promise<void> {
    try {
      this.info = await api.appInfo();
    } catch {
      // Shown as unknown; Settings asks again when it opens.
    }
  }

  /** Ask GitHub whether a newer Syphra is out. Nothing is downloaded. */
  async checkForUpdate(force = false): Promise<void> {
    if (this.checkingUpdate) return;
    this.checkingUpdate = true;
    this.updateError = null;
    try {
      this.update = await api.checkAppUpdate(force);
      this.updateChecked = true;
    } catch (error) {
      this.updateError = toSyphraError(error);
    } finally {
      this.checkingUpdate = false;
    }
  }

  /** The release page, where the new version's installers are. */
  openReleasesPage(): Promise<void> {
    return api.openReleasesPage();
  }

  /** Update, the button: asks first while `running` downloads are going, since
   *  they pause while Syphra updates. */
  requestUpdate(running: number): void {
    if (this.updateStep !== "idle") return;
    if (running > 0) {
      this.updateStep = "confirm";
      return;
    }
    void this.installUpdate();
  }

  /** Download, verify and install the newer Syphra, which then opens in place
   *  of this one. */
  async installUpdate(): Promise<void> {
    if (this.updateStep === "working" || this.updateStep === "restarting") return;
    this.updateStep = "working";
    this.updateProgress = null;
    this.installError = null;
    try {
      await api.installAppUpdate((progress) => {
        this.updateProgress = progress;
      });
      this.updateStep = "restarting";
    } catch (error) {
      const err = toSyphraError(error);
      if (err.code !== "cancelled") this.installError = err;
      this.updateStep = "idle";
      this.updateProgress = null;
    }
  }

  /** Back out of the question, or stop the download. */
  cancelUpdate(): void {
    if (this.updateStep === "confirm") {
      this.updateStep = "idle";
    } else if (this.updateStep === "working") {
      void api.cancelAppUpdate();
    }
  }

  /** Whether the download can still be stopped. */
  get updateCancellable(): boolean {
    return this.updateStep === "working" && (this.updateProgress == null || this.updateProgress.stage === "downloading");
  }

  /** "42%", or "3.1 MB" when the size isn't known, while downloading. */
  get updateAmount(): string {
    const p = this.updateProgress;
    if (p?.stage !== "downloading") return "";
    if (p.total && p.total > 0) return `${Math.min(100, Math.floor((p.received / p.total) * 100))}%`;
    return formatBytes(p.received);
  }

  /** The update's progress as a word: "Downloading", then "Installing". */
  get updateActivity(): string {
    const stage = this.updateProgress?.stage;
    if (this.updateStep === "restarting") return "Restarting";
    if (stage === "verifying") return "Checking";
    if (stage === "installing" || stage === "extracting") return "Installing";
    return "Downloading";
  }

  /** What went wrong with the update, in a sentence. */
  get installErrorText(): string {
    switch (this.installError?.code) {
      case undefined:
        return "";
      case "unsupportedPlatform":
        return "This release has no update file for this copy of Syphra. Get it from the release page instead.";
      case "checksumMismatch":
        return "The downloaded update didn't pass the signature check, so it wasn't installed.";
      case "network":
      case "timeout":
      case "proxy":
        return "Couldn't download the update. Check your connection and try again.";
      case "fileSystem":
      case "diskFull":
        return "Couldn't save the update on this computer. Check the free space and try again.";
      case "busy":
        return "Syphra is already being updated.";
      default:
        return "Couldn't install the update. Try again, or get it from the release page.";
    }
  }
}

export const app = new AppStore();
