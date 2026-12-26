// The download queue and history, kept in step with Rust through live updates.
//
// Rust owns the truth (SQLite + the job manager). This store shows one filtered,
// paged slice of it: a list query, then live updates merged in as they arrive.
import { api, toSyphraError } from "./api";
import type { DownloadRequest } from "./bindings/DownloadRequest";
import type { JobRecord } from "./bindings/JobRecord";
import type { JobUpdate } from "./bindings/JobUpdate";
import type { JobView } from "./bindings/JobView";
import type { StatusCounts } from "./bindings/StatusCounts";
import type { StatusFilter } from "./bindings/StatusFilter";
import type { SyphraError } from "./bindings/SyphraError";

const PAGE_SIZE = 100;
const ACTIVE = new Set(["queued", "running", "paused"]);
const EMPTY_COUNTS: StatusCounts = {
  all: 0,
  active: 0,
  queued: 0,
  running: 0,
  paused: 0,
  completed: 0,
  failed: 0,
  cancelled: 0,
};

export function matchesFilter(job: JobRecord, filter: StatusFilter, search: string): boolean {
  const statusOk =
    filter === "all" || (filter === "active" ? ACTIVE.has(job.status) : job.status === filter);
  if (!statusOk) return false;
  const q = search.trim().toLowerCase();
  return !q || job.title.toLowerCase().includes(q) || job.url.toLowerCase().includes(q);
}

class JobStore {
  items = $state<JobView[]>([]);
  counts = $state<StatusCounts>({ ...EMPTY_COUNTS });
  filter = $state<StatusFilter>("all");
  search = $state("");
  hasMore = $state(false);
  loading = $state(false);
  /** The last failed action (pause, remove...), shown above the list. */
  error = $state<SyphraError | null>(null);
  /** Jobs asked to stop that haven't stopped yet. */
  stopping = $state<Record<string, "pause" | "cancel">>({});

  #loadSeq = 0;
  /** Updates that arrive while a list query is in flight, merged into its result. */
  #pending: Map<string, JobView | null> | null = null;
  #countsTimer: ReturnType<typeof setTimeout> | undefined;

  async init(): Promise<void> {
    // Subscribe before listing so nothing that happens in between is missed.
    await api.subscribeJobs((update) => this.apply(update));
    await this.load();
  }

  setFilter(filter: StatusFilter): void {
    if (filter === this.filter) return;
    this.filter = filter;
    void this.load();
  }

  setSearch(search: string): void {
    if (search === this.search) return;
    this.search = search;
    void this.load();
  }

  /** Show new jobs: drop a filter or search that would hide them. */
  revealNew(): void {
    if (this.filter === "all" || this.filter === "active") {
      if (!this.search) return;
    }
    this.filter = "all";
    this.search = "";
    void this.load();
  }

