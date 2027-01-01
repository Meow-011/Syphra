<script lang="ts">
  import { tick } from "svelte";
  import { contextMenu, type MenuItem } from "../contextmenu.svelte";
  import { closeOnPressOutside, menuItems, moveFocusInMenu } from "../menu";
  import Icon from "./Icon.svelte";

  const EDGE = 6;

  let menu = $state<HTMLDivElement>();
  let left = $state(0);
  let top = $state(0);
  let placed = $state(false);

  const current = $derived(contextMenu.current);

  // Placed after it is drawn (its size is known then), kept inside the window,
  // and opened upwards or leftwards where there isn't room.
  $effect(() => {
    const open = current;
    placed = false;
    if (!open) return;
    left = open.x;
    top = open.y;
    void (async () => {
      await tick();
      if (!menu || contextMenu.current !== open) return;
      const { width, height } = menu.getBoundingClientRect();
      left = Math.max(EDGE, Math.min(open.x, innerWidth - width - EDGE));
      top = open.y + height + EDGE > innerHeight ? Math.max(EDGE, open.y - height) : open.y;
      placed = true;
      // Unseen until placed, but never `visibility: hidden`: that can't take the focus.
      menuItems(menu)[0]?.focus({ preventScroll: true });
    })();
  });

  // Anything else closes it: a click elsewhere, scrolling, resizing, leaving the window.
  $effect(() => {
    if (!current) return;
    const close = () => contextMenu.close(false);
    const stopPress = closeOnPressOutside(() => [menu], close);
    window.addEventListener("scroll", onScroll, true);
    window.addEventListener("resize", close);
    window.addEventListener("blur", close);
    return () => {
      stopPress();
      window.removeEventListener("scroll", onScroll, true);
      window.removeEventListener("resize", close);
      window.removeEventListener("blur", close);
    };
  });

  /** Scrolling moves what the menu was opened on, but a text field only scrolls
   *  its own text. The link box does, back to the start of a long link, when a
   *  right-click on a row takes the focus from it, and that scroll comes after
   *  the menu has opened where the press opens it (macOS and Linux). */
  function onScroll(event: Event) {
    const { target } = event;
    if (target instanceof HTMLInputElement || target instanceof HTMLTextAreaElement) return;
    contextMenu.close(false);
  }

  function onKey(event: KeyboardEvent) {
    if (event.key === "Escape" || event.key === "Tab") contextMenu.close(true);
    else if (!moveFocusInMenu(event, menuItems(menu))) return;
    event.preventDefault();
    event.stopPropagation();
  }

  function choose(item: MenuItem) {
    contextMenu.close(true);
    void item.run();
  }
</script>

{#if current}
  <div
    class="context-menu"
    role="menu"
    tabindex="-1"
    aria-label={current.label}
    bind:this={menu}
    style:left="{left}px"
    style:top="{top}px"
    style:opacity={placed ? null : "0"}
    style:pointer-events={placed ? null : "none"}
    onkeydown={onKey}
    oncontextmenu={(e) => e.preventDefault()}
    onmousedown={(e) => e.preventDefault()}
  >
    {#each current.items as item, i (i)}
      {#if item.group && i > 0}
        <div class="sep" role="separator"></div>
      {/if}
      <button type="button" role="menuitem" disabled={item.disabled} onclick={() => choose(item)}>
        <span class="icon">{#if item.icon}<Icon name={item.icon} size={15} />{/if}</span>
        <span class="label">{item.label}</span>
        {#if item.keys}<span class="keys">{item.keys}</span>{/if}
      </button>
    {/each}
  </div>
{/if}

<style>
  .context-menu {
    position: fixed;
    z-index: 60;
    min-width: 220px;
    max-width: 320px;
    padding: 4px;
    border: 1px solid var(--border-strong);
    border-radius: 9px;
    background: var(--menu);
    display: flex;
    flex-direction: column;
    outline: none;
  }

  button {
    display: flex;
    align-items: center;
    gap: 10px;
    height: 32px;
    padding: 0 10px;
    border: 0;
    border-radius: var(--radius-xs);
    background: transparent;
    font-size: 13px;
    text-align: left;
    white-space: nowrap;
    cursor: pointer;
  }

  .icon {
    flex: none;
    display: inline-flex;
    width: 15px;
    color: var(--muted);
  }

  .label {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .keys {
    flex: none;
    padding-left: 16px;
    color: var(--subtle);
    font-size: 12px;
  }

  button:hover:not(:disabled),
  button:focus-visible {
    background: var(--field-hover);
    outline: none;
  }

  button:disabled {
    color: var(--disabled-text);
    cursor: default;
  }

  button:disabled .icon {
    color: var(--disabled-text);
  }

  .sep {
    height: 1px;
    margin: 4px 6px;
    background: var(--divider);
  }
</style>
