import { describe, expect, test } from "vitest";
import {
  formatBytes,
  formatClock,
  formatClockPrecise,
  formatOrdinal,
  formatPercent,
  formatStartsAt,
  formatWhen,
  parseClock,
} from "./format";

describe("formatBytes", () => {
  test("picks the unit and keeps one decimal below 100", () => {
    expect(formatBytes(0)).toBe("0 B");
    expect(formatBytes(1023)).toBe("1023 B");
    expect(formatBytes(1536)).toBe("1.5 KB");
    expect(formatBytes(150 * 1024 * 1024)).toBe("150 MB");
    expect(formatBytes(2.25 * 1024 ** 3)).toBe("2.3 GB");
  });

  test("shows a dash for nothing sensible", () => {
    for (const bad of [null, undefined, -1, Number.NaN, Number.POSITIVE_INFINITY]) {
      expect(formatBytes(bad)).toBe("–");
    }
  });
});

describe("clock times", () => {
  test("format minutes and hours", () => {
    expect(formatClock(75)).toBe("1:15");
    expect(formatClock(3725)).toBe("1:02:05");
    expect(formatClock(null)).toBe("–");
    expect(formatClockPrecise(83.5)).toBe("1:23.5");
    expect(formatClockPrecise(83.96)).toBe("1:24");
  });

  test("parse what people type", () => {
    expect(parseClock("90")).toBe(90);
    expect(parseClock(" 1:30 ")).toBe(90);
    expect(parseClock("1:02:03")).toBe(3723);
    expect(parseClock("1:23.5")).toBe(83.5);
    for (const bad of ["", "1:60", "a:10", "1::2", "-5", "1:2:3:4"]) {
      expect(parseClock(bad), bad).toBeNull();
    }
  });
});

describe("formatWhen", () => {
  const now = Date.UTC(2026, 11, 28, 12, 0, 0);

  test("counts up from just now", () => {
    expect(formatWhen(now, now)).toBe("just now");
    expect(formatWhen(now - 30_000, now)).toBe("just now");
    expect(formatWhen(now - 5 * 60_000, now)).toBe("5 minutes ago");
    expect(formatWhen(now - 3 * 3_600_000, now)).toBe("3 hours ago");
  });

  test("gives a date past a day", () => {
    expect(formatWhen(now - 3 * 86_400_000, now)).toMatch(/25 Dec 2026/);
  });
});

describe("formatStartsAt", () => {
  const now = Date.UTC(2026, 11, 28, 12, 0, 0);

  test("counts down to the start", () => {
    expect(formatStartsAt(now + 5 * 60_000, now)).toBe("Starts in 5 minutes");
    expect(formatStartsAt(now + 1 * 60_000, now)).toBe("Starts in 1 minute");
    expect(formatStartsAt(now + 2 * 3_600_000, now)).toBe("Starts in 2 hours");
    expect(formatStartsAt(now + 3 * 86_400_000, now)).toMatch(/^Starts 31 Dec 2026/);
  });

  test("is due any moment once its time has come", () => {
    expect(formatStartsAt(now + 20_000, now)).toBe("Starts any moment");
    expect(formatStartsAt(now - 10 * 60_000, now)).toBe("Starts any moment");
  });
});

test("ordinals and percentages", () => {
  expect([1, 2, 3, 4, 11, 12, 13, 21, 22, 101].map(formatOrdinal)).toEqual([
    "1st",
    "2nd",
    "3rd",
    "4th",
    "11th",
    "12th",
    "13th",
    "21st",
    "22nd",
    "101st",
  ]);
  expect(formatPercent(42.123)).toBe("42.1%");
  expect(formatPercent(99.97)).toBe("100%");
  expect(formatPercent(null)).toBe("");
});
