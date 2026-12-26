// App settings, stored by Rust in the app database.
import { api, toSyphraError } from "./api";
import type { Settings } from "./bindings/Settings";
import type { SyphraError } from "./bindings/SyphraError";

/** Keys used by pre-release builds before settings moved into the database. */
const LEGACY_KEYS = ["syphra.consent.v1", "syphra.destDir", "syphra.preset"];

class SettingsStore {
  value = $state<Settings | null>(null);
  /** The last save failed (invalid proxy, unreadable database...). */
  error = $state<SyphraError | null>(null);
  /** Download folder suggested when none is chosen (the system Downloads folder). */
  fallbackDir = $state("");

  get destDir(): string {
    return this.value?.destDir || this.fallbackDir;
  }

  async load(): Promise<void> {
    LEGACY_KEYS.forEach((key) => localStorage.removeItem(key));
    try {
      this.value = await api.getSettings();
    } catch (error) {
      this.error = toSyphraError(error);
      return;
    }
    if (!this.value.destDir) {
      this.fallbackDir = await api.defaultDownloadDir().catch(() => "");
    }
  }

  /** Ask for a download folder, starting at the current one, and save the choice.
   *  Throws when the folder picker can't be shown. */
  async pickDestDir(): Promise<void> {
    const picked = await api.pickFolder(this.destDir || null);
    if (picked) await this.update((d) => (d.destDir = picked));
  }

  /** Save a change; on failure the previous settings come back and `error` says why. */
  async update(change: (draft: Settings) => void): Promise<boolean> {
    if (!this.value) return false;
    const previous = $state.snapshot(this.value) as Settings;
    const next = structuredClone(previous);
    change(next);
    this.value = next;
    try {
      this.value = await api.saveSettings(next);
      this.error = null;
      return true;
    } catch (error) {
      this.value = previous;
      this.error = toSyphraError(error);
      return false;
    }
  }
}

export const settings = new SettingsStore();
