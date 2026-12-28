import { afterEach, expect, test, vi } from "vitest";
import { render } from "vitest-browser-svelte";
import WhenProbe from "./test/WhenProbe.svelte";

afterEach(() => {
  vi.useRealTimers();
});

test("a relative time moves on while it's on screen", async () => {
  vi.useFakeTimers({ toFake: ["setInterval", "clearInterval", "Date"] });
  const screen = await render(WhenProbe, { at: Date.now() });
  const when = screen.getByTestId("when");
  await expect.element(when).toHaveTextContent("just now");

  vi.advanceTimersByTime(3 * 60_000);
  await expect.element(when).toHaveTextContent("3 minutes ago");
});
