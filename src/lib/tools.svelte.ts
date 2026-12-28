// yt-dlp / FFmpeg / Deno: what is installed, what is newer, and installing.
import { api, toSyphraError } from "./api";
import type { DependencyReport } from "./bindings/DependencyReport";
import type { InstallProgress } from "./bindings/InstallProgress";
import type { SyphraError } from "./bindings/SyphraError";
import type { Tool } from "./bindings/Tool";
import type { ToolStatus } from "./bindings/ToolStatus";
import type { ToolUpdate } from "./bindings/ToolUpdate";
import { jobs } from "./jobs.svelte";

export interface InstallState {
  tool: Tool;
  progress: InstallProgress | null;
}

/** The tools, in the order they are listed. */
export const TOOLS: readonly Tool[] = ["ytDlp", "ffmpeg", "deno"];

class ToolsStore {
  report = $state<DependencyReport | null>(null);
  loading = $state(true);
  error = $state<SyphraError | null>(null);

  updates = $state<ToolUpdate[] | null>(null);
  checking = $state(false);
  checkError = $state<SyphraError | null>(null);

  installing = $state<InstallState | null>(null);
  installError = $state<{ tool: Tool; error: SyphraError } | null>(null);

  /** Lookups under way (a link's details, a channel's picture). They run the
   *  tools, which can't be replaced meanwhile. */
  lookups = $state(0);

  /** Why no tool can be installed or updated right now: downloads or lookups
   *  are running it (Windows can't replace a running program). */
  busy = $derived(
    jobs.counts.running > 0
      ? "Pause the running downloads first"
      : this.lookups > 0
        ? "Wait for the link being fetched"
        : null,
  );

  /** Run `lookup`, counted in `lookups` while it runs. */
  async lookingUp<T>(lookup: () => Promise<T>): Promise<T> {
    this.lookups++;
    try {
      return await lookup();
    } finally {
      this.lookups--;
    }
  }

  status(tool: Tool): ToolStatus | null {
    if (!this.report) return null;
    return { ytDlp: this.report.ytDlp, ffmpeg: this.report.ffmpeg, deno: this.report.deno }[tool];
  }

  update(tool: Tool): ToolUpdate | null {
    return this.updates?.find((u) => u.tool === tool) ?? null;
  }

  /** Whether Syphra can install `tool` here (as far as known before checking). */
  installable(tool: Tool): boolean {
    return this.update(tool)?.supported ?? true;
  }

  /** Installed tools with a newer release. */
  get outdated(): Tool[] {
    return (this.updates ?? [])
      .filter((u) => u.updateAvailable && u.installed != null)
      .map((u) => u.tool);
  }

  /** Missing or broken tools Syphra can't download without. Deno only helps with YouTube. */
  get missingRequired(): Tool[] {
    return this.missing.filter((t) => t !== "deno");
  }

  /** Tools that are missing or broken; Deno counts (YouTube needs it). */
  get missing(): Tool[] {
    const r = this.report;
    if (!r) return [];
    const broken = (t: ToolStatus) => !t.found || t.error != null;
    const out: Tool[] = [];
    if (broken(r.ytDlp)) out.push("ytDlp");
    if (broken(r.ffmpeg) || broken(r.ffprobe)) out.push("ffmpeg");
    if (broken(r.deno)) out.push("deno");
    return out;
  }

  async refresh(): Promise<void> {
    this.loading = true;
    this.error = null;
    try {
      this.report = await api.checkDependencies();
    } catch (error) {
      this.error = toSyphraError(error);
    } finally {
      this.loading = false;
    }
  }

  async checkUpdates(force = false): Promise<void> {
    if (this.checking) return;
    this.checking = true;
    this.checkError = null;
    try {
      this.updates = await api.checkToolUpdates(force);
    } catch (error) {
      this.checkError = toSyphraError(error);
    } finally {
      this.checking = false;
    }
  }

  /** Install or update one tool. Resolves true on success. */
  async install(tool: Tool): Promise<boolean> {
    if (this.installing) return false;
    this.installing = { tool, progress: null };
    this.installError = null;
    let ok = false;
    try {
      await api.installTool(tool, (progress) => {
        if (this.installing?.tool === tool) this.installing.progress = progress;
      });
      ok = true;
    } catch (error) {
      const err = toSyphraError(error);
      if (err.code !== "cancelled") this.installError = { tool, error: err };
    } finally {
      this.installing = null;
    }
    await this.refresh();
    if (ok) await this.checkUpdates(false);
    return ok;
  }

  /** Install every missing tool Syphra can install, one after another. */
  async installMissing(): Promise<void> {
    for (const tool of this.missing.filter((t) => this.installable(t))) {
      if (!(await this.install(tool))) break;
    }
  }

  cancelInstall(): void {
    void api.cancelInstall();
  }
}

export const tools = new ToolsStore();
