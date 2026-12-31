// What Download sends Rust to queue: a fetched video, the chosen videos of a
// playlist (compose.svelte.ts), or each link of a list (batch.svelte.ts).
import type { DownloadOptions } from "./bindings/DownloadOptions";
import type { DownloadRequest } from "./bindings/DownloadRequest";
import type { FetchResponse } from "./bindings/FetchResponse";
import type { VideoInfo } from "./bindings/VideoInfo";
import { canRecord } from "./messages";
import { audioTracksFor, fileNumberWidth } from "./options";

/** Choices that belong to one video: each of many is downloaded whole, and the
 *  next video doesn't start with them. Many videos take the audio language
 *  preferred where each has it (Rust's format selection), unchecked. */
export const PER_VIDEO = {
  trim: null,
  splitChapters: false,
  audioTracks: [] as string[],
} satisfies Partial<DownloadOptions>;

/** The request for `video`, fetched as `info`. A live stream is recorded whole,
 *  and only a video with chapters is split by them. */
export function videoRequest(
  info: FetchResponse,
  video: VideoInfo,
  options: DownloadOptions,
  destDir: string,
): DownloadRequest {
  // A live stream has no chapters yet.
  const live = canRecord(video.liveStatus) ? { startsAt: video.startsAt } : null;
  // Split only what has chapters to split by (the box is hidden otherwise).
  const splitChapters = !live && options.splitChapters && video.chapters.length > 1;
  // Only languages the video has, so the queue never names one it lacks. Without
  // one, its default track (also for the language preferred when that's its
  // original, which Rust can't tell): no language to go by.
  const audioTracks = audioTracksFor(options, video);
  const audioLanguage = audioTracks.length ? options.audioLanguage : null;
  return {
    url: video.webpageUrl,
    playlistItem: null,
    title: video.title,
    thumbnail: video.thumbnail,
    probeId: info.probeId,
    options: { ...options, splitChapters, audioTracks, audioLanguage, ...(live ? { trim: null, live } : {}) },
    destDir,
    useCookies: info.usedCookies,
  };
}

/** What to queue: the fetched video, or the chosen videos of a playlist, each
 *  whole. In a playlist's own folder they are numbered in playlist order. */
export function downloadRequests(
  info: FetchResponse,
  options: DownloadOptions,
  chosen: ReadonlySet<number>,
  destDir: string,
  ownFolder: boolean,
): DownloadRequest[] {
  if (info.result.kind === "video") return [videoRequest(info, info.result.data, options, destDir)];
  const playlist = info.result.data;
  // Its own folder, the files numbered in playlist order: "01 - ...", or "001 - ..."
  // for a playlist of a hundred or more.
  const width = fileNumberWidth(Math.max(playlist.count ?? 0, ...playlist.entries.map((e) => e.index)));
  const subfolder = ownFolder ? (playlist.title ?? playlist.id) : null;
  return playlist.entries
    .filter((e) => e.available && chosen.has(e.index))
    .map((e) => ({
      url: e.url,
      playlistItem: e.playlistItem,
      title: e.title,
      thumbnail: e.thumbnail,
      probeId: null,
      options: { ...options, ...PER_VIDEO, ...(ownFolder ? { number: { value: e.index, width } } : {}) },
      ...(subfolder ? { subfolder } : {}),
      destDir,
      useCookies: info.usedCookies,
    }));
}
