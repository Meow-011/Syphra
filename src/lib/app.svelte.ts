// This copy of Syphra and the computer it runs on: version, system, and the
// folders it keeps its files in. Fetched once at startup (App.svelte).
import { api } from "./api";
import type { AppInfo } from "./bindings/AppInfo";

class AppStore {
  info = $state<AppInfo | null>(null);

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
}

export const app = new AppStore();
