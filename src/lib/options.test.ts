import { describe, expect, test } from "vitest";
import type { DownloadOptions } from "./bindings/DownloadOptions";
import { extrasTags, ffmpegCanUseProxy, fileNumberWidth, isYouTubeLink, trimShare, trimText } from "./options";

const plain: DownloadOptions = {
  preset: "compatible",
  maxHeight: null,
  videoCodec: null,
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
