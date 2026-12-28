// Keyboard use for a group of buttons that act as radios (role="radio") or tabs
// (role="tab"), as for native radios: Tab reaches only the chosen one, and the
// arrow keys, Home and End move to another and choose it.
import type { Attachment } from "svelte/attachments";

export interface RovingOptions {
  /** The role of the group's buttons. */
  role: "radio" | "tab";
  /** Whether the arrow keys also choose the button they move to (the default),
   *  or only move to it, for buttons whose choice opens something (a file
   *  dialog, say): Space or Enter then chooses it. */
  select?: boolean;
}

const MOVES: Record<string, number | "first" | "last"> = {
  ArrowRight: 1,
  ArrowDown: 1,
  ArrowLeft: -1,
  ArrowUp: -1,
  Home: "first",
  End: "last",
};

/** `{@attach roving({ role: "radio" })}` on the element that holds the buttons. */
export function roving(options: RovingOptions): Attachment<HTMLElement> {
  const { role, select = true } = options;
  const chosenAttr = role === "tab" ? "aria-selected" : "aria-checked";
  return (node) => {
    const buttons = () =>
      [...node.querySelectorAll<HTMLElement>(`[role="${role}"]`)].filter((b) => !(b as HTMLButtonElement).disabled);

    /** Only the chosen button (or the first, with none chosen) is reached with Tab. */
    function setTabStops() {
      const all = buttons();
      const chosen = all.find((b) => b.getAttribute(chosenAttr) === "true") ?? all[0];
      for (const b of all) b.tabIndex = b === chosen ? 0 : -1;
    }

    function onKeydown(event: KeyboardEvent) {
      const move = MOVES[event.key];
      if (move === undefined || event.altKey || event.ctrlKey || event.metaKey) return;
      const all = buttons();
      const at = all.indexOf(document.activeElement as HTMLElement);
      if (at < 0) return;
      event.preventDefault();
      const next =
        move === "first" ? all[0] : move === "last" ? all[all.length - 1] : all[(at + move + all.length) % all.length];
      next.focus();
      if (select && next.getAttribute(chosenAttr) !== "true") next.click();
    }

    setTabStops();
    // Chosen from elsewhere (a click, the settings changing): the tab stop follows.
    const observer = new MutationObserver(setTabStops);
    observer.observe(node, { subtree: true, childList: true, attributes: true, attributeFilter: [chosenAttr, "disabled"] });
    node.addEventListener("keydown", onKeydown);
    return () => {
      observer.disconnect();
      node.removeEventListener("keydown", onKeydown);
    };
  };
}
