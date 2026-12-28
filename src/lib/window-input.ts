// Keys, Ctrl+wheel, right-click and paste for the whole window. Links dropped on
// the window: DropZone.svelte. Keys inside the queue: JobList.svelte.
import { compose } from "./compose.svelte";
import { contextMenu } from "./contextmenu.svelte";
import { jobs } from "./jobs.svelte";
import { copyText, isEditable, modHeld, shortcut } from "./platform";
import { settings } from "./settings.svelte";
import { ui } from "./ui.svelte";

/** The window's shortcuts (listed in Settings › Help). */
export function onShortcut(event: KeyboardEvent): void {
  if (event.defaultPrevented) return;
  if (!modHeld(event) || event.altKey) return;
  // Zooming works everywhere, dialogs included.
  if (event.key === "=" || event.key === "+" || event.code === "NumpadAdd") {
    event.preventDefault();
    ui.stepZoom(1);
    return;
  }
  if (event.key === "-" || event.key === "_" || event.code === "NumpadSubtract") {
    event.preventDefault();
    ui.stepZoom(-1);
    return;
  }
  if ((event.key === "0" || event.code === "Numpad0") && !event.shiftKey) {
    event.preventDefault();
    ui.setZoom(1);
    return;
  }
  if (ui.settingsOpen || compose.consentOpen || contextMenu.current || event.shiftKey) return;
  switch (event.key.toLowerCase()) {
    case "l":
      if (!compose.focusLink()) return;
      break;
    case "enter":
      // The button's own rules: nothing happens while it is greyed out.
      if (!compose.canDownload) return;
      compose.requestDownload();
      break;
    case "f": {
      const search = document.querySelector<HTMLInputElement>(".queue-search");
      if (!search) return;
      search.focus();
      search.select();
      break;
    }
    case ",":
      ui.openSettings("general");
      break;
    case "z":
      // Typing has its own undo.
      if (!jobs.undo || isEditable(event.target)) return;
      void jobs.undoRemove();
      break;
    default:
      return;
  }
  event.preventDefault();
}

let wheelTotal = 0;

/** Ctrl + wheel zooms, a step per notch (a touchpad sends smaller steps, added up).
 *  Must be added as not passive, to stop the page from scrolling meanwhile. */
export function onZoomWheel(event: WheelEvent): void {
  if (!modHeld(event)) return;
  event.preventDefault();
  wheelTotal += event.deltaY;
  if (Math.abs(wheelTotal) < 50) return;
  ui.stepZoom(wheelTotal < 0 ? 1 : -1);
  wheelTotal = 0;
}

/** A window over the app (Settings, or the question before the first download):
 *  what's behind it waits until it closes. */
export function dialogOpen(): boolean {
  return ui.settingsOpen || compose.consentOpen;
}

/** The webview's own menu is off. Text fields keep the system's (cut, copy, paste);
 *  selected text gets Copy. Queue rows have their own (JobList.svelte). In a
 *  dialog there's none: the menu would open behind it (Ctrl+C still copies). */
export function onWindowContextMenu(event: MouseEvent): void {
  if (event.defaultPrevented || isEditable(event.target)) return;
  event.preventDefault();
  const text = window.getSelection()?.toString() ?? "";
  if (!text.trim() || dialogOpen()) return;
  contextMenu.show(
    event.clientX,
    event.clientY,
    [{ label: "Copy", icon: "copy", keys: shortcut("C"), run: () => copyText(text) }],
    "Selected text",
  );
}

/** Ctrl+V with nothing editable focused pastes links too. */
export function onWindowPaste(event: ClipboardEvent): void {
  if (event.defaultPrevented || isEditable(event.target) || dialogOpen()) return;
  const text = event.clipboardData?.getData("text") ?? "";
  if (!text.trim() || !settings.value) return;
  event.preventDefault();
  void compose.takeText(text);
}
