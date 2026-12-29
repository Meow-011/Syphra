// The whole window, with Rust played by the fake backend (src/test/fake-backend.ts).
import "../app.css";
import { expect, test } from "vitest";
import { page, userEvent } from "vitest/browser";
import { render } from "vitest-browser-svelte";
import App from "../App.svelte";
import { FakeBackend, error, job } from "../test/fake-backend";

test("a failed download offers the setting that fixes it, and retries", async () => {
  await page.viewport(1360, 860);
  const botCheck = job("failed", { title: "Spring", error: error("botCheck", "Sign in to confirm you're not a bot") });
  const geoBlocked = job("failed", { title: "Hero", error: error("geoBlocked", "Not available in your country") });
  const backend = new FakeBackend({ jobs: [botCheck, geoBlocked] });
  const screen = await render(App);

  // A bot check with cookies off: the cookie settings.
  const row = screen.getByRole("article", { name: "Spring" });
  await userEvent.click(row.getByRole("button", { name: "Cookie settings" }));
  const dialog = screen.getByRole("dialog", { name: "Settings" });
  await expect.element(dialog.getByRole("button", { name: "Network & cookies" })).toHaveAttribute("aria-current", "page");
  await userEvent.click(dialog.getByRole("button", { name: "Close" }));
  await expect.element(dialog).not.toBeInTheDocument();

  // A region lock: the network settings, where the proxy is.
  await expect
    .element(screen.getByRole("article", { name: "Hero" }).getByRole("button", { name: "Network settings" }))
    .toBeVisible();

  // Retried: it waits in the queue again, the error gone.
  await userEvent.click(row.getByRole("button", { name: "Retry" }));
  expect(backend.sent("retry_job")).toEqual([{ id: botCheck.job.id }]);
  await expect.element(row.getByRole("button", { name: "Cookie settings" })).not.toBeInTheDocument();
  await expect.element(row.getByText(/Starts next|Waiting|in line/)).toBeVisible();
});
