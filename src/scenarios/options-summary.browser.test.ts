// The whole window, with Rust played by the fake backend (src/test/fake-backend.ts).
import "../app.css";
import { expect, test } from "vitest";
import { page, userEvent } from "vitest/browser";
import { render } from "vitest-browser-svelte";
import App from "../App.svelte";
import { FakeBackend } from "../test/fake-backend";

test("a mistake in the options folded away is named beside their button", async () => {
  await page.viewport(1360, 860);
  new FakeBackend();
  const screen = await render(App);
  await userEvent.fill(screen.getByRole("textbox", { name: "Video or playlist link" }), "https://vimeo.com/76979871");
  await userEvent.click(screen.getByRole("button", { name: "Fetch" }));
  const more = screen.getByRole("button", { name: /^More options/ });
  const download = screen.getByRole("button", { name: "Download", exact: true });
  await expect.element(download).toBeEnabled();

  // A language code with a typo, then the options folded away.
  await userEvent.click(more);
  await userEvent.click(screen.getByRole("checkbox", { name: "Embed subtitles" }));
  await userEvent.fill(screen.getByRole("textbox", { name: "Languages" }), "en, e!n");
  await userEvent.click(more);
  await expect.element(more).toMatchTextContent(/Fix the subtitle languages/);
  await expect.element(screen.getByText("Fix the subtitle languages first")).toBeVisible();
  await expect.element(download).toBeDisabled();

  // Fixed: the summary says what's asked for again.
  await userEvent.click(more);
  await userEvent.fill(screen.getByRole("textbox", { name: "Languages" }), "en");
  await userEvent.click(more);
  await expect.element(more).toMatchTextContent(/Subtitles en/);
  await expect.element(download).toBeEnabled();
});
