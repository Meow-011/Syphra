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
