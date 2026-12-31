// The whole window, with Rust played by the fake backend (src/test/fake-backend.ts).
import "../app.css";
import { expect, test, vi } from "vitest";
import { page, userEvent } from "vitest/browser";
import { render } from "vitest-browser-svelte";
import App from "../App.svelte";
import { BOOKMARKLET } from "../lib/bookmarklet";
import { FakeBackend, settings, video } from "../test/fake-backend";

const LINK = "https://www.youtube.com/watch?v=jNQXAC9IVRw";

test("a link from the browser waits in the link box, even with Download right away", async () => {
  const backend = new FakeBackend({ settings: settings({ downloadRightAway: true }) });
  backend.answers.fetch_info = (args) => ({
    probeId: "probe-1",
    usedCookies: false,
    result: { kind: "video", data: video(String(args.url)) },
  });
  await page.viewport(1360, 860);
  const screen = await render(App);
  const box = screen.getByRole("textbox", { name: "Video or playlist link" });
  await expect.poll(() => backend.sent("subscribe_links").length).toBe(1);

  backend.sendLink(LINK);
  await expect.element(box).toHaveValue(LINK);
  await expect.element(box).toHaveFocus();
  await expect.element(screen.getByText("Link from your browser. Press Fetch to see its details.")).toBeVisible();
  // Any web page can send one: nothing is looked up or downloaded until asked.
  expect(backend.sent("fetch_info")).toEqual([]);
  expect(backend.sent("enqueue_downloads")).toEqual([]);

  await userEvent.click(screen.getByRole("button", { name: "Fetch" }));
  await expect.element(screen.getByRole("heading", { name: "Spring, an open movie" })).toBeVisible();
  expect(backend.sent("fetch_info")).toEqual([{ url: LINK }]);

  // Another takes its place in the box; the details stay until it's fetched.
  const next = "https://vimeo.com/76979871";
  backend.sendLink(next);
  await expect.element(box).toHaveValue(next);
  await expect.element(screen.getByRole("heading", { name: "Spring, an open movie" })).toBeVisible();
  expect(backend.sent("fetch_info")).toHaveLength(1);
  expect(backend.sent("enqueue_downloads")).toEqual([]);
});

test("a link from the browser waits while links are queued, then goes in the box", async () => {
  const backend = new FakeBackend();
  let release = () => {};
  const held = new Promise<void>((resolve) => (release = resolve));
  backend.answers.fetch_info = async (args) => {
    await held;
    return { probeId: "probe-1", usedCookies: false, result: { kind: "video", data: video(String(args.url)) } };
  };
  await page.viewport(1360, 860);
  const screen = await render(App);
  const box = screen.getByRole("textbox", { name: "Video or playlist link" });
  await userEvent.fill(box, "https://example.org/1 https://example.org/2");
  await userEvent.click(screen.getByRole("button", { name: "Fetch" }));
  await userEvent.click(screen.getByRole("button", { name: "Download 2 links" }));
  await expect.poll(() => backend.sent("fetch_info").length).toBe(1);

  backend.sendLink(LINK);
  const waiting = "Link from your browser. It goes in the link box once these links are queued.";
  await expect.element(screen.getByText(waiting)).toBeVisible();
  await expect.element(box).toHaveValue("");
  release();
  await expect.element(box).toHaveValue(LINK);
  await expect.element(box).toHaveFocus();
  // The list was queued as asked; the browser's link only waits in the box.
  expect(backend.sent("enqueue_downloads")).toHaveLength(2);
  expect(backend.sent("fetch_info").map((a) => a.url)).toEqual(["https://example.org/1", "https://example.org/2"]);
});

test("Settings tells how to send links from the browser: the add-on's page, and a bookmarklet to copy", async () => {
  const backend = new FakeBackend();
  const copy = vi.spyOn(navigator.clipboard, "writeText").mockResolvedValue(undefined);
  await page.viewport(1360, 860);
  const screen = await render(App);
  await userEvent.click(screen.getByRole("button", { name: "Settings" }));
  const dialog = screen.getByRole("dialog", { name: "Settings" });
  await expect.element(dialog.getByRole("heading", { name: "From your browser" })).toBeVisible();
  /** The row a label starts: its button is the row's own. */
  const row = async (label: string) =>
    page.elementLocator((await dialog.getByText(label, { exact: true }).findElement()).parentElement!);

  // The add-on's page opens in the browser, at the address Rust keeps.
  await userEvent.click((await row("Firefox add-on")).getByRole("button", { name: "Open" }));
  expect(backend.sent("open_firefox_addon")).toHaveLength(1);

  // The bookmarklet is shown, and copied as it is.
  const bookmarklet = await row("Bookmarklet");
  await expect.element(bookmarklet.getByText(BOOKMARKLET)).toBeVisible();
  await userEvent.click(bookmarklet.getByRole("button", { name: "Copy" }));
  expect(copy).toHaveBeenCalledWith(BOOKMARKLET);
  await expect.element(bookmarklet.getByRole("button", { name: "Copied" })).toBeVisible();
  copy.mockRestore();
});
