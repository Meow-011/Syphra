// The whole window, with Rust played by the fake backend (src/test/fake-backend.ts).
import "../app.css";
import { expect, test } from "vitest";
import { page, userEvent } from "vitest/browser";
import { render } from "vitest-browser-svelte";
import App from "../App.svelte";
import { FakeBackend, job, progress } from "../test/fake-backend";

test("a pause waits for the download to stop, and a removed download can be put back", async () => {
  await page.viewport(1360, 860);
  const running = job("running", { title: "Spring", progress: progress() });
  const backend = new FakeBackend({ jobs: [running, job("completed", { title: "Coffee Run" })] });
  const screen = await render(App);
  const row = screen.getByRole("article", { name: "Spring" });

  // Paused: it says so while yt-dlp stops, and changes once Rust says it has.
  await userEvent.click(row.getByRole("button", { name: "Pause" }));
  await expect.element(row.getByText("Pausing…")).toBeVisible();
  expect(backend.sent("pause_job")).toEqual([{ id: running.job.id }]);
  backend.update(running.job.id, { status: "paused" }, progress({ speed: null, eta: null }));
  await expect.element(row.getByRole("button", { name: "Resume" })).toBeVisible();
  await expect.element(row.getByText("Pausing…")).not.toBeInTheDocument();

  // Removed from the list, then put back from the status bar.
  const done = screen.getByRole("article", { name: "Coffee Run" });
  await userEvent.click(done.getByRole("button", { name: "Remove from the list" }));
  await expect.element(done).not.toBeInTheDocument();
  await userEvent.click(screen.getByRole("button", { name: "Undo" }));
  await expect.element(screen.getByRole("article", { name: "Coffee Run" })).toBeVisible();
  expect(backend.sent("undo_remove")).toHaveLength(1);
});
