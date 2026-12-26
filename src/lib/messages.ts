// User-facing text. Rust sends codes and English diagnostics; wording lives here.
import type { Browser } from "./bindings/Browser";
import type { CookieMode } from "./bindings/CookieMode";
import type { ErrorCode } from "./bindings/ErrorCode";
import type { Preset } from "./bindings/Preset";
import type { Stage } from "./bindings/Stage";
import type { StatusFilter } from "./bindings/StatusFilter";
import type { Tool } from "./bindings/Tool";

const COOKIE_HINT = "Turn on cookies from a browser you're signed in to in Settings › Network & cookies.";

/** Errors where signing in (cookies) is what helps. */
export const COOKIE_ERRORS: readonly ErrorCode[] = ["loginRequired", "ageRestricted", "membersOnly", "botCheck"];

/** What an error code means for the person: a title, and what to try. */
export function errorInfo(code: ErrorCode): { title: string; hint?: string } {
  return errorText[code] ?? errorText.unknown;
}

export const errorText: Record<ErrorCode, { title: string; hint?: string }> = {
  invalidUrl: {
    title: "That link isn't valid",
    hint: "Check that the whole link was pasted and that it's a single web link (http or https).",
  },
  invalidOptions: {
    title: "Some options aren't valid",
    hint: "Check the time range, resolution, language codes or proxy address.",
  },
  unsupportedUrl: {
    title: "This link isn't supported",
    hint: "Try the link of the video page itself, or update yt-dlp.",
  },
  dependencyMissing: {
    title: "yt-dlp wasn't found",
    hint: "Install it from the notice at the top, or in Settings › Tools.",
  },
  ffmpegMissing: {
    title: "FFmpeg wasn't found",
    hint: "It's needed to merge video with audio, convert files and embed info. Install it in Settings › Tools.",
  },
  unavailable: {
    title: "This video isn't available",
    hint: "It may have been removed or made private, or the link is wrong.",
  },
  ageRestricted: { title: "This video is age-restricted and needs a signed-in account", hint: COOKIE_HINT },
  membersOnly: {
    title: "This video is for channel members only",
    hint: "It needs cookies from a member's account. Set them up in Settings › Network & cookies.",
  },
  loginRequired: { title: "You need to sign in first", hint: COOKIE_HINT },
  geoBlocked: { title: "This video isn't available in your country" },
  botCheck: {
    title: "The site wants to confirm you're not a bot",
    hint: "Wait a few minutes and try again. If it keeps happening, turn on browser cookies in Settings › Network & cookies.",
  },
  cookiesUnavailable: {
    title: "Couldn't read the browser's cookies",
    hint: "Close the browser and try again, or switch to Firefox or a cookies.txt file. Recent Chrome and Edge on Windows encrypt cookies in a way yt-dlp can't read.",
  },
  proxy: {
    title: "Couldn't connect through the proxy",
    hint: "Check the proxy address in Settings › Network & cookies, or remove it if you don't use one.",
  },
  liveNotSupported: { title: "Live streams and premieres that haven't started aren't supported yet" },
  forbidden: {
    title: "The server refused the download (403)",
    hint: "Try again. If it keeps failing, update yt-dlp.",
  },
  formatUnavailable: {
    title: "No file in the chosen format",
    hint: "Try another format or resolution.",
  },
  network: { title: "Couldn't connect to the network", hint: "Check your internet connection and try again." },
  diskFull: { title: "Not enough disk space", hint: "Free up some space or choose another download folder." },
  fileSystem: {
    title: "Couldn't read or write a file",
    hint: "Check that the download folder exists and that you can save files there.",
  },
  storage: {
    title: "Couldn't save the download history",
    hint: "The app's database has a problem. Try restarting Syphra.",
  },
  timeout: { title: "Timed out", hint: "Try again." },
  cancelled: { title: "Cancelled" },
  invalidState: { title: "That can't be done right now", hint: "The download may have changed state already." },
  busy: {
    title: "The tool is in use",
    hint: "Pause the running downloads or wait for them to finish, then try again.",
  },
  checksumMismatch: {
    title: "The downloaded file failed the SHA-256 check",
    hint: "Syphra didn't install it. Try again later.",
  },
  unsupportedPlatform: {
    title: "No build for this system",
    hint: "Install it with your system's package manager, then check again.",
  },
  unknown: { title: "Something went wrong", hint: "Try again or update yt-dlp. The details are below." },
};

