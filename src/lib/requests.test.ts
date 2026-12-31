import { expect, test } from "vitest";
import type { FetchResponse } from "./bindings/FetchResponse";
import type { PlaylistEntry } from "./bindings/PlaylistEntry";
import type { TrimRange } from "./bindings/TrimRange";
import type { VideoInfo } from "./bindings/VideoInfo";
import { dubbedVideo, options, video } from "../test/fake-backend";
import { PER_VIDEO, downloadRequests, videoRequest } from "./requests";

const DEST = "D:\\Videos";
const clip: TrimRange = { start: 60, end: 120, precise: false };
const chapters = [
  { start: 0, end: 60, title: "One" },
  { start: 60, end: 464, title: "Two" },
];
const none = new Set<number>();

function fetched(data: VideoInfo, usedCookies = false): FetchResponse {
  return { probeId: "probe-1", usedCookies, result: { kind: "video", data } };
}

function entry(index: number, changes: Partial<PlaylistEntry> = {}): PlaylistEntry {
  return {
    index,
    id: `e${index}`,
    title: `Episode ${index}`,
    url: `https://example.org/watch/e${index}`,
    playlistItem: index,
    duration: 600,
    thumbnail: null,
    channel: null,
    available: true,
    ...changes,
  };
}

/** A playlist of 120 videos, of which four were listed. */
function playlist(title: string | null): FetchResponse {
  const entries = [entry(1), entry(2), entry(3, { available: false }), entry(4)];
  const data = { id: "PL1", title, channel: null, count: 120, webpageUrl: null, entries, truncated: false };
  return { probeId: "probe-1", usedCookies: false, result: { kind: "playlist", data } };
}

test("a video keeps its time range, and is split only by chapters it has", () => {
  const info = fetched(video("https://example.org/v", { chapters }), true);
  const [request] = downloadRequests(info, options({ trim: clip, splitChapters: true }), none, DEST, false);
  expect(request).toMatchObject({
    url: "https://example.org/v",
    playlistItem: null,
    probeId: "probe-1",
    destDir: DEST,
    useCookies: true,
    options: { trim: clip, splitChapters: true },
  });
  expect(request.subfolder).toBeUndefined();

  // One chapter: nothing to split by.
  const short = fetched(video("https://example.org/w", { chapters: chapters.slice(0, 1) }));
  const [whole] = downloadRequests(short, options({ splitChapters: true }), none, DEST, false);
  expect(whole.options.splitChapters).toBe(false);
});

test("a live stream is recorded whole", () => {
  const due = 1_800_000_000_000;
  const stream = fetched(video("https://example.org/live", { liveStatus: "is_upcoming", startsAt: due, chapters }));
  const [request] = downloadRequests(stream, options({ trim: clip, splitChapters: true }), none, DEST, false);
  expect(request.options).toMatchObject({ trim: null, splitChapters: false, live: { startsAt: due } });
});

test("a playlist queues each chosen video whole, numbered in its own folder", () => {
  const chosen = new Set([2, 3, 4]);
  const chosenOptions = options({ trim: clip, splitChapters: true });
  const requests = downloadRequests(playlist("Season 1"), chosenOptions, chosen, DEST, true);
  // Not the one left out, nor the one that can't be downloaded.
  expect(requests.map((r) => r.title)).toEqual(["Episode 2", "Episode 4"]);
  expect(requests[0]).toMatchObject({
    url: "https://example.org/watch/e2",
    playlistItem: 2,
    probeId: null,
    subfolder: "Season 1",
    // Three digits for a playlist of a hundred or more.
    options: { trim: null, splitChapters: false, number: { value: 2, width: 3 } },
  });

  // In the chosen folder itself: neither a folder of its own nor numbers.
  const [loose] = downloadRequests(playlist("Season 1"), options(), chosen, DEST, false);
  expect(loose.subfolder).toBeUndefined();
  expect(loose.options.number).toBeUndefined();

  // A playlist without a title gets a folder named for its id.
  expect(downloadRequests(playlist(null), options(), chosen, DEST, true)[0].subfolder).toBe("PL1");
});

test("each link of a list is downloaded whole", () => {
  const data = video("https://example.org/v", { chapters });
  // What the list does with the options chosen in the link column.
  const listOptions = { ...options({ trim: clip, splitChapters: true }), ...PER_VIDEO };
  const request = videoRequest(fetched(data), data, listOptions, DEST);
  expect(request).toMatchObject({ url: "https://example.org/v", playlistItem: null, probeId: "probe-1" });
  expect(request.options).toMatchObject({ trim: null, splitChapters: false });
});

test("a video's audio is checked against its languages, a playlist's videos' isn't", () => {
  const data = dubbedVideo("https://www.youtube.com/watch?v=d");
  const thai = videoRequest(fetched(data), data, options({ audioLanguage: "th" }), DEST);
  expect(thai.options).toMatchObject({ audioLanguage: "th", audioTracks: ["th"] });
  // Its original, or a language it lacks: its default track, no language to go by.
  for (const code of ["en-US", "ko"]) {
    const request = videoRequest(fetched(data), data, options({ audioLanguage: code }), DEST);
    expect(request.options).toMatchObject({ audioLanguage: null, audioTracks: [] });
  }
  const all = options({ preset: "best", audioTracks: ["th", "en-US", "ja"] });
  expect(videoRequest(fetched(data), data, all, DEST).options.audioTracks).toEqual(["th", "en-US", "ja"]);
  // Each video of a playlist takes the language preferred where it has it.
  const [first] = downloadRequests(playlist("Dubbed"), { ...all, audioLanguage: "th" }, new Set([1]), DEST, false);
  expect(first.options).toMatchObject({ audioLanguage: "th", audioTracks: [] });
});
