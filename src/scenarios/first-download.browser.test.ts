// The whole window, with Rust played by the fake backend (src/test/fake-backend.ts).
import "../app.css";
import { expect, test } from "vitest";
import { page, userEvent } from "vitest/browser";
import { render } from "vitest-browser-svelte";
import App from "../App.svelte";
import type { DownloadRequest } from "../lib/bindings/DownloadRequest";
import { DEST, FakeBackend, settings } from "../test/fake-backend";

test("the first download asks about rights, then queues with the options chosen", async () => {
  await page.viewport(1360, 860);
  const backend = new FakeBackend({ settings: settings({ consentAccepted: false }) });
  const screen = await render(App);
  await userEvent.fill(screen.getByRole("textbox", { name: "Video or playlist link" }), "https://vimeo.com/76979871");
  await userEvent.click(screen.getByRole("button", { name: "Fetch" }));
  await userEvent.click(screen.getByRole("button", { name: "Download", exact: true }));

  // The reminder comes first, once.
  const dialog = screen.getByRole("dialog");
  await userEvent.click(dialog.getByRole("button", { name: "I understand, continue" }));
  await expect.poll(() => backend.sent("enqueue_downloads")).toHaveLength(1);
  const [request] = backend.sent("enqueue_downloads")[0].requests as DownloadRequest[];
  expect(request).toMatchObject({
    url: "https://vimeo.com/76979871",
    title: "Spring, an open movie",
    destDir: DEST,
    probeId: "probe-1",
    options: { preset: "compatible", embedMetadata: true },
  });
  expect(backend.settings.consentAccepted).toBe(true);
  await expect.element(screen.getByRole("article", { name: "Spring, an open movie" })).toBeVisible();
});
