// The download queue and history, kept in step with Rust through live updates.
//
// Rust owns the truth (SQLite + the job manager). This store shows what the current
// tab asks for: the queue in the order it runs (all of it, up to 500), then
// finished downloads, most recently finished first, a page at a time. Live updates
// are merged in as they arrive.
import { api, toSyphraError } from "./api";
import type { DownloadRequest } from "./bindings/DownloadRequest";
import type { JobRecord } from "./bindings/JobRecord";
import type { JobStatus } from "./bindings/JobStatus";
import type { JobUpdate } from "./bindings/JobUpdate";
import type { JobView } from "./bindings/JobView";
import type { StatusCounts } from "./bindings/StatusCounts";
import type { StatusFilter } from "./bindings/StatusFilter";
import type { SyphraError } from "./bindings/SyphraError";
import { disk } from "./disk.svelte";

const PAGE_SIZE = 100;
const ACTIVE = new Set<JobStatus>(["queued", "running", "paused"]);
/** Running first, then waiting, then paused: the order Rust lists the queue in. */
const RANK: Partial<Record<JobStatus, number>> = { running: 0, queued: 1, paused: 2 };
/** How long "Undo" is offered after removing downloads. */
const UNDO_MS = 8000;
const NOTICE_MS = 3000;
const EMPTY_COUNTS: StatusCounts = {
  all: 0,
  active: 0,
  queued: 0,
  running: 0,
  recording: 0,
  paused: 0,
  completed: 0,
  failed: 0,
  cancelled: 0,
};

export function isActive(job: JobRecord): boolean {
  return ACTIVE.has(job.status);
}

/** When a download ended; one that hasn't, when it was added. */
export function endedAt(job: JobRecord): number {
  return job.finishedAt ?? job.createdAt;
}

/** Finished downloads by the day they ended, newest group first. */
export interface DayGroup {
  key: "today" | "yesterday" | "earlier";
  label: string;
  views: JobView[];
}

/** Split `views` (most recently finished first) into Today, Yesterday and
 *  Earlier, by the local calendar day at `now`; empty groups are left out. */
export function byDay(views: JobView[], now: number): DayGroup[] {
  const midnight = new Date(now);
  midnight.setHours(0, 0, 0, 0);
  const today = midnight.getTime();
  midnight.setDate(midnight.getDate() - 1);
  const yesterday = midnight.getTime();
  const groups: DayGroup[] = [
    { key: "today", label: "Today", views: [] },
    { key: "yesterday", label: "Yesterday", views: [] },
    { key: "earlier", label: "Earlier", views: [] },
  ];
  for (const view of views) {
    const at = endedAt(view.job);
    groups[at >= today ? 0 : at >= yesterday ? 1 : 2].views.push(view);
  }
  return groups.filter((g) => g.views.length > 0);
}

/** A live recording rather than a download. */
export function isLiveJob(job: JobRecord): boolean {
  return job.options.live != null;
}

/** A live recording that has recorded something: it can't pause, only stop
 *  (and be saved) or be cancelled. One still waiting for its stream pauses. */
export function isRecording(view: JobView): boolean {
  return view.job.status === "running" && isLiveJob(view.job) && view.progress?.recordedSecs != null;
}

/** A live recording being made into its file, after the stream ended or Stop. */
export function isSavingRecording(view: JobView): boolean {
  const stage = view.progress?.stage;
  return (
    isLiveJob(view.job) && view.job.status === "running" && (stage === "processing" || stage === "finalizing")
  );
}

/** Finished, and its file is still there to open. */
export function canOpen(view: JobView): boolean {
  return view.job.status === "completed" && view.fileExists !== false;
}

/** What a download being paused, cancelled or ended is waiting for. */
export type Stopping = "pause" | "cancel" | "finish";

/** What can be done with a download in the queue now, and what is greyed out:
 *  the one rule for its row's buttons (JobCard), its right-click menu (jobmenu)
 *  and its keys (JobList). Each words and lays it out its own way. */
export interface RowActions {
  /** Start next: it waits behind others. */
  moveToTop: boolean;
  /** Pause a download, resume a paused one, or end a recording and save it. */
  toggle: { action: "pause" | "resume" | "stop"; disabled: boolean } | null;
  /** Cancel it: greyed out while that's under way. */
  cancel: { disabled: boolean } | null;
  /** Open the saved file, and show it in its folder. */
  open: boolean;
  /** Start it again: retry a failure, save a kept download again, or download a
   *  finished one again. */
  again: "retry" | "saveAgain" | "downloadAgain" | null;
  /** Show the download Syphra kept, to copy it elsewhere by hand. */
  showKept: boolean;
  /** Take it off the list: only finished ones, the others are cancelled first. */
  remove: boolean;
}

