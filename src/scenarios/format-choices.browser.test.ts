// The whole window, with Rust played by the fake backend (src/test/fake-backend.ts).
import "../app.css";
import { expect, test } from "vitest";
import { page, userEvent } from "vitest/browser";
import { render } from "vitest-browser-svelte";
import App from "../App.svelte";
import type { DownloadRequest } from "../lib/bindings/DownloadRequest";
import type { FormatPick } from "../lib/bindings/FormatPick";
import type { VideoInfo } from "../lib/bindings/VideoInfo";
import type { VideoStream } from "../lib/bindings/VideoStream";
import { FakeBackend, dubbedVideo, job, options, settings, video } from "../test/fake-backend";

const LINK = "https://www.youtube.com/watch?v=dQw4w9WgXcQ";

function stream(codec: string, height: number): VideoStream {
  return { width: (height * 16) / 9, height, fps: 30, codec, dynamicRange: "SDR", bitrate: null };
}

/** What a preset, cap and codec preference would download, as Rust works it out. */
function pick(changes: Partial<FormatPick>): FormatPick {
  return {
    preset: "best",
    maxHeight: null,
    videoCodec: null,
    height: 2160,
    bytes: 400_000_000,
    video: stream("av1", 2160),
    audio: { codec: "opus", bitrate: 130, sampleRate: 48000, channels: 2, language: null },
    ext: "mkv",
    videoOnly: null,
    ...changes,
  };
}

/** A YouTube video in 4K: AV1 and VP9 up to 4K, H.264 up to 1080p. */
function youtube(url: string, changes: Partial<VideoInfo> = {}): VideoInfo {
  return video(url, {
    extractor: "Youtube",
    maxHeight: 2160,
    heights: [2160, 1080],
    picks: [
      pick({}),
      pick({ videoCodec: "av1" }),
      pick({ videoCodec: "vp9", bytes: 500_000_000, video: stream("vp9", 2160) }),
      pick({ videoCodec: "h264", height: 1080, bytes: 120_000_000, video: stream("h264", 1080) }),
    ],
    videoOffers: [
      { height: 2160, fps: 30, codecs: ["av1", "vp9"], hdr: false },
      { height: 1080, fps: 30, codecs: ["av1", "vp9", "h264"], hdr: false },
    ],
    ...changes,
  });
}

async function open(backend: FakeBackend, info: (url: string) => VideoInfo) {
  backend.answers.fetch_info = (args) => ({
    probeId: "probe-1",
    usedCookies: false,
    result: { kind: "video", data: info(String(args.url)) },
  });
  await page.viewport(1360, 860);
  const screen = await render(App);
  await userEvent.fill(screen.getByRole("textbox", { name: "Video or playlist link" }), LINK);
  await userEvent.click(screen.getByRole("button", { name: "Fetch" }));
  return screen;
}

function lastRequest(backend: FakeBackend): DownloadRequest {
  const sent = backend.sent("enqueue_downloads");
  const requests = sent[sent.length - 1].requests as DownloadRequest[];
  return requests[0];
}

test("a codec chosen for best quality is what the estimate and the download go by", async () => {
  const backend = new FakeBackend({ settings: settings({ defaults: options({ preset: "best" }) }) });
  const screen = await open(backend, (url) => youtube(url));
  const spec = screen.getByTitle("What the site lists for this choice. The finished file can differ a little.");
  await expect.element(spec).toMatchTextContent(/AV1/);

  await userEvent.click(screen.getByRole("button", { name: /^More options/ }));
  await expect
    .element(screen.getByText("This video has AV1 up to 4K · VP9 up to 4K · H.264 up to 1080p."))
    .toBeVisible();
  const codecs = screen.getByRole("radiogroup", { name: "Video codec" });
  await userEvent.click(codecs.getByText("H.264", { exact: true }));
  // H.264 tops out at 1080p here: that's what the estimate says it gets.
  await expect.element(spec).toMatchTextContent(/H\.264/);
  await expect.element(screen.getByTitle("What will be downloaded")).toMatchTextContent(/^Best quality · 1080p · H\.264/);
  await userEvent.click(screen.getByRole("button", { name: "Download", exact: true }));
  await expect.poll(() => backend.sent("enqueue_downloads").length).toBe(1);
  expect(lastRequest(backend).options.videoCodec).toBe("h264");

  // MP4 is H.264 whatever is chosen: the choice is set aside, and kept for later.
  await userEvent.click(screen.getByRole("radiogroup", { name: "Format" }).getByText("MP4", { exact: true }));
  await expect.element(codecs.getByRole("radio", { name: "H.264" })).toBeDisabled();
  await expect.element(codecs.getByRole("radio", { name: "H.264" })).toBeChecked();
  await expect.element(screen.getByText("Only for Best quality. MP4 video is always H.264.")).toBeVisible();
  await expect.poll(() => backend.settings.defaults.videoCodec).toBe("h264");
});

