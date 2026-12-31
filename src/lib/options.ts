// What a download's options come to: the format Rust expects to pick, about how
// big the file will be, and the short descriptions shown for them.
import type { DownloadOptions } from "./bindings/DownloadOptions";
import type { FormatPick } from "./bindings/FormatPick";
import type { Preset } from "./bindings/Preset";
import type { TrimRange } from "./bindings/TrimRange";
import type { VideoCodec } from "./bindings/VideoCodec";
import type { VideoInfo } from "./bindings/VideoInfo";
import { formatBytes, formatClockPrecise } from "./format";
import { audioLanguageName, canRecord, codecName, heightShort, isAudioPreset, presetTag } from "./messages";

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

/** The audio tracks `options` come to for `video`, checked against its languages
 *  (what a request's `audioTracks` are, options.rs): every language chosen for
 *  one file, or the language preferred where the video has it as a dub, else
 *  none: its default track, the original. Audio makes one track, and a live
 *  recording keeps the stream's own sound. */
export function audioTracksFor(options: DownloadOptions, video: VideoInfo | null | undefined): string[] {
  if (!video || canRecord(video.liveStatus)) return [];
  const languages = video.audioLanguages;
  const chosen = options.audioTracks;
  if (!isAudioPreset(options.preset) && chosen.length > 1 && chosen.every((c) => languages.some((l) => l.code === c))) {
    return chosen;
  }
  const preferred = languages.find((l) => l.code === options.audioLanguage);
  return preferred && !preferred.original ? [preferred.code] : [];
}

/** What a download is expected to get: Rust's pick for its format, with the
 *  audio of the languages chosen in place of the default track. */
export interface Expected extends FormatPick {
  /** Audio tracks in the file: one for each language kept. */
  tracks: number;
}

/** What `options` are expected to download of `video`, under the resolution cap
 *  `cap` (theirs unless another is asked about). Audio has no cap. A language
 *  chosen takes the best video-only format and its own track (preset.rs), or
 *  the default pick where the video has no video-only format. */
export function expectedPick(
  video: VideoInfo | null | undefined,
  options: DownloadOptions,
  cap: number | null = options.maxHeight,
): Expected | null {
  const audio = isAudioPreset(options.preset);
  const pick = pickFor(video, options.preset, audio ? null : cap, options.videoCodec);
  if (!pick) return null;
  const plain = { ...pick, tracks: 1 };
  const codes = audioTracksFor(options, video);
  const tracks = codes.flatMap((code) => {
    const language = video?.audioLanguages.find((l) => l.code === code);
    const track = language?.tracks.find((t) => t.preset === options.preset);
    return track ? [track] : [];
  });
  if (!codes.length || tracks.length !== codes.length) return plain;
  const [first] = tracks;
  if (audio) return { ...plain, bytes: first.bytes, audio: first.audio, ext: first.ext ?? pick.ext };
  const only = pick.videoOnly;
  if (!only) return plain;
  const sizes = [only.bytes, ...tracks.map((t) => t.bytes)];
  return {
    ...pick,
    height: only.height,
    video: only.video,
    audio: first.audio,
    bytes: sizes.includes(null) ? null : sizes.reduce<number>((sum, b) => sum + (b ?? 0), 0),
    ext: options.preset === "compatible" ? "mp4" : "mkv",
    tracks: tracks.length,
  };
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
  const tracks = audioTracksFor(options, video);
  if (tracks.length > 1) parts.push(`${tracks.length} audio languages`);
  else if (tracks.length) parts.push(`${audioLanguageName(tracks[0])} audio`);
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
