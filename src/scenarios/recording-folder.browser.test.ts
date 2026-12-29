// The whole window, with Rust played by the fake backend (src/test/fake-backend.ts).
import "../app.css";
import { expect, test } from "vitest";
import { page, userEvent } from "vitest/browser";
import { render } from "vitest-browser-svelte";
import App from "../App.svelte";
import type { FetchResponse } from "../lib/bindings/FetchResponse";
import type { RecordingPlace } from "../lib/bindings/RecordingPlace";
import { FakeBackend, video } from "../test/fake-backend";

test("the download folder is tried again for a recording when the window comes back", async () => {
  await page.viewport(1360, 860);
  const backend = new FakeBackend();
  backend.answers.fetch_info = (args): FetchResponse => ({
    probeId: "probe-1",
    usedCookies: false,
    result: { kind: "video", data: video(String(args.url), { liveStatus: "is_live", duration: null }) },
  });
  // The folder's drive is unplugged at first.
  let plugged = false;
  backend.answers.check_recording_place = (): RecordingPlace => ({
    writable: plugged,
    drive: "removable",
    free: plugged ? 60_000_000_000 : null,
    scratchFree: null,
    sameDrive: false,
  });
  const screen = await render(App);
  await userEvent.fill(screen.getByRole("textbox", { name: "Video or playlist link" }), "https://vimeo.com/event/42");
  await userEvent.click(screen.getByRole("button", { name: "Fetch" }));
  await expect.element(screen.getByText(/couldn't make a file in the download folder/)).toBeVisible();
  await expect.element(screen.getByRole("button", { name: "Record", exact: true })).toBeDisabled();
  expect(backend.sent("check_recording_place")).toHaveLength(1);

  // Plugged back in while Syphra was in the background, then the window comes back.
  plugged = true;
  window.dispatchEvent(new FocusEvent("focus"));
  await expect.element(screen.getByText(/The download folder is on a removable drive/)).toBeVisible();
  await expect.element(screen.getByRole("button", { name: "Record", exact: true })).toBeEnabled();
  expect(backend.sent("check_recording_place")).toHaveLength(2);
});