export const stageText: Record<Stage, string> = {
  queued: "Queued",
  preparing: "Preparing",
  downloadingVideo: "Downloading video",
  downloadingAudio: "Downloading audio",
  downloading: "Downloading",
  processing: "Processing",
  finalizing: "Moving to folder",
};

export const filterText: Record<StatusFilter, string> = {
  all: "All",
  active: "Active",
  finished: "Finished",
  completed: "Completed",
  failed: "Failed",
  cancelled: "Cancelled",
};

/** "link" or "links", for a count shown next to it. */
export function plural(count: number, one: string, other = `${one}s`): string {
  return count === 1 ? one : other;
}

/** yt-dlp extractor keys whose display name differs from the key. */
const SITE_NAMES: Record<string, string> = {
  Youtube: "YouTube",
  YoutubeTab: "YouTube",
  YoutubeClip: "YouTube",
  ArchiveOrg: "Internet Archive",
  BiliBili: "Bilibili",
  Soundcloud: "SoundCloud",
  SoundcloudSet: "SoundCloud",
  TikTok: "TikTok",
  Twitter: "X (Twitter)",
  TwitchVod: "Twitch",
  TwitchClips: "Twitch",
  Vimeo: "Vimeo",
  Dailymotion: "Dailymotion",
  PeerTube: "PeerTube",
  Niconico: "Niconico",
  Reddit: "Reddit",
  Facebook: "Facebook",
  Instagram: "Instagram",
};

/** "Youtube" → "YouTube"; a direct file link → its host name. */
export function siteName(extractor: string, pageUrl: string): string {
  if (extractor === "Generic" || extractor === "") {
    try {
      return new URL(pageUrl).hostname.replace(/^www\./, "");
    } catch {
      return "Direct link";
    }
  }
  return SITE_NAMES[extractor] ?? extractor;
}

// Codec families as Rust names them (see estimate.rs `codec_family`).
const CODEC_NAMES: Record<string, string> = {
  av1: "AV1",
  vp9: "VP9",
  h265: "H.265",
  h264: "H.264",
  vp8: "VP8",
  mpeg4: "MPEG-4",
  theora: "Theora",
  aac: "AAC",
  opus: "Opus",
  vorbis: "Vorbis",
  mp3: "MP3",
  flac: "FLAC",
  alac: "ALAC",
  ac3: "AC-3",
  eac3: "E-AC-3",
  ac4: "AC-4",
  dts: "DTS",
  pcm: "PCM",
};

export function codecName(codec: string): string {
  return CODEC_NAMES[codec] ?? codec.toUpperCase();
}

export function channelsText(channels: number): string {
  if (channels === 1) return "mono";
  if (channels === 2) return "stereo";
  if (channels === 6) return "5.1";
  if (channels === 8) return "7.1";
  return `${channels} channels`;
}

/** "mkv" → "MKV file". */
export function fileTypeText(ext: string): string {
  return `${ext.toUpperCase()} file`;
}

const AVAILABILITY: Record<string, string> = {
  unlisted: "Unlisted",
  private: "Private",
  needs_auth: "Sign-in required",
  subscriber_only: "Members only",
  premium_only: "Premium only",
};

/** Anything but a public video, in words; null for public or unknown. */
export function availabilityText(availability: string | null): string | null {
  return availability ? (AVAILABILITY[availability] ?? null) : null;
}

const LANGUAGES = new Intl.DisplayNames(["en"], { type: "language" });

/** "ja" → "Japanese", "en-US" → "American English"; the code itself when unknown. */
export function languageName(code: string): string {
  try {
    return LANGUAGES.of(code) ?? code;
  } catch {
    return code;
  }
}

/** A link as a short line: host and path, no scheme. */
export function shortLink(link: string): string {
  try {
    const u = new URL(link);
    return `${u.hostname.replace(/^www\./, "")}${u.pathname === "/" ? "" : u.pathname}${u.search}`;
  } catch {
    return link;
  }
}

