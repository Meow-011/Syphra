import { SvelteSet } from "svelte/reactivity";
import { expect, test } from "vitest";
import { userEvent } from "vitest/browser";
import { render } from "vitest-browser-svelte";
import type { PlaylistSummary } from "../bindings/PlaylistSummary";
import PlaylistPicker from "./PlaylistPicker.svelte";

const TITLES = ["Alpha", "Bravo", "Charlie", "Delta", "Echo"];

function playlist(): PlaylistSummary {
  return {
    id: "pl",
    title: "Test playlist",
    channel: "Sky Studio",
    count: TITLES.length,
    webpageUrl: null,
    truncated: false,
    entries: TITLES.map((title, i) => ({
      index: i + 1,
      id: `v${i + 1}`,
      title,
      url: `https://example.org/watch/${i + 1}`,
      playlistItem: null,
      duration: 60,
      thumbnail: null,
      channel: null,
      available: true,
    })),
  };
}

async function picker(chosen: number[]) {
  const selected = new SvelteSet(chosen);
  const screen = await render(PlaylistPicker, { playlist: playlist(), selected });
  const list = screen.getByRole("list", { name: "Videos in the playlist" });
  const box = (title: string) => list.getByRole("checkbox", { name: new RegExp(title) });
  /** The ticks as they're drawn, in playlist order. */
  const ticks = () =>
    [...screen.container.querySelectorAll<HTMLInputElement>(".entries input[type=checkbox]")].map((b) => b.checked);
  return { selected, screen, box, ticks };
}

// Real clicks: Playwright sends them as input events, as a mouse would. A
// scripted el.click() runs Svelte's update after the browser has settled the
// box, and so hid this.
test("a click clears a tick, and the tick, the row and the count agree", async () => {
  const { selected, screen, box, ticks } = await picker([1, 2, 3, 4, 5]);
  await userEvent.click(box("Bravo"));
  expect([...selected].sort()).toEqual([1, 3, 4, 5]);
  await expect.poll(ticks).toEqual([true, false, true, true, true]);
  await expect.element(screen.getByText(/^4 of 5 selected$/)).toBeInTheDocument();
  expect(box("Bravo").element().closest("label")?.classList.contains("on")).toBe(false);

  await userEvent.click(box("Bravo"));
  expect(selected.has(2)).toBe(true);
  await expect.poll(ticks).toEqual([true, true, true, true, true]);
});

test("clicking a title works like clicking its tick", async () => {
  const { selected, screen, ticks } = await picker([]);
  await userEvent.click(screen.getByText("Charlie"));
  expect([...selected]).toEqual([3]);
  await expect.poll(ticks).toEqual([false, false, true, false, false]);
});

test("shift-click sets a whole range the way the clicked tick goes", async () => {
  const { selected, box, ticks } = await picker([1, 2, 3, 4, 5]);
  await userEvent.click(box("Alpha"));
  await userEvent.click(box("Delta"), { modifiers: ["Shift"] });
  expect([...selected]).toEqual([5]);
  await expect.poll(ticks).toEqual([false, false, false, false, true]);

  await userEvent.click(box("Bravo"), { modifiers: ["Shift"] });
  expect([...selected].sort()).toEqual([2, 3, 4, 5]);
  await expect.poll(ticks).toEqual([false, true, true, true, true]);
});