  async load(): Promise<void> {
    const seq = ++this.#loadSeq;
    this.loading = true;
    this.#pending = new Map();
    try {
      const page = await api.listJobs({
        search: this.search.trim() || null,
        filter: this.filter,
        limit: PAGE_SIZE,
        before: null,
      });
      if (seq !== this.#loadSeq) return;
      this.items = this.mergePending(page.jobs);
      this.counts = page.counts;
      this.hasMore = page.hasMore;
    } catch (error) {
      if (seq === this.#loadSeq) this.error = toSyphraError(error);
    } finally {
      if (seq === this.#loadSeq) {
        this.loading = false;
        this.#pending = null;
      }
    }
  }

  async loadMore(): Promise<void> {
    const last = this.items.at(-1);
    if (!last || !this.hasMore || this.loading) return;
    this.loading = true;
    try {
      const page = await api.listJobs({
        search: this.search.trim() || null,
        filter: this.filter,
        limit: PAGE_SIZE,
        before: last.job.createdAt,
      });
      const known = new Set(this.items.map((v) => v.job.id));
      this.items.push(...page.jobs.filter((v) => !known.has(v.job.id)));
      this.hasMore = page.hasMore;
    } catch (error) {
      this.error = toSyphraError(error);
    } finally {
      this.loading = false;
    }
  }

  private mergePending(jobs: JobView[]): JobView[] {
    const pending = this.#pending;
    if (!pending?.size) return jobs;
    const merged = jobs
      .filter((v) => pending.get(v.job.id) !== null)
      .map((v) => {
        const newer = pending.get(v.job.id);
        return newer && newer.job.updatedAt >= v.job.updatedAt ? newer : v;
      })
      .filter((v) => matchesFilter(v.job, this.filter, this.search));
    const listed = new Set(merged.map((v) => v.job.id));
    for (const [id, view] of pending) {
      if (view && !listed.has(id) && matchesFilter(view.job, this.filter, this.search)) {
        merged.push(view);
      }
    }
    return merged.sort((a, b) => b.job.createdAt - a.job.createdAt);
  }

  private apply(update: JobUpdate): void {
    switch (update.type) {
      case "progress": {
        const item = this.items.find((v) => v.job.id === update.data.id);
        if (item && item.job.status === "running") item.progress = update.data.progress;
        break;
      }
      case "upsert": {
        const view = update.data;
        this.#pending?.set(view.job.id, view);
        if (view.job.status !== "running" && view.job.id in this.stopping) {
          delete this.stopping[view.job.id];
        }
        this.upsert(view);
        this.scheduleCounts();
        break;
      }
      case "removed": {
        const gone = new Set(update.data);
        for (const id of gone) this.#pending?.set(id, null);
        this.items = this.items.filter((v) => !gone.has(v.job.id));
        this.scheduleCounts();
        break;
      }
    }
  }

  private upsert(view: JobView): void {
    const index = this.items.findIndex((v) => v.job.id === view.job.id);
    const visible = matchesFilter(view.job, this.filter, this.search);
    if (index >= 0) {
      const current = this.items[index];
      if (view.job.updatedAt < current.job.updatedAt) return; // stale
      if (visible) this.items[index] = view;
      else this.items.splice(index, 1);
      return;
    }
    if (!visible) return;
    const last = this.items.at(-1);
    // Older than everything loaded: it belongs to a page not loaded yet.
    if (this.hasMore && last && view.job.createdAt < last.job.createdAt) return;
    const at = this.items.findIndex((v) => v.job.createdAt < view.job.createdAt);
    if (at < 0) this.items.push(view);
    else this.items.splice(at, 0, view);
  }

  /** Counts cover the whole history; refresh them shortly after changes settle. */
  private scheduleCounts(): void {
    clearTimeout(this.#countsTimer);
    this.#countsTimer = setTimeout(async () => {
      try {
        const page = await api.listJobs({ search: null, filter: "all", limit: 1, before: null });
        this.counts = page.counts;
      } catch {
        // Counts are cosmetic; the next change refreshes them again.
      }
    }, 250);
  }

  private async run(action: () => Promise<unknown>): Promise<boolean> {
    this.error = null;
    try {
      await action();
      return true;
    } catch (error) {
      this.error = toSyphraError(error);
      return false;
    }
  }

  enqueue(requests: DownloadRequest[]): Promise<boolean> {
    return this.run(async () => {
      await api.enqueueDownloads(requests);
      this.revealNew();
    });
  }

  async pause(view: JobView): Promise<void> {
    const id = view.job.id;
    if (view.job.status === "running") this.stopping[id] = "pause";
    if (!(await this.run(() => api.pauseJob(id)))) delete this.stopping[id];
  }

  resume(view: JobView): Promise<boolean> {
    return this.run(() => api.resumeJob(view.job.id));
  }

  async cancel(view: JobView): Promise<void> {
    const id = view.job.id;
    if (view.job.status === "running") this.stopping[id] = "cancel";
    if (!(await this.run(() => api.cancelJob(id)))) delete this.stopping[id];
  }

  retry(view: JobView): Promise<boolean> {
    return this.run(() => api.retryJob(view.job.id));
  }

  remove(view: JobView): Promise<boolean> {
    return this.run(() => api.removeJobs([view.job.id]));
  }

  clearFinished(): Promise<boolean> {
    return this.run(() => api.clearFinished());
  }

  pauseAll(): Promise<boolean> {
    for (const view of this.items) {
      if (view.job.status === "running") this.stopping[view.job.id] = "pause";
    }
    return this.run(() => api.pauseAll());
  }

  resumeAll(): Promise<boolean> {
    return this.run(() => api.resumeAll());
  }
}

export const jobs = new JobStore();
