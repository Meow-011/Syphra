// The whole window, with Rust played by the fake backend (src/test/fake-backend.ts).
import "../app.css";
import { expect, test } from "vitest";
import { page, userEvent } from "vitest/browser";
import { render } from "vitest-browser-svelte";
import App from "../App.svelte";
import { FakeBackend, job, progress } from "../test/fake-backend";

test("the cancel question keeps the focus it was given, and never takes it back", async () => {
  await page.viewport(1360, 860);
  const running = job("running", { title: "Spring", progress: progress() });
  const backend = new FakeBackend({ jobs: [running, job("completed", { title: "Coffee Run" })] });
  const screen = await render(App);
  const row = screen.getByRole("article", { name: "Spring" });
  await expect.element(row).toBeVisible();

  // Asked from the keyboard: the question takes the focus, so Enter answers it.
  row.element().focus();
  await userEvent.keyboard("{Delete}");
  await expect.element(screen.getByRole("button", { name: "Cancel download" })).toHaveFocus();

  // The download pauses meanwhile: the row draws the question again, and it
  // takes the focus along.
  backend.update(running.job.id, { status: "paused" });
  await expect.element(row.getByText(/Paused/)).toBeVisible();
  await expect.element(screen.getByRole("button", { name: "Cancel download" })).toHaveFocus();

  // The focus goes to another tab and back: the rows are drawn anew, the
  // question with them, and it leaves the focus where it is.
  await userEvent.click(screen.getByRole("tab", { name: /^Completed/ }));
  await expect.element(row).not.toBeInTheDocument();
  const all = screen.getByRole("tab", { name: /^All/ });
  await userEvent.click(all);
  await expect.element(screen.getByRole("button", { name: "Cancel download" })).toBeVisible();
  await expect.element(all).toHaveFocus();

  // Kept: nothing was cancelled.
  await userEvent.click(screen.getByRole("button", { name: "Keep" }));
  await expect.element(screen.getByRole("button", { name: "Cancel download" })).not.toBeInTheDocument();
  expect(backend.sent("cancel_job")).toEqual([]);
});

test("a download paused while being moved into its folder is cancelled without asking, as it keeps its file", async () => {
  await page.viewport(1360, 860);
  const running = job("running", { title: "Spring", progress: progress() });
  const backend = new FakeBackend({ jobs: [running] });
  const screen = await render(App);
  const row = screen.getByRole("article", { name: "Spring" });
  const cancel = row.getByRole("button", { name: "Cancel", exact: true });
  const question = screen.getByRole("button", { name: "Cancel download" });

  // Asked while it downloads, then paused while being moved: a cancel keeps
  // the file now, so the question goes.
  await userEvent.click(cancel);
  await expect.element(question).toBeVisible();
  backend.find(running.job.id).keptDownload = true;
  backend.update(running.job.id, { status: "paused" }, null);
  await expect.element(row.getByRole("button", { name: "Resume" })).toBeVisible();
  await expect.element(question).not.toBeInTheDocument();

  // Nothing is deleted, so nothing is asked: the file waits to be saved again.
  await userEvent.click(cancel);
  await expect.element(row.getByRole("button", { name: "Save again" })).toBeVisible();
  expect(backend.sent("cancel_job")).toEqual([{ id: running.job.id }]);
});
