// What Syphra's pop-up menus and lists share: a press elsewhere closes them, and
// in a menu the arrow keys move the focus from item to item.

/** Calls `close` when the pointer is pressed outside every node `inside` gives.
 *  Returns the cleanup, for an `$effect` to return. */
export function closeOnPressOutside(inside: () => (Node | null | undefined)[], close: () => void): () => void {
  const onPointerDown = (event: PointerEvent) => {
    const target = event.target as Node;
    if (!inside().some((node) => node?.contains(target))) close();
  };
  document.addEventListener("pointerdown", onPointerDown, true);
  return () => document.removeEventListener("pointerdown", onPointerDown, true);
}

/** Moves the focus among `items` for the arrow keys, Home and End, going round at
 *  the ends. Returns false, doing nothing, for any other key. */
export function moveFocusInMenu(event: KeyboardEvent, items: HTMLElement[]): boolean {
  const at = items.indexOf(document.activeElement as HTMLElement);
  let to: number;
  switch (event.key) {
    case "ArrowDown":
      to = at + 1;
      break;
    case "ArrowUp":
      to = at - 1;
      break;
    case "Home":
      to = 0;
      break;
    case "End":
      to = items.length - 1;
      break;
    default:
      return false;
  }
  items[(to + items.length) % items.length]?.focus();
  return true;
}

/** The enabled items of a menu, in order. */
export function menuItems(menu: HTMLElement | undefined): HTMLButtonElement[] {
  return [...(menu?.querySelectorAll<HTMLButtonElement>('[role="menuitem"]:not(:disabled)') ?? [])];
}
