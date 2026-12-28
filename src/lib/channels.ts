// Channel pictures and badges, fetched once per channel while the app runs.
// Cosmetic: a failure just means no picture.
import { api } from "./api";
import type { ChannelDetails } from "./bindings/ChannelDetails";
import type { VideoInfo } from "./bindings/VideoInfo";
import { tools } from "./tools.svelte";

const cache = new Map<string, Promise<ChannelDetails | null>>();

/** Only YouTube channel pages are looked up (Rust refuses anything else too). */
function channelPage(video: VideoInfo): string | null {
  const link = video.channelUrl;
  if (!link || !video.extractor.startsWith("Youtube")) return null;
  try {
    const u = new URL(link);
    const ok = u.protocol === "https:" && /(^|\.)youtube\.com$/.test(u.hostname);
    return ok && (u.pathname.startsWith("/channel/UC") || u.pathname.startsWith("/@")) ? u.href : null;
  } catch {
    return null;
  }
}

export function channelDetails(video: VideoInfo): Promise<ChannelDetails | null> {
  const page = channelPage(video);
  if (!page) return Promise.resolve(null);
  let pending = cache.get(page);
  if (!pending) {
    pending = tools.lookingUp(() => api.fetchChannel(page)).catch(() => {
      cache.delete(page); // try again next time
      return null;
    });
    cache.set(page, pending);
  }
  return pending;
}
