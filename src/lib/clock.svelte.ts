// The time for relative times ("just now", "5 minutes ago"), so they move on
// while the window stays open. It ticks every 20 seconds, and only while
// something on screen reads it.
import { createSubscriber } from "svelte/reactivity";

const TICK_MS = 20_000;

let now = Date.now();

const subscribe = createSubscriber((update) => {
  now = Date.now();
  const timer = setInterval(() => {
    now = Date.now();
    update();
  }, TICK_MS);
  return () => clearInterval(timer);
});

export const clock = {
  /** Milliseconds since the epoch, as of the last tick. */
  get now(): number {
    subscribe();
    return now;
  },
};
