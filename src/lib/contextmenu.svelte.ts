// The app's own right-click menu (the webview's default one is turned off).
import type { IconName } from "./components/Icon.svelte";

export interface MenuItem {
  label: string;
  icon?: IconName;
  /** The keyboard shortcut, shown on the right ("Del"). */
  keys?: string;
  disabled?: boolean;
  /** Starts a new group: a rule above it. */
  group?: boolean;
  run: () => unknown;
}

interface OpenMenu {
  x: number;
  y: number;
  items: MenuItem[];
  label: string;
}

class ContextMenu {
  current = $state<OpenMenu | null>(null);
  #returnFocus: HTMLElement | null = null;

  /** Open at (x, y) in the window. Focus goes back to `from` when it closes. */
  show(x: number, y: number, items: MenuItem[], label: string, from?: Element | null): void {
    if (!items.length) return;
    const back = from ?? document.activeElement;
    this.#returnFocus = back instanceof HTMLElement ? back : null;
    this.current = { x, y, items, label };
  }

  close(refocus = true): void {
    if (!this.current) return;
    this.current = null;
    if (refocus) this.#returnFocus?.focus({ preventScroll: true });
    this.#returnFocus = null;
  }
}

export const contextMenu = new ContextMenu();
