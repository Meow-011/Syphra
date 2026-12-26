// Free space for the download folder, so a download that won't fit, or a folder
// whose drive is gone, is pointed out before the download starts.
import { api } from "./api";
import type { FolderSpace } from "./bindings/FolderSpace";
import { settings } from "./settings.svelte";

/** Asked at most this often for the same folder, unless forced. */
const MIN_GAP_MS = 2000;

/** Where a download doesn't fit: the folder's drive, or the drive Syphra puts
 *  downloads together on before moving them into the folder. */
export interface Shortfall {
  where: "folder" | "scratch";
  /** Bytes free there. */
  free: number;
}

class DiskStore {
  /** The last answer, for `path`; null until asked, or when asking failed. */
  space = $state<FolderSpace | null>(null);
  /** The folder `space` is about. */
  path = $state("");
  #askedAt = 0;
  #seq = 0;

  /** Ask again, for the current download folder: when it changes, when the window
   *  comes to the front, when details are fetched or a download finishes. */
  async refresh(force = false): Promise<void> {
    const path = settings.destDir;
    if (!path) {
      this.space = null;
      this.path = "";
      return;
    }
    const now = Date.now();
    if (!force && path === this.path && now - this.#askedAt < MIN_GAP_MS) return;
    this.#askedAt = now;
    const seq = ++this.#seq;
    let space: FolderSpace | null = null;
    try {
      space = await api.folderSpace(path);
    } catch {
      // Only a hint: without it downloads work the same.
    }
    if (seq !== this.#seq) return;
    this.space = space;
    this.path = path;
  }

  /** The answer, if it's about the folder chosen now. */
  get current(): FolderSpace | null {
    return this.path && this.path === settings.destDir ? this.space : null;
  }

  /** The folder can't be used: its drive isn't there (unplugged, a share that's down). */
  get unreachable(): boolean {
    return this.current?.reachable === false;
  }

  /** Where `bytes` more won't fit, or null (also when the size isn't known). */
  shortfall(bytes: number | null): Shortfall | null {
    const space = this.current;
    if (!space || bytes == null) return null;
    if (space.free != null && bytes > space.free) return { where: "folder", free: space.free };
    if (space.scratchFree != null && bytes > space.scratchFree) return { where: "scratch", free: space.scratchFree };
    return null;
  }

  /** Keep the answer fresh for the folder chosen. Called once the settings have loaded. */
  start(): void {
    $effect.root(() => {
      $effect(() => {
        if (settings.destDir !== this.path) void this.refresh(true);
      });
    });
  }
}

export const disk = new DiskStore();
