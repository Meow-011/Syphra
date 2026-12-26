// Window-wide UI state that more than one component changes: the Settings dialog,
// and the zoom keys.
import { settings } from "./settings.svelte";

export type SettingsTab = "general" | "tools" | "network" | "help" | "legal" | "about";

/** The zoom steps, as in a browser. */
export const ZOOM_STEPS = [0.5, 0.67, 0.75, 0.8, 0.9, 1, 1.1, 1.25, 1.5, 1.75, 2];

class Ui {
  settingsOpen = $state(false);
  settingsTab = $state<SettingsTab>("general");

  openSettings(tab: SettingsTab): void {
    this.settingsTab = tab;
    this.settingsOpen = true;
  }

  get zoom(): number {
    return settings.value?.zoom ?? 1;
  }

  setZoom(zoom: number): void {
    const next = Math.min(2, Math.max(0.5, Math.round(zoom * 100) / 100));
    if (!settings.value || next === this.zoom) return;
    void settings.update((d) => (d.zoom = next));
  }

  /** One step bigger (1) or smaller (-1). */
  stepZoom(direction: 1 | -1): void {
    const now = this.zoom;
    const next =
      direction > 0
        ? ZOOM_STEPS.find((z) => z > now + 0.001)
        : [...ZOOM_STEPS].reverse().find((z) => z < now - 0.001);
    if (next != null) this.setZoom(next);
  }
}

export const ui = new Ui();
