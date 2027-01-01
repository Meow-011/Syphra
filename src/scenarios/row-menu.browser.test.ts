// The whole window, with Rust played by the fake backend (src/test/fake-backend.ts).
import "../app.css";
import { expect, test } from "vitest";
import { page, userEvent } from "vitest/browser";
import { render } from "vitest-browser-svelte";
import App from "../App.svelte";
import { FakeBackend, error, job } from "../test/fake-backend";

test("a row's menu does nothing to a download that changed or went while it was open", async () => {
  await page.viewport(1360, 860);
  const waiting = job("queued", { title: "Spring" });
  const failed = job("failed", { title: "Agent 327", error: error("network", "Connection reset") });
  const backend = new FakeBackend({ jobs: [waiting, failed, job("completed", { title: "Coffee Run" })] });
  const screen = await render(App);
  const menu = screen.getByRole("menu");

  // Removed while its menu is open (from the other list, or the startup sweep).
  const failedRow = screen.getByRole("article", { name: "Agent 327" });
  await userEvent.click(failedRow, { button: "right" });
  const retry = menu.getByRole("menuitem", { name: /^Retry/ });
  await expect.element(retry).toBeVisible();
  backend.remove([failed.job.id]);
  await expect.element(failedRow).not.toBeInTheDocument();
  await userEvent.click(retry);
  await expect.element(screen.getByText("That download is no longer in the list.")).toBeVisible();
  expect(backend.sent("retry_job")).toEqual([]);

  // Started while its menu is open: "Pause" was for a waiting download.
  await userEvent.click(screen.getByRole("article", { name: "Spring" }), { button: "right" });
  const pause = menu.getByRole("menuitem", { name: /^Pause/ });
  await expect.element(pause).toBeVisible();
  backend.update(waiting.job.id, { status: "running" });
  await userEvent.click(pause);
  await expect.element(screen.getByText("That download has changed since the menu opened.")).toBeVisible();
  expect(backend.sent("pause_job")).toEqual([]);
});

test("a row's menu stays open when the link box gives up the focus to the row", async () => {
  await page.viewport(1360, 860);
  const backend = new FakeBackend({ jobs: [job("completed", { title: "Coffee Run" })] });
  const screen = await render(App);

  // A link longer than the box, which scrolls to show its end. Losing the focus,
  // the box scrolls back to the start: on macOS and Linux that comes after the
  // menu has opened, as they open it on the press.
  await userEvent.fill(
    screen.getByRole("textbox", { name: "Video or playlist link" }),
    `https://example.org/watch?v=${"a1b2c3d4".repeat(40)}`,
  );
  await userEvent.click(screen.getByRole("article", { name: "Coffee Run" }), { button: "right" });
  const openPage = screen.getByRole("menu").getByRole("menuitem", { name: "Open web page" });
  await expect.element(openPage).toBeVisible();
  await new Promise((done) => requestAnimationFrame(() => requestAnimationFrame(done)));
  await userEvent.click(openPage);
  await expect.poll(() => backend.sent("open_job_page").length).toBe(1);
});