/** The actions of a download, at `position` in line (0: starts next) and while
 *  `stopping`. */
export function rowActions(view: JobView, at: { position?: number | null; stopping?: Stopping }): RowActions {
  const { status } = view.job;
  const { position, stopping } = at;
  if (isActive(view.job)) {
    let toggle: RowActions["toggle"];
    if (isRecording(view)) {
      // Not while it's being saved: that already ends it.
      toggle = { action: "stop", disabled: stopping != null || isSavingRecording(view) };
    } else if (status === "paused") {
      toggle = { action: "resume", disabled: false };
    } else {
      toggle = { action: "pause", disabled: stopping != null };
    }
    return {
      moveToTop: status === "queued" && position != null && position > 0,
      toggle,
      cancel: { disabled: stopping === "cancel" },
      open: false,
      again: null,
      showKept: false,
      remove: false,
    };
  }
  return {
    moveToTop: false,
    toggle: null,
    cancel: null,
    open: canOpen(view),
    again: status === "completed" ? "downloadAgain" : view.keptDownload ? "saveAgain" : "retry",
    showKept: view.keptDownload,
    remove: true,
  };
}

function matchesFilter(job: JobRecord, filter: StatusFilter, search: string): boolean {
  const statusOk =
    filter === "all" ||
    (filter === "active" ? isActive(job) : filter === "finished" ? !isActive(job) : job.status === filter);
  if (!statusOk) return false;
  const q = search.trim().toLowerCase();
  return !q || job.title.toLowerCase().includes(q) || job.url.toLowerCase().includes(q);
}

function byId(a: JobRecord, b: JobRecord): number {
  return a.id < b.id ? -1 : a.id > b.id ? 1 : 0;
}

/** The order downloads run in, as Rust lists it. */
function queueOrder(a: JobView, b: JobView): number {
  const x = a.job;
  const y = b.job;
  return (
    (RANK[x.status] ?? 2) - (RANK[y.status] ?? 2) ||
    x.queuedAt - y.queuedAt ||
    x.createdAt - y.createdAt ||
    byId(x, y)
  );
}

/** Most recently finished first, as Rust lists it. */
function finishedOrder(a: JobView, b: JobView): number {
  const x = a.job;
  const y = b.job;
  return endedAt(y) - endedAt(x) || byId(x, y);
}

/** Downloads just removed, while they can still be put back. */
export interface Undo {
  ids: string[];
  /** The title, when it was one download. */
  title: string | null;
}

/** Where the row can ask before cancelling (JobCard.svelte). */
const ASKS_BEFORE_CANCEL: ReadonlySet<JobStatus> = new Set(["running", "paused"]);

/** Cancelling deletes what's downloaded so far: worth asking first when there is some.
 *  A paused download may have kept files from an earlier session, so it always asks,
 *  but one holding a finished download not moved into its folder yet: cancelling
 *  keeps that, to save again. */
function cancelNeedsConfirm(view: JobView): boolean {
  if (view.keptDownload) return false;
  if (view.job.status === "paused") return true;
  return view.job.status === "running" && (view.progress?.downloadedBytes ?? 0) > 0;
}

class JobStore {
  /** Queued, running and paused downloads, in the order they run. */
  active = $state<JobView[]>([]);
  /** The queue is longer than what's listed (it's listed up to 500). */
  activeMore = $state(false);
  /** Completed, failed and cancelled downloads, most recently finished first. */
  finished = $state<JobView[]>([]);
  /** Older finished downloads aren't loaded yet. */
  hasMore = $state(false);
  /** Everything listed, queue first. */
  items = $derived([...this.active, ...this.finished]);
  counts = $state<StatusCounts>({ ...EMPTY_COUNTS });
  /** Live recordings under way: from the counts, which cover every job, or the
   *  rows listed, which know a moment sooner. */
  recordingCount = $derived(
    Math.min(this.counts.running, Math.max(this.counts.recording, this.active.filter(isRecording).length)),
  );
  filter = $state<StatusFilter>("all");
  search = $state("");
  loading = $state(false);
  /** The last failed action (pause, remove...), shown above the list. */
  error = $state<SyphraError | null>(null);
  /** A failed action on one row (open, show in folder...), shown in that row. */
  rowErrors = $state<Record<string, SyphraError>>({});
  /** Jobs asked to stop that haven't stopped yet. */
  stopping = $state<Record<string, Stopping>>({});
  /** The download whose row asks "cancel and delete what's downloaded?". */
  confirmCancel = $state<string | null>(null);
  /** The question keeps the focus: from when it's asked until the focus goes
   *  elsewhere, also when its row draws it again (JobCard.svelte). */
  confirmFocus = false;
  undo = $state<Undo | null>(null);
  /** A short message for the status bar ("Link copied"), and its icon: a tick
   *  for something done, or "info" for something that can't be. */
  notice = $state<string | null>(null);
  noticeIcon = $state<"check" | "info">("check");
  /** Read out by screen readers when a download finishes or fails. */
  announcement = $state("");

