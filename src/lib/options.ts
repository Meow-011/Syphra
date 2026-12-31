// What a download's options come to: the format Rust expects to pick, about how
// big the file will be, and the short descriptions shown for them.
import type { DownloadOptions } from "./bindings/DownloadOptions";
import type { FormatPick } from "./bindings/FormatPick";
import type { Preset } from "./bindings/Preset";
import type { TrimRange } from "./bindings/TrimRange";
import type { VideoCodec } from "./bindings/VideoCodec";
import type { VideoInfo } from "./bindings/VideoInfo";
import { formatBytes, formatClockPrecise } from "./format";
import { codecName, heightShort, isAudioPreset, presetTag } from "./messages";

/** The format Rust worked out for a preset, resolution cap (null: the highest)
 *  and, with best quality, the codec preferred (only it has a choice of codec). */
export function pickFor(
  video: VideoInfo | null | undefined,
  preset: Preset,
  cap: number | null,
  codec: VideoCodec | null = null,
): FormatPick | null {
  const wanted = preset === "best" ? codec : null;
  return video?.picks.find((e) => e.preset === preset && e.maxHeight === cap && e.videoCodec === wanted) ?? null;
}

/** What `options` are expected to download of `video`, under the resolution cap
 *  `cap` (theirs unless another is asked about). Audio has no cap. */
export function expectedPick(
  video: VideoInfo | null | undefined,
  options: DownloadOptions,
  cap: number | null = options.maxHeight,
): FormatPick | null {
  return pickFor(video, options.preset, isAudioPreset(options.preset) ? null : cap, options.videoCodec);
}

/** About what share of the file a time range keeps: 1 without one. */
export function trimShare(trim: TrimRange | null, duration: number | null | undefined): number {
  if (!trim || !duration) return 1;
  return Math.min(1, Math.max(0, (trim.end - trim.start) / duration));
}

/** "~245 MB" for `share` of the picked format, or null when its size isn't known. */
export function sizeText(pick: FormatPick | null, share = 1): string | null {
  return pick?.bytes != null ? `~${formatBytes(pick.bytes * share)}` : null;
}

/** "1:00–2:30". */
export function trimText(trim: TrimRange): string {
  return `${formatClockPrecise(trim.start)}–${formatClockPrecise(trim.end)}`;
}

/** About how many bytes the download will take, or null when the site doesn't say. */
export function estimatedBytes(options: DownloadOptions, video: VideoInfo | null): number | null {
  const pick = expectedPick(video, options);
  return pick?.bytes != null ? pick.bytes * trimShare(options.trim, video?.duration) : null;
}

/** A YouTube page: the only site SponsorBlock covers. */
export function isYouTubeLink(url: string): boolean {
  try {
    return /(^|\.)youtube\.com$|^youtu\.be$/.test(new URL(url).hostname);
  } catch {
    return false;
  }
}

/** The extras that change the file itself, for a download's short description:
 *  "By chapter", "Sponsors removed". A clip has neither: their times belong to the
 *  whole video (Rust skips them too, see options.rs). */
export function extrasTags(options: DownloadOptions, url: string): string[] {
  if (options.trim) return [];
  const out: string[] = [];
  if (options.splitChapters) out.push("By chapter");
  if (options.sponsorBlock !== "off" && isYouTubeLink(url)) {
    out.push(options.sponsorBlock === "remove" ? "Sponsors removed" : "Sponsors marked");
  }
  return out;
}

/** What will be downloaded, in a few words: "MP4 · 1080p · ~245 MB". */
export function formatSummary(options: DownloadOptions, video: VideoInfo | null): string {
  const audio = isAudioPreset(options.preset);
  const pick = expectedPick(video, options);
  const parts = [presetTag[options.preset]];
  if (!audio) {
    const height = pick?.height ?? options.maxHeight;
    parts.push(height ? heightShort(height) : "Highest");
  }
  // The codec it comes in: the one chosen, or the next best when the video lacks it.
  if (options.preset === "best" && options.videoCodec) {
    parts.push(codecName(pick?.video?.codec ?? options.videoCodec));
  }
  if (options.trim) parts.push(trimText(options.trim));
  const size = sizeText(pick, trimShare(options.trim, video?.duration));
  if (size) parts.push(size);
  return parts.join(" · ");
}

/** Whether FFmpeg, which cuts clips, can use the proxy (true without one). It
 *  reads only http:// proxies; through any other it would reach the site
 *  directly, so Syphra won't cut clips then (`ffmpeg_can_use_proxy` in Rust). */
export function ffmpegCanUseProxy(proxy: string | null | undefined): boolean {
  const p = proxy?.trim();
  return !p || p.startsWith("http://");
}

/** Shown under the time range, and blocks Download, when the proxy rules clips out. */
export const CLIP_PROXY_ERROR =
  "Clips are cut by FFmpeg, which only works with http:// proxies. Download the whole video, or switch to an http:// proxy in Settings › Network & cookies.";

/** How many digits a playlist's file numbers get, from its last number: "01" or
 *  "001" and so on. At most five, what Rust accepts (MAX_FILE_NUMBER_WIDTH in
 *  options.rs); more and the whole playlist would be refused. */
export function fileNumberWidth(last: number): number {
  return Math.min(5, Math.max(2, String(last).length));
}
