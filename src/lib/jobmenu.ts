// The right-click menu of a row in the queue: what can be done with that download
// now. The keys listed beside an item are the row's own (JobList.svelte).
import type { JobView } from "./bindings/JobView";
import { compose } from "./compose.svelte";
import type { MenuItem } from "./contextmenu.svelte";
import { canOpen, holdsKeptDownload, isActive, isLiveJob, isRecording, jobs } from "./jobs.svelte";
import { copyText, shortcut } from "./platform";

/** The text selected inside `row`, if any. */
function selectionIn(row: HTMLElement): string {
  const selection = window.getSelection();
  const text = selection?.toString() ?? "";
  return text.trim() && selection?.anchorNode && row.contains(selection.anchorNode) ? text : "";
}

/** The menu for the row of `view`. `remove` takes a finished download off the list. */
export function jobMenu(view: JobView, row: HTMLElement, remove: () => void): MenuItem[] {
  const job = view.job;
  const items: MenuItem[] = [];
  const add = (item: MenuItem) => items.push(item);
  const selected = selectionIn(row);
  if (selected) add({ label: "Copy", icon: "copy", keys: shortcut("C"), run: () => copyText(selected) });
  const position = jobs.positions.get(job.id);
  const stopping = jobs.stopping[job.id];
  switch (job.status) {
    case "completed":
      if (canOpen(view)) {
        add({ label: "Open", icon: "play", keys: "Enter", group: true, run: () => jobs.open(view) });
        add({ label: "Show in folder", icon: "folder", run: () => jobs.reveal(view) });
      }
      break;
    case "queued":
      if (position != null && position > 0) {
        add({ label: "Move to top", icon: "arrowUp", group: true, run: () => jobs.moveToFront(view) });
      }
      add({ label: "Pause", icon: "pause", keys: "Space", group: !position, run: () => jobs.pause(view) });
      break;
    case "running":
      if (isRecording(view)) {
        add({
          label: "Stop and save",
          icon: "stop",
          group: true,
          disabled: stopping != null,
          run: () => jobs.stopRecording(view),
        });
        break;
      }
      add({
        label: "Pause",
        icon: "pause",
        keys: "Space",
        group: true,
        disabled: stopping != null,
        run: () => jobs.pause(view),
      });
      break;
    case "paused":
      add({ label: "Resume", icon: "play", keys: "Space", group: true, run: () => jobs.resume(view) });
      break;
    default:
      if (holdsKeptDownload(job)) {
        add({ label: "Save again", icon: "retry", group: true, run: () => jobs.retry(view) });
        add({ label: "Show file", icon: "folder", run: () => jobs.revealKept(view) });
        break;
      }
      add({ label: "Retry", icon: "retry", group: true, run: () => jobs.retry(view) });
  }
  add({ label: "Copy link", icon: "link", group: true, run: () => jobs.copyLink(view) });
  add({ label: "Open web page", icon: "external", run: () => jobs.openPage(view) });
  if (isActive(job)) {
    add({
      label: isLiveJob(job) ? "Cancel recording" : "Cancel download",
      icon: "close",
      keys: "Del",
      group: true,
      disabled: stopping === "cancel",
      run: () => jobs.requestCancel(view),
    });
  } else {
    if (job.status === "completed") {
      add({ label: "Download again", icon: "retry", group: true, run: () => jobs.retry(view) });
    }
    // Its link and options back in the link column, to change before downloading.
    add({
      label: "Download with other options…",
      icon: "sliders",
      group: job.status !== "completed",
      run: () => compose.reopen(job),
    });
    add({ label: "Remove from list", icon: "trash", keys: "Del", group: true, run: remove });
  }
  return items;
}
