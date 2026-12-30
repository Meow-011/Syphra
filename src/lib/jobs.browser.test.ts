// The rule for what a queue row offers: its buttons, menu and keys all read it.
import { expect, test } from "vitest";
import { error, job, options, progress } from "../test/fake-backend";
import { rowActions } from "./jobs.svelte";

const live = options({ live: { startsAt: null } });

test("a download in the queue pauses, resumes, moves up and cancels", () => {
  const waiting = job("queued");
  expect(rowActions(waiting, { position: 2 })).toMatchObject({
    moveToTop: true,
    toggle: { action: "pause", disabled: false },
    cancel: { disabled: false },
    open: false,
    again: null,
    remove: false,
  });
  // Next in line already.
  expect(rowActions(waiting, { position: 0 }).moveToTop).toBe(false);

  const running = job("running", { progress: progress() });
  expect(rowActions(running, { stopping: "pause" })).toMatchObject({
    toggle: { action: "pause", disabled: true },
    cancel: { disabled: false },
  });
  expect(rowActions(running, { stopping: "cancel" }).cancel).toEqual({ disabled: true });

  expect(rowActions(job("paused"), {}).toggle).toEqual({ action: "resume", disabled: false });
});

test("a live recording ends with Stop, not while it's being saved", () => {
  const recording = job("running", { options: live, progress: progress({ stage: "recording", recordedSecs: 90 }) });
  expect(rowActions(recording, {}).toggle).toEqual({ action: "stop", disabled: false });
  expect(rowActions(recording, { stopping: "finish" }).toggle).toEqual({ action: "stop", disabled: true });
  // Stopped or ended by itself: it's being made into its file.
  const saving = job("running", { options: live, progress: progress({ stage: "processing", recordedSecs: 90 }) });
  expect(rowActions(saving, {}).toggle).toEqual({ action: "stop", disabled: true });
  // Still waiting for its stream to start: it pauses like a download.
  const waiting = job("running", { options: live, progress: progress({ stage: "preparing" }) });
  expect(rowActions(waiting, {}).toggle).toEqual({ action: "pause", disabled: false });
});

test("a finished download opens, starts again or saves again, and leaves the list", () => {
  expect(rowActions(job("completed"), {})).toMatchObject({
    toggle: null,
    cancel: null,
    open: true,
    again: "downloadAgain",
    showKept: false,
    remove: true,
  });
  const moved = job("completed");
  moved.fileExists = false;
  expect(rowActions(moved, {}).open).toBe(false);

  const failed = job("failed", { error: error("network", "boom") });
  expect(rowActions(failed, {})).toMatchObject({ again: "retry", showKept: false, remove: true });
  const unsaved = job("failed", { error: error("notSaved", "drive full") });
  expect(rowActions(unsaved, {})).toMatchObject({ again: "saveAgain", showKept: true, remove: true });
  expect(rowActions(job("cancelled"), {}).again).toBe("retry");
});