/** yt-dlp postprocessor names → what they do. */
export function postprocessorText(name: string | null): string | null {
  if (!name) return null;
  if (name === "Merger") return "Merging video and audio";
  if (name === "ExtractAudio") return "Converting audio";
  if (name === "MoveFiles") return "Moving files";
  if (name === "FFmpegMetadata" || name === "Metadata") return "Embedding video info";
  if (name === "EmbedThumbnail") return "Embedding thumbnail";
  if (name === "EmbedSubtitle") return "Embedding subtitles";
  if (name.startsWith("Fixup")) return "Repairing file";
  if (name.startsWith("Embed")) return "Embedding info";
  if (name.includes("Convertor") || name.includes("Converter")) return "Converting file";
  return name;
}

export interface PresetOption {
  id: Preset;
  /** Full name. */
  title: string;
  /** Segment label in the format picker. */
  short: string;
  detail: string;
  audio: boolean;
}

export const presetOptions: PresetOption[] = [
  {
    id: "compatible",
    title: "MP4 video",
    short: "MP4",
    detail: "Plays almost anywhere · H.264 + AAC, up to 1080p",
    audio: false,
  },
  {
    id: "best",
    title: "Best quality video",
    short: "Best quality",
    detail: "MKV file · the highest resolution available, up to 4K or 8K (usually AV1 or VP9)",
    audio: false,
  },
  {
    id: "audioOriginal",
    title: "Original audio",
    short: "Original audio",
    detail: "M4A or Opus · the original audio track, not converted, no quality loss",
    audio: true,
  },
  {
    id: "mp3",
    title: "MP3 audio",
    short: "MP3",
    detail: "Converted to MP3 at the highest VBR quality · plays on any player",
    audio: true,
  },
];

export function presetTitle(id: Preset): string {
  return presetOptions.find((p) => p.id === id)?.title ?? id;
}

/** The format in a queue row: "MP4 · 1080p". */
export const presetTag: Record<Preset, string> = {
  compatible: "MP4",
  best: "Best quality",
  audioOriginal: "Original audio",
  mp3: "MP3",
};

export function isAudioPreset(id: Preset): boolean {
  return presetOptions.find((p) => p.id === id)?.audio ?? false;
}

/** The compatible preset never goes above this (H.264 at higher sizes is rare). */
export const COMPATIBLE_MAX_HEIGHT = 1080;
export const HEIGHT_CHOICES = [4320, 2160, 1440, 1080, 720, 480, 360];

export function heightText(height: number): string {
  if (height >= 4320) return `${height}p (8K)`;
  if (height >= 2160) return `${height}p (4K)`;
  if (height >= 1440) return `${height}p (2K)`;
  if (height >= 1080) return `${height}p (Full HD)`;
  if (height >= 720) return `${height}p (HD)`;
  return `${height}p`;
}

/** 2160 → "4K", 1080 → "1080p". */
export function heightShort(height: number): string {
  if (height >= 4320) return "8K";
  if (height >= 2160) return "4K";
  return `${height}p`;
}

/** Live now, not started yet, or just ended and still processing: nothing to download yet. */
export function isLiveStatus(status: string | null | undefined): boolean {
  return status === "is_live" || status === "is_upcoming" || status === "post_live";
}

export const toolText: Record<Tool, { name: string; role: string }> = {
  ytDlp: { name: "yt-dlp", role: "The downloader itself" },
  ffmpeg: { name: "FFmpeg", role: "Merges video and audio, converts files and embeds info" },
  deno: { name: "Deno", role: "Lets yt-dlp solve YouTube's player challenges (recommended)" },
};

export const cookieModeText: Record<CookieMode, { title: string; detail: string }> = {
  off: { title: "Don't use cookies", detail: "The default. Right for ordinary public videos." },
  whenNeeded: {
    title: "Only when needed",
    detail:
      "Tries without cookies first, and uses them only when the site asks you to sign in (age limits, members-only videos or bot checks).",
  },
  always: { title: "Always", detail: "Sends cookies every time details are fetched or a file is downloaded." },
};

export const browserText: Record<Browser, string> = {
  firefox: "Firefox",
  chrome: "Google Chrome",
  edge: "Microsoft Edge",
  brave: "Brave",
  chromium: "Chromium",
  opera: "Opera",
  vivaldi: "Vivaldi",
  safari: "Safari",
  whale: "Naver Whale",
};