  /** Each waiting download's place in line (0: starts next), when the whole queue is listed. */
  positions = $derived.by(() => {
    const places = new Map<string, number>();
    if (this.search.trim()) return places;
    let next = 0;
    for (const view of this.active) {
      if (view.job.status === "queued") places.set(view.job.id, next++);
    }
    return places;
  });

  #loadSeq = 0;
  /** Updates that arrive while a list query is in flight, merged into its result. */
  #pending: Map<string, JobView | null> | null = null;
  /** The last status seen of each job, to tell when one has just finished. */
  #statuses = new Map<string, JobStatus>();
  #countsTimer: ReturnType<typeof setTimeout> | undefined;
  /** Jobs seen recording, so the counts are asked for again once when one starts. */
  #recording = new Set<string>();
  #undoTimer: ReturnType<typeof setTimeout> | undefined;
  #noticeTimer: ReturnType<typeof setTimeout> | undefined;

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
    if ((this.filter === "all" || this.filter === "active") && !this.search) return;
    this.filter = "all";
    this.search = "";
    void this.load();
  }

  /** List the downloads of one link (search for it), to point one out. */
  async showLink(url: string): Promise<void> {
    this.filter = "all";
    this.search = url;
    await this.load();
  }

  find(id: string): JobView | undefined {
    return this.active.find((v) => v.job.id === id) ?? this.finished.find((v) => v.job.id === id);
  }

  async load(): Promise<void> {
    const seq = ++this.#loadSeq;
    this.loading = true;
    this.#pending = new Map();
    const search = this.search.trim() || null;
    const filter = this.filter;
    const finishedFilter: StatusFilter | null = filter === "all" ? "finished" : filter === "active" ? null : filter;
    try {
      const [queue, done] = await Promise.all([
        filter === "all" || filter === "active"
          ? api.listJobs({ search, filter: "active", limit: 0, before: null })
          : null,
        finishedFilter ? api.listJobs({ search, filter: finishedFilter, limit: PAGE_SIZE, before: null }) : null,
      ]);
      if (seq !== this.#loadSeq) return;
      this.active = queue?.jobs ?? [];
      this.activeMore = queue?.hasMore ?? false;
      this.finished = done?.jobs ?? [];
      this.hasMore = done?.hasMore ?? false;
      const counts = (queue ?? done)?.counts;
      if (counts) this.counts = counts;
      for (const view of this.items) this.#statuses.set(view.job.id, view.job.status);
      const pending = this.#pending;
      this.#pending = null;
      for (const [id, view] of pending ?? []) {
        if (view) this.place(view);
        else this.drop(new Set([id]));
      }
    } catch (error) {
      if (seq === this.#loadSeq) this.error = toSyphraError(error);
    } finally {
      if (seq === this.#loadSeq) {
        this.loading = false;
        this.#pending = null;
      }
    }
  }

  /** The next page of finished downloads. */
  async loadMore(): Promise<void> {
    const last = this.finished.at(-1);
    const filter: StatusFilter = this.filter === "all" ? "finished" : this.filter;
    if (!last || !this.hasMore || this.loading || filter === "active") return;
    this.loading = true;
    try {
      const page = await api.listJobs({
        search: this.search.trim() || null,
        filter,
        limit: PAGE_SIZE,
        before: endedAt(last.job),
      });
      const known = new Set(this.finished.map((v) => v.job.id));
      this.finished.push(...page.jobs.filter((v) => !known.has(v.job.id)));
      this.hasMore = page.hasMore;
    } catch (error) {
      this.error = toSyphraError(error);
    } finally {
      this.loading = false;
    }
  }

  private apply(update: JobUpdate): void {
    switch (update.type) {
      case "progress": {
        const { id, progress } = update.data;
        // A recording that has started: the counts know it, whatever list shows,
        // and so do screen readers.
        if (progress.recordedSecs != null && !this.#recording.has(id)) {
          this.#recording.add(id);
          this.scheduleCounts();
          const title = this.active.find((v) => v.job.id === id)?.job.title;
          this.say(title ? `Now recording: ${title}` : "A recording has started");
        }
        const item = this.active.find((v) => v.job.id === id);
        if (item && item.job.status === "running") item.progress = progress;
        break;
      }
      case "upsert": {
        const view = update.data;
        this.#pending?.set(view.job.id, view);
        if (view.job.status !== "running") {
          if (view.job.id in this.stopping) delete this.stopping[view.job.id];
          this.#recording.delete(view.job.id);
        }
        // The question shows on running and paused rows only: one that finished,
        // or went back to waiting, has no question left to answer. Nor has one
        // paused while being moved into its folder: a cancel keeps its file now.
        if (this.confirmCancel === view.job.id && (!ASKS_BEFORE_CANCEL.has(view.job.status) || view.keptDownload)) {
          this.confirmCancel = null;
        }
        this.announce(view);
        this.place(view);
        this.scheduleCounts();
        break;
      }
      case "removed": {
        const gone = new Set(update.data);
        for (const id of gone) {
          this.#pending?.set(id, null);
          this.#statuses.delete(id);
          this.#recording.delete(id);
        }
        this.drop(gone);
        this.scheduleCounts();
        break;
      }
    }
  }

  /** Put a job where it belongs in the lists shown, or take it out of them. */
  private place(view: JobView): void {
    const id = view.job.id;
    const current = this.find(id);
    if (current && view.job.updatedAt < current.job.updatedAt) return; // stale
    const active = isActive(view.job);
    const list = active ? this.active : this.finished;
    const order = active ? queueOrder : finishedOrder;
    const visible = matchesFilter(view.job, this.filter, this.search);
    // Still in the same place: replaced where it is.
    const index = list.findIndex((v) => v.job.id === id);
    if (visible && index >= 0) {
      const before = list[index - 1];
      const after = list[index + 1];
      if ((!before || order(before, view) < 0) && (!after || order(view, after) < 0)) {
        list[index] = view;
        return;
      }
    }
    if (current) this.drop(new Set([id]));
    if (!visible) return;
    // Read again: dropping replaces the lists.
    const target = active ? this.active : this.finished;
    const at = target.findIndex((v) => order(view, v) < 0);
    if (at >= 0) target.splice(at, 0, view);
    // After everything listed: it belongs to a part not loaded yet, if there is one.
    else if (!(active ? this.activeMore : this.hasMore)) target.push(view);
  }

  private drop(ids: Set<string>): void {
    if (this.active.some((v) => ids.has(v.job.id))) this.active = this.active.filter((v) => !ids.has(v.job.id));
    if (this.finished.some((v) => ids.has(v.job.id))) {
      this.finished = this.finished.filter((v) => !ids.has(v.job.id));
    }
  }

  private announce(view: JobView): void {
    const { id, status, title } = view.job;
    const before = this.#statuses.get(id);
    this.#statuses.set(id, status);
    if (before !== "running") return;
    const live = isLiveJob(view.job);
    if (status === "completed") {
      this.say(`${live ? "Recording saved" : "Download finished"}: ${title}`);
      // It took up space: the free space shown is out of date.
      void disk.refresh(true);
    } else if (view.keptDownload) {
      this.say(`${live ? "Recorded" : "Downloaded"}, but not moved into its folder: ${title}`);
    } else if (status === "failed") this.say(`${live ? "Recording" : "Download"} failed: ${title}`);
  }

  /** Read `text` out to screen readers. */
  say(text: string): void {
    // Emptied first, so the same words are read out again.
    this.announcement = "";
    setTimeout(() => (this.announcement = text), 60);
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

  /** An action on one row: its error shows in that row. */
  private async runOn(view: JobView, action: () => Promise<unknown>): Promise<boolean> {
    const id = view.job.id;
    delete this.rowErrors[id];
    try {
      await action();
      return true;
    } catch (error) {
      this.rowErrors[id] = toSyphraError(error);
      return false;
    }
  }

  showNotice(text: string, icon: "check" | "info" = "check"): void {
    this.notice = text;
    this.noticeIcon = icon;
    clearTimeout(this.#noticeTimer);
    this.#noticeTimer = setTimeout(() => (this.notice = null), NOTICE_MS);
  }

  /** Resolves with the new jobs' ids, or null if they couldn't be added. */
  async enqueue(requests: DownloadRequest[]): Promise<string[] | null> {
    let ids: string[] | null = null;
    await this.run(async () => {
      ids = await api.enqueueDownloads(requests);
      this.revealNew();
    });
    if (ids) {
      const n = requests.length;
      this.say(n === 1 ? `Added to the queue: ${requests[0].title}` : `${n} downloads added to the queue`);
    }
    return ids;
  }

  async pause(view: JobView): Promise<void> {
    const id = view.job.id;
    if (isRecording(view)) {
      this.showNotice("A live recording can't pause. Stop it to save what it has.", "info");
      return;
    }
    if (view.job.status === "running") this.stopping[id] = "pause";
    if (!(await this.run(() => api.pauseJob(id)))) delete this.stopping[id];
  }

  /** End a live recording and save it (yt-dlp makes the file as it would at the
   *  stream's end). */
  async stopRecording(view: JobView): Promise<void> {
    const id = view.job.id;
    this.stopping[id] = "finish";
    if (!(await this.run(() => api.stopRecording(id)))) delete this.stopping[id];
  }

  resume(view: JobView): Promise<boolean> {
    return this.run(() => api.resumeJob(view.job.id));
  }

  /** Cancel, or first ask in the row when something has been downloaded already. */
  requestCancel(view: JobView): void {
    if (cancelNeedsConfirm(view)) {
      this.confirmCancel = view.job.id;
      this.confirmFocus = true;
    } else {
      void this.cancel(view);
    }
  }

  async cancel(view: JobView): Promise<void> {
    const id = view.job.id;
    if (this.confirmCancel === id) this.confirmCancel = null;
    if (view.job.status === "running") this.stopping[id] = "cancel";
    if (!(await this.run(() => api.cancelJob(id)))) delete this.stopping[id];
  }

  retry(view: JobView): Promise<boolean> {
    return this.run(() => api.retryJob(view.job.id));
  }

  retryFailed(): Promise<boolean> {
    return this.run(() => api.retryFailed());
  }

  moveToFront(view: JobView): Promise<boolean> {
    return this.run(() => api.moveJobToFront(view.job.id));
  }

  remove(view: JobView): Promise<boolean> {
    return this.run(async () => {
      const ids = await api.removeJobs([view.job.id]);
      this.offerUndo({ ids, title: view.job.title });
    });
  }

  clearFinished(): Promise<boolean> {
    return this.run(async () => {
      const ids = await api.clearFinished();
      this.offerUndo({ ids, title: null });
    });
  }

  private offerUndo(undo: Undo): void {
    clearTimeout(this.#undoTimer);
    if (!undo.ids.length) return;
    this.undo = undo;
    this.#undoTimer = setTimeout(() => (this.undo = null), UNDO_MS);
  }

  async undoRemove(): Promise<void> {
    const undo = this.undo;
    if (!undo) return;
    clearTimeout(this.#undoTimer);
    this.undo = null;
    await this.run(() => api.undoRemove(undo.ids));
  }

  open(view: JobView): Promise<boolean> {
    return this.runOn(view, () => api.openJobFile(view.job.id));
  }

  reveal(view: JobView): Promise<boolean> {
    const path = view.job.filePath;
    return path ? this.runOn(view, () => api.revealPath(path)) : Promise.resolve(false);
  }

  /** Where Syphra keeps a download it couldn't move into its folder. */
  revealKept(view: JobView): Promise<boolean> {
    return this.runOn(view, () => api.revealKeptDownload(view.job.id));
  }

  /** A finished download's file is being dragged out of the window: the window
   *  then ignores it if it's dropped back in (DropZone.svelte). */
  draggingOut = $state(false);

  async dragOut(view: JobView): Promise<void> {
    if (this.draggingOut) return;
    this.draggingOut = true;
    try {
      await this.runOn(view, () => api.dragJobFile(view.job.id));
    } finally {
      this.draggingOut = false;
    }
  }

  async copyLink(view: JobView): Promise<void> {
    if (await this.runOn(view, () => api.copyJobLink(view.job.id))) this.showNotice("Link copied");
  }

  openPage(view: JobView): Promise<boolean> {
    return this.runOn(view, () => api.openJobPage(view.job.id));
  }

  /** Pause everything but live recordings, which go on (Rust leaves them be). */
  pauseAll(): Promise<boolean> {
    for (const view of this.active) {
      if (view.job.status === "running" && !isRecording(view)) this.stopping[view.job.id] = "pause";
    }
    return this.run(() => api.pauseAll());
  }

  resumeAll(): Promise<boolean> {
    return this.run(() => api.resumeAll());
  }
}

export const jobs = new JobStore();
