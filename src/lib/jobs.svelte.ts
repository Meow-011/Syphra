// Download list for this session. (Persistent history and a real queue come with
// SQLite in the next step; the Rust side already limits parallel downloads.)
import { api, toSyphraError } from "./api";
import type { CompletedInfo } from "./bindings/CompletedInfo";
import type { JobEvent } from "./bindings/JobEvent";
import type { Preset } from "./bindings/Preset";
import type { ProgressSnapshot } from "./bindings/ProgressSnapshot";
import type { SyphraError } from "./bindings/SyphraError";

export type JobStatus = "active" | "completed" | "failed" | "cancelled";

export interface JobInput {
  url: string;
  probeId: string | null;
  preset: Preset;
  destDir: string;
  title: string;
  thumbnail: string | null;
}

export interface JobItem extends JobInput {
  /** Stable key for the list; survives retries. */
  key: string;
  /** Backend id of the current attempt. */
  jobId: string | null;
  attempt: number;
  status: JobStatus;
  progress: ProgressSnapshot | null;
  completed: CompletedInfo | null;
  error: SyphraError | null;
  cancelling: boolean;
}

class JobList {
  items = $state<JobItem[]>([]);

  get hasFinished(): boolean {
    return this.items.some((job) => job.status !== "active");
  }

  start(input: JobInput): void {
    this.items.unshift({
      ...input,
      key: crypto.randomUUID(),
      jobId: null,
      attempt: 0,
      status: "active",
      progress: null,
      completed: null,
      error: null,
      cancelling: false,
    });
    // Mutate through the reactive proxy, not the object literal above.
    void this.launch(this.items[0]);
  }

  retry(job: JobItem): void {
    if (job.status !== "active") void this.launch(job);
  }

  async cancel(job: JobItem): Promise<void> {
    if (job.status !== "active" || !job.jobId) return;
    job.cancelling = true;
    try {
      await api.cancelDownload(job.jobId);
    } catch {
      job.cancelling = false;
    }
  }

  remove(job: JobItem): void {
    if (job.status !== "active") this.items = this.items.filter((j) => j.key !== job.key);
  }

  clearFinished(): void {
    this.items = this.items.filter((job) => job.status === "active");
  }

  private async launch(job: JobItem): Promise<void> {
    const attempt = ++job.attempt;
    Object.assign(job, {
      jobId: null,
      status: "active",
      progress: null,
      completed: null,
      error: null,
      cancelling: false,
    });
    const onEvent = (event: JobEvent) => {
      if (job.attempt === attempt) this.apply(job, event);
    };
    try {
      const jobId = await api.startDownload(
        { url: job.url, preset: job.preset, destDir: job.destDir, probeId: job.probeId },
        onEvent,
      );
      if (job.attempt === attempt) job.jobId = jobId;
    } catch (error) {
      if (job.attempt === attempt) {
        job.status = "failed";
        job.error = toSyphraError(error);
      }
    }
  }

  private apply(job: JobItem, event: JobEvent): void {
    switch (event.type) {
      case "progress":
        job.progress = event.data;
        break;
      case "completed":
        job.status = "completed";
        job.completed = event.data;
        break;
      case "failed":
        job.status = "failed";
        job.error = event.data;
        break;
      case "cancelled":
        job.status = "cancelled";
        break;
    }
  }
}

export const jobs = new JobList();
