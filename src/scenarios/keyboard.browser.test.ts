// The whole window, with Rust played by the fake backend (src/test/fake-backend.ts).
import "../app.css";
import { expect, test } from "vitest";
import { page, userEvent } from "vitest/browser";
import { render } from "vitest-browser-svelte";
import App from "../App.svelte";
import { FakeBackend, job, progress } from "../test/fake-backend";

test("the queue works from the keyboard", async () => {
  await page.viewport(1360, 860);
  // Listed newest first: Spring, then Agent 327, Coffee Run and Hero.
  const running = job("running", { title: "Spring", progress: progress(), minutesAgo: 1 });
  const paused = job("paused", { title: "Agent 327", minutesAgo: 2 });
  const done = job("completed", { title: "Coffee Run", minutesAgo: 3 });
  const backend = new FakeBackend({ jobs: [running, paused, done, job("completed", { title: "Hero", minutesAgo: 4 })] });
  const screen = await render(App);
  const row = (title: string) => screen.getByRole("article", { name: title });
  await expect.element(row("Hero")).toBeVisible();

  // One stop in the Tab order for the whole list; the arrows, Home and End move.
  const tabbable = [...document.querySelectorAll<HTMLElement>("article.job")].filter((r) => r.tabIndex === 0);
  expect(tabbable.map((r) => r.getAttribute("aria-label"))).toEqual(["Spring"]);
  row("Spring").element().focus();
  await userEvent.keyboard("{ArrowDown}");
  await expect.element(row("Agent 327")).toHaveFocus();
  await userEvent.keyboard("{End}");
  await expect.element(row("Hero")).toHaveFocus();
  await userEvent.keyboard("{Home}");
  await expect.element(row("Spring")).toHaveFocus();

  // Space pauses and resumes.
  await userEvent.keyboard(" ");
  expect(backend.sent("pause_job")).toEqual([{ id: running.job.id }]);
  await userEvent.keyboard("{ArrowDown} ");
  expect(backend.sent("resume_job")).toEqual([{ id: paused.job.id }]);

  // Delete takes a finished download off the list; the focus goes to its neighbour,
  // and Ctrl+Z puts it back.
  row("Coffee Run").element().focus();
  await userEvent.keyboard("{Delete}");
  await expect.element(row("Coffee Run")).not.toBeInTheDocument();
  await expect.element(row("Hero")).toHaveFocus();
  await userEvent.keyboard("{Control>}z{/Control}");
  await expect.element(row("Coffee Run")).toBeVisible();
  expect(backend.sent("remove_jobs")).toEqual([{ ids: [done.job.id] }]);
  expect(backend.sent("undo_remove")).toEqual([{ ids: [done.job.id] }]);
});
