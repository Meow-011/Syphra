import { describe, expect, test } from "vitest";
import type { SyphraError } from "./bindings/SyphraError";
import { audioLanguageName, errorInfo, historyProblemText, isLongRateLimit } from "./messages";

const botCheck = (message: string, detail: string | null = null): SyphraError => ({
  code: "botCheck",
  message,
  detail,
  retryable: true,
});

describe("bot checks and request limits", () => {
  test("a bot check names YouTube and suggests cookies", () => {
    const error = botCheck(
      "Sign in to confirm you’re not a bot. This helps protect our community.",
      "exit code: 1\nERROR: [youtube] jNQXAC9IVRw: Sign in to confirm you’re not a bot.",
    );
    const text = errorInfo(error, false);
    expect(text.title).toBe("YouTube wants to confirm you're not a bot");
    expect(text.helps?.[1]).toMatch(/Turn on cookies/);
    expect(isLongRateLimit(error)).toBe(false);
  });

  test("YouTube's session limit is a limit that lasts, not a removed video", () => {
    const error = botCheck(
      "Video unavailable. This content isn't available, try again later. The current session has been rate-limited by YouTube for up to an hour.",
      "exit code: 1\nERROR: [youtube] jNQXAC9IVRw: Video unavailable. This content isn't available, try again later.",
    );
    const text = errorInfo(error, true);
    expect(text.title).toBe("YouTube is getting too many requests from this connection");
    expect(text.helps?.[0]).toMatch(/up to an hour/);
    expect(isLongRateLimit(error)).toBe(true);
  });

  test("a plain 429 is a short limit", () => {
    const error = botCheck("HTTP Error 429: Too Many Requests");
    expect(errorInfo(error).title).toBe("The site is getting too many requests from this connection");
    expect(isLongRateLimit(error)).toBe(false);
  });

  test("a captcha is a bot check, whatever else the text says", () => {
    const error = botCheck("Video unavailable. YouTube is requiring a captcha challenge before playback, try again later");
    expect(errorInfo(error).title).toBe("The site wants to confirm you're not a bot");
  });
});

test("the history database's problems read plainly", () => {
  const damaged = historyProblemText({ kind: "damaged", file: "C:\\data\\syphra.db.broken-1" });
  expect(damaged.more).toContain("syphra.db.broken-1");
  const locked = historyProblemText({ kind: "unavailable", detail: "database error: database is locked" });
  expect(locked.more).toMatch(/^Database error: database is locked\. Syphra left the file as it is/);
  expect(historyProblemText({ kind: "newer" }).text).toMatch(/newer Syphra/);
  for (const t of [damaged, locked]) expect(`${t.text} ${t.more}`).not.toContain("—");
});

test("other errors keep their own text", () => {
  const text = errorInfo({ code: "diskFull", message: "No space left", detail: null, retryable: false });
  expect(text.title).not.toMatch(/bot/);
});

test("audio languages read as names, described tracks too", () => {
  expect(audioLanguageName("th")).toBe("Thai");
  expect(audioLanguageName("en-US-desc")).toBe("American English (audio description)");
  expect(audioLanguageName("xx-not a code")).toBe("xx-not a code");
});
