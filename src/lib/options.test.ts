import { describe, expect, test } from "vitest";
import type { DownloadOptions } from "./bindings/DownloadOptions";
import { dubbedVideo } from "../test/fake-backend";
import {
  audioTracksFor,
  expectedPick,
  extrasTags,
  ffmpegCanUseProxy,
  fileNumberWidth,
  formatSummary,
  isYouTubeLink,
  trimShare,
  trimText,
} from "./options";

const plain: DownloadOptions = {
  preset: "compatible",
  maxHeight: null,
  videoCodec: null,
  audioLanguage: null,
  audioTracks: [],
  trim: null,
  subtitleLangs: [],
  autoSubtitles: false,
  embedMetadata: true,
  embedThumbnail: true,
  splitChapters: false,
  sponsorBlock: "off",
  subtitleFiles: false,
  thumbnailFile: false,
};

describe("time ranges", () => {
  test("keep their share of the file", () => {
    expect(trimShare(null, 100)).toBe(1);
    expect(trimShare({ start: 10, end: 35, precise: false }, 100)).toBe(0.25);
    expect(trimShare({ start: 0, end: 500, precise: false }, 100)).toBe(1);
    expect(trimShare({ start: 0, end: 50, precise: false }, null)).toBe(1);
  });

  test("read as a span", () => {
    expect(trimText({ start: 60, end: 150.5, precise: true })).toBe("1:00–2:30.5");
  });
});

test("file numbers get two to five digits", () => {
  expect(fileNumberWidth(7)).toBe(2);
  expect(fileNumberWidth(120)).toBe(3);
  expect(fileNumberWidth(123_456)).toBe(5);
});

test("clips need no proxy or an http:// one, as in Rust", () => {
  for (const proxy of [null, undefined, "", "  ", "http://10.0.0.1:8080", " http://u:p@proxy:3128 "]) {
    expect(ffmpegCanUseProxy(proxy), String(proxy)).toBe(true);
  }
  for (const proxy of ["https://p.example", "socks5://127.0.0.1:9050", "socks4a://h:1080", "HTTP://h:1"]) {
    expect(ffmpegCanUseProxy(proxy), proxy).toBe(false);
  }
});

test("only YouTube links count for SponsorBlock", () => {
  expect(isYouTubeLink("https://www.youtube.com/watch?v=x")).toBe(true);
  expect(isYouTubeLink("https://youtu.be/x")).toBe(true);
  expect(isYouTubeLink("https://notyoutube.com/x")).toBe(false);
  expect(isYouTubeLink("not a link")).toBe(false);
});

test("extras that change the file, but none for a clip", () => {
  const yt = "https://www.youtube.com/watch?v=x";
  expect(extrasTags({ ...plain, splitChapters: true, sponsorBlock: "remove" }, yt)).toEqual([
    "By chapter",
    "Sponsors removed",
  ]);
  expect(extrasTags({ ...plain, sponsorBlock: "mark" }, "https://example.org/v")).toEqual([]);
  const clip = { ...plain, splitChapters: true, trim: { start: 1, end: 2, precise: false } };
  expect(extrasTags(clip, yt)).toEqual([]);
});

describe("audio languages", () => {
  const dubbed = dubbedVideo("https://www.youtube.com/watch?v=d");
  const all = { ...plain, audioLanguage: "th", audioTracks: ["th", "en-US", "ja"] };

  test("are checked against the video's own", () => {
    expect(audioTracksFor({ ...plain, audioLanguage: "th" }, dubbed)).toEqual(["th"]);
    // Its original is its default track, and a language it lacks falls back to it.
    expect(audioTracksFor({ ...plain, audioLanguage: "en-US" }, dubbed)).toEqual([]);
    expect(audioTracksFor({ ...plain, audioLanguage: "ko" }, dubbed)).toEqual([]);
    // Every language in one file, for video only; all of them must be there.
    expect(audioTracksFor(all, dubbed)).toEqual(["th", "en-US", "ja"]);
    expect(audioTracksFor({ ...all, preset: "mp3" }, dubbed)).toEqual(["th"]);
    expect(audioTracksFor({ ...all, audioTracks: ["th", "ko"] }, dubbed)).toEqual(["th"]);
    // A live stream keeps its own sound, and nothing is known without the video.
    expect(audioTracksFor(all, { ...dubbed, liveStatus: "is_live" })).toEqual([]);
    expect(audioTracksFor(all, null)).toEqual([]);
  });

  test("come with the best video-only format", () => {
    expect(expectedPick(dubbed, { ...plain, audioLanguage: "th" })).toMatchObject({
      height: 1080,
      bytes: 100_000_000 + 8_000_000,
      ext: "mp4",
      tracks: 1,
      audio: { codec: "aac", language: "th" },
    });
    expect(expectedPick(dubbed, { ...all, preset: "best" })).toMatchObject({
      height: 2160,
      bytes: 400_000_000 + 8_500_000 + 11_000_000 + 9_500_000,
      ext: "mkv",
      tracks: 3,
      audio: { language: "th" },
    });
    expect(expectedPick(dubbed, { ...plain, preset: "audioOriginal", audioLanguage: "ja" })).toMatchObject({
      bytes: 9_000_000,
      ext: "m4a",
      audio: { language: "ja" },
    });
    // The original is Rust's own pick.
    expect(expectedPick(dubbed, plain)).toMatchObject({ bytes: 110_000_000, tracks: 1, audio: { language: "en-US" } });
    // Without video-only formats, yt-dlp falls back to its default choice.
    const muxed = { ...dubbed, picks: dubbed.picks.map((p) => ({ ...p, videoOnly: null })) };
    expect(expectedPick(muxed, { ...plain, audioLanguage: "th" })).toMatchObject({ bytes: 110_000_000, tracks: 1 });
  });

  test("are named in the summary", () => {
    expect(formatSummary({ ...plain, audioLanguage: "th" }, dubbed)).toMatch(/^MP4 · 1080p · Thai audio · ~/);
    expect(formatSummary({ ...all, preset: "best" }, dubbed)).toMatch(/^Best quality · 4K · 3 audio languages · ~/);
    expect(formatSummary({ ...plain, audioLanguage: "en-US" }, dubbed)).not.toMatch(/audio/);
  });
});
