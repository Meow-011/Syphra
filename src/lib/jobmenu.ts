// The right-click menu of a row in the queue: what can be done with that download
// now. The keys listed beside an item are the row's own (JobList.svelte).
import type { JobView } from "./bindings/JobView";
import { compose } from "./compose.svelte";
import type { MenuItem } from "./contextmenu.svelte";
import { isLiveJob, jobs, rowActions } from "./jobs.svelte";
import { copyText, shortcut } from "./platform";

/** The text selected inside `row`, if any. */
function selectionIn(row: HTMLElement): string {
  const selection = window.getSelection();
  const text = selection?.toString() ?? "";
  return text.trim() && selection?.anchorNode && row.contains(selection.anchorNode) ? text : "";
}

/** The menu for the row of `opened`. `remove` takes a finished download off the list.
 *  An item chosen acts on the download as it is by then: if it's no longer in the
 *  state the menu was made for (it finished, say), nothing is done. */
export function jobMenu(opened: JobView, row: HTMLElement, remove: () => void): MenuItem[] {
  const job = opened.job;
  const view = opened;
  /** The download as it is now: progress moves on while the menu is open. */
  const now = () => jobs.find(job.id) ?? opened;
  const items: MenuItem[] = [];
  /** `anyState`: an item that fits whatever state the download is in by then. */
  const add = (item: MenuItem, anyState = false) =>
    items.push(anyState ? item : { ...item, run: () => ifUnchanged(item.run) });
  /** Runs `act` if the download is still listed, in the state the menu was made for. */
  const ifUnchanged = (act: () => unknown) => {
    const current = jobs.find(job.id);
    if (current?.job.status !== job.status) {
      jobs.showNotice(
        current ? "That download has changed since the menu opened." : "That download is no longer in the list.",
        "info",
      );
      return;
    }
    return act();
  };
  const selected = selectionIn(row);
  if (selected) add({ label: "Copy", icon: "copy", keys: shortcut("C"), run: () => copyText(selected) }, true);
  // What the row's buttons and keys offer too.
  const actions = rowActions(view, { position: jobs.positions.get(job.id), stopping: jobs.stopping[job.id] });
  if (actions.open) {
    add({ label: "Open", icon: "play", keys: "Enter", group: true, run: () => jobs.open(now()) });
    add({ label: "Show in folder", icon: "folder", run: () => jobs.reveal(now()) });
  }
  if (actions.moveToTop) {
    add({ label: "Move to top", icon: "arrowUp", group: true, run: () => jobs.moveToFront(now()) });
  }
  const toggle = actions.toggle;
  if (toggle?.action === "stop") {
    add({
      label: "Stop and save",
      icon: "stop",
      group: true,
      disabled: toggle.disabled,
      run: () => jobs.stopRecording(now()),
    });
  } else if (toggle?.action === "resume") {
    add({ label: "Resume", icon: "play", keys: "Space", group: true, run: () => jobs.resume(now()) });
  } else if (toggle) {
    add({
      label: "Pause",
      icon: "pause",
      keys: "Space",
      group: !actions.moveToTop,
      disabled: toggle.disabled,
      run: () => jobs.pause(now()),
    });
  }
  if (actions.again === "saveAgain") {
    add({ label: "Save again", icon: "retry", group: true, run: () => jobs.retry(now()) });
  } else if (actions.again === "retry") {
    add({ label: "Retry", icon: "retry", group: true, run: () => jobs.retry(now()) });
  }
  if (actions.showKept) add({ label: "Show file", icon: "folder", run: () => jobs.revealKept(now()) });
  add({ label: "Copy link", icon: "link", group: true, run: () => jobs.copyLink(now()) }, true);
  add({ label: "Open web page", icon: "external", run: () => jobs.openPage(now()) }, true);
  if (actions.cancel) {
    add({
      label: isLiveJob(job) ? "Cancel recording" : "Cancel download",
      icon: "close",
      keys: "Del",
      group: true,
      disabled: actions.cancel.disabled,
      run: () => jobs.requestCancel(now()),
    });
  } else {
    if (actions.again === "downloadAgain") {
      add({ label: "Download again", icon: "retry", group: true, run: () => jobs.retry(now()) });
    }
    // Its link and options back in the link column, to change before downloading.
    add({
      label: "Download with other options…",
      icon: "sliders",
      group: actions.again !== "downloadAgain",
      run: () => compose.reopen(now().job),
    });
    if (actions.remove) add({ label: "Remove from list", icon: "trash", keys: "Del", group: true, run: remove });
  }
  return items;
}
