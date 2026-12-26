// This copy of Syphra and the computer it runs on: version, system, and the
// folders it keeps its files in. Fetched once at startup (App.svelte). Also
// whether a newer Syphra has been published.
import { api, toSyphraError } from "./api";
import type { AppInfo } from "./bindings/AppInfo";
import type { AppUpdate } from "./bindings/AppUpdate";
import type { SyphraError } from "./bindings/SyphraError";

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
}

export const app = new AppStore();
