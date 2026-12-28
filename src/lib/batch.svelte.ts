// Several links pasted or dropped at once: each is checked, then queued.
//
// Links are probed one after another (not all at once, which sites rate-limit),
// and each video is queued as soon as it is known, so downloads start early.
import { api, toSyphraError } from "./api";
import type { DownloadOptions } from "./bindings/DownloadOptions";
import type { SyphraError } from "./bindings/SyphraError";
import { jobs } from "./jobs.svelte";
import { isLiveStatus, plural } from "./messages";
import { tools } from "./tools.svelte";

export type BatchState = "pending" | "fetching" | "queued" | "failed" | "playlist" | "live" | "ended";

export interface BatchItem {
  url: string;
  state: BatchState;
  title: string | null;
  error: SyphraError | null;
}

/** Not tried yet, a stream that had just ended (its video may be ready by now), or
 *  failed for a reason that another try can fix (a network error, not an unsupported site). */
function toQueue(item: BatchItem): boolean {
  return (
    item.state === "pending" ||
    item.state === "ended" ||
    (item.state === "failed" && item.error?.retryable !== false)
  );
}

class BatchStore {
  items = $state<BatchItem[]>([]);
  running = $state(false);
  #stop = false;

  get active(): boolean {
    return this.items.length > 0;
  }

  /** Links still to queue: not tried yet, or failed and worth another try. */
  get remaining(): number {
    return this.items.filter(toQueue).length;
  }

  get queued(): number {
    return this.items.filter((i) => i.state === "queued").length;
  }

  get done(): number {
    return this.items.filter((i) => i.state !== "pending" && i.state !== "fetching").length;
  }

  /** Add links, skipping ones already listed. */
  add(links: string[]): void {
    const known = new Set(this.items.map((i) => i.url));
    for (const url of links) {
      if (known.has(url)) continue;
      known.add(url);
      this.items.push({ url, state: "pending", title: null, error: null });
    }
  }

  remove(url: string): void {
    if (this.running) return;
    this.items = this.items.filter((i) => i.url !== url);
  }

  clear(): void {
    if (this.running) return;
    this.items = [];
  }

  stop(): void {
    this.#stop = true;
  }

  async start(options: DownloadOptions, destDir: string): Promise<void> {
    if (this.running) return;
    this.running = true;
    this.#stop = false;
    let revealed = false;
    const queuedBefore = this.queued;
    try {
      for (const item of this.items) {
        if (this.#stop) break;
        if (!toQueue(item)) continue;
        item.state = "fetching";
        item.error = null;
        try {
          const info = await tools.lookingUp(() => api.fetchInfo(item.url));
          if (info.result.kind === "playlist") {
            item.title = info.result.data.title;
            item.state = "playlist";
            continue;
          }
          const video = info.result.data;
          item.title = video.title;
          if (isLiveStatus(video.liveStatus)) {
            // Just ended: nothing to record, and no video yet until the site has it ready.
            item.state = video.liveStatus === "post_live" ? "ended" : "live";
            continue;
          }
          await api.enqueueDownloads([
            {
              url: video.webpageUrl,
              playlistItem: null,
              title: video.title,
              thumbnail: video.thumbnail,
              probeId: info.probeId,
              // A time range, or splitting by chapter, belongs to one video.
              options: { ...options, trim: null, splitChapters: false },
              destDir,
              useCookies: info.usedCookies,
            },
          ]);
          item.state = "queued";
          if (!revealed) {
            revealed = true;
            jobs.revealNew();
          }
        } catch (error) {
          item.state = "failed";
          item.error = toSyphraError(error);
        }
      }
    } finally {
      this.running = false;
      // One word for the whole list: the rows show each link as it goes.
      const added = this.queued - queuedBefore;
      if (added > 0) jobs.say(`${added} ${plural(added, "link")} added to the queue`);
    }
  }
}

export const batch = new BatchStore();
