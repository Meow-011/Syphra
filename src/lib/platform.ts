// What differs between macOS and the other systems: the shortcut key and how
// shortcuts are written. Plus the few browser details the whole window shares.
import { app } from "./app.svelte";

/** ⌘ on macOS, Ctrl elsewhere. */
export function modKey(): string {
  return app.os === "macos" ? "⌘" : "Ctrl";
}

/** A shortcut as the system writes it: "⌘V" on macOS, "Ctrl+V" elsewhere. */
export function shortcut(key: string): string {
  return app.os === "macos" ? `⌘${key}` : `Ctrl+${key}`;
}

/** Where an app's icon waits while its window is hidden, as the system calls it. */
export function trayName(): string {
  if (app.os === "macos") return "the menu bar";
  if (app.os === "windows") return "the notification area";
  return "the system tray";
}

/** The shortcut key is held: ⌘ on macOS, Ctrl elsewhere. */
export function modHeld(event: KeyboardEvent | MouseEvent): boolean {
  return app.os === "macos" ? event.metaKey : event.ctrlKey;
}

/** Put text on the clipboard. Where the clipboard API is refused, the older copy
 *  command copies the page's selection instead: the same text when it came from there. */
export async function copyText(text: string): Promise<void> {
  try {
    await navigator.clipboard.writeText(text);
  } catch {
    document.execCommand("copy");
  }
}

/** Text fields, which keep their own keys, menu and undo. */
export function isEditable(target: EventTarget | null): boolean {
  return (
    target instanceof HTMLElement && (target.isContentEditable || target.closest("input, textarea, select") != null)
  );
}