test("an audio language chosen is what downloads, named in the queue, and preferred from then on", async () => {
  const backend = new FakeBackend();
  const screen = await open(backend, (url) => dubbedVideo(url));
  const spec = screen.getByTitle("What the site lists for this choice. The finished file can differ a little.");
  const summary = screen.getByTitle("What will be downloaded");
  const audio = screen.getByRole("button", { name: /^Audio/ });
  await expect.element(audio).toHaveTextContent("Original · American English");
  await expect.element(spec).toMatchTextContent(/American English/);

  await userEvent.click(audio);
  await userEvent.click(screen.getByRole("option", { name: "Thai" }));
  await expect.element(spec).toMatchTextContent(/AAC 130 kbit\/s stereo, Thai/);
  // The video-only format and the Thai track: 100 MB + 8 MB.
  await expect.element(summary).toMatchTextContent(/^MP4 · 1080p · Thai audio · ~103 MB$/);
  await userEvent.click(screen.getByRole("button", { name: "Download", exact: true }));
  await expect.poll(() => backend.sent("enqueue_downloads").length).toBe(1);
  expect(lastRequest(backend).options).toMatchObject({ audioLanguage: "th", audioTracks: ["th"] });
  await expect.element(screen.getByText("MP4 · Thai audio", { exact: true })).toBeVisible();
  await expect.poll(() => backend.settings.defaults.audioLanguage).toBe("th");

  // Every language in one file, the one preferred first. Never a default.
  await userEvent.click(audio);
  await userEvent.click(screen.getByRole("option", { name: "All 3 languages" }));
  await expect.element(summary).toMatchTextContent(/^MP4 · 1080p · 3 audio languages · /);
  await userEvent.click(screen.getByRole("button", { name: "Download", exact: true }));
  await expect.poll(() => backend.sent("enqueue_downloads").length).toBe(2);
  expect(lastRequest(backend).options.audioTracks).toEqual(["th", "en-US", "ja"]);
  await expect.element(screen.getByText("MP4 · 3 audio languages", { exact: true })).toBeVisible();
  expect(backend.settings.defaults.audioTracks).toEqual([]);

  // Audio makes one track: the language preferred, without "All".
  await userEvent.click(screen.getByRole("radiogroup", { name: "Format" }).getByText("MP3", { exact: true }));
  await expect.element(audio).toHaveTextContent("Thai");
  await userEvent.click(audio);
  await expect.element(screen.getByRole("option", { name: "All 3 languages" })).not.toBeInTheDocument();
});

test("a download done again with other options keeps its audio languages", async () => {
  const all = options({ preset: "best", audioLanguage: "th", audioTracks: ["th", "en-US", "ja"] });
  const backend = new FakeBackend({
    jobs: [
      job("completed", { title: "Every language", options: all }),
      job("completed", { title: "In Japanese", options: options({ audioLanguage: "ja", audioTracks: ["ja"] }) }),
    ],
  });
  backend.answers.fetch_info = (args) => ({
    probeId: "probe-1",
    usedCookies: false,
    result: { kind: "video", data: dubbedVideo(String(args.url)) },
  });
  await page.viewport(1360, 860);
  const screen = await render(App);
  const menu = screen.getByRole("menu");
  const audio = screen.getByRole("button", { name: /^Audio/ });

  // Every language again, though fetching a link starts without any.
  await userEvent.click(screen.getByRole("article", { name: "Every language" }), { button: "right" });
  await userEvent.click(menu.getByRole("menuitem", { name: "Download with other options…" }));
  await expect.element(audio).toHaveTextContent("All 3 languages");
  await userEvent.click(screen.getByRole("button", { name: "Download", exact: true }));
  await expect.poll(() => backend.sent("enqueue_downloads").length).toBe(1);
  expect(lastRequest(backend).options).toMatchObject({ preset: "best", audioTracks: ["th", "en-US", "ja"] });

  // Its one language, as the language preferred.
  await userEvent.click(screen.getByRole("article", { name: "In Japanese" }), { button: "right" });
  await userEvent.click(menu.getByRole("menuitem", { name: "Download with other options…" }));
  await expect.element(audio).toHaveTextContent("Japanese");
});
