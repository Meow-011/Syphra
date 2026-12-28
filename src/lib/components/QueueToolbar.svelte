<script lang="ts">
  // Over the queue: the status tabs, the search box and the "⋯" menu of actions
  // for the whole queue. It stays in view while the list scrolls under it.
  import { tick, untrack } from "svelte";
  import { api, toSyphraError } from "../api";
  import type { StatusFilter } from "../bindings/StatusFilter";
  import { jobs } from "../jobs.svelte";
  import { closeOnPressOutside, menuItems, moveFocusInMenu } from "../menu";
  import { filterText } from "../messages";
  import { roving } from "../roving";
  import { settings } from "../settings.svelte";
  import Icon from "./Icon.svelte";

  const FILTERS = ["all", "active", "completed", "failed"] as const satisfies StatusFilter[];
  const id = $props.id();

  // ---- the search box ----
  // Searches once typing stops for a moment, not on every key.
  let searchText = $state(jobs.search);
  let searchTimer: ReturnType<typeof setTimeout> | undefined;

  function onSearchInput() {
    clearTimeout(searchTimer);
    searchTimer = setTimeout(() => jobs.setSearch(searchText), 250);
  }

  /** Empty the box and end the search now, without waiting for typing to stop. */
  export function clearSearch() {
    searchText = "";
    clearTimeout(searchTimer);
    jobs.setSearch("");
  }

  // Follow searches set elsewhere (new downloads clear it, "Show" looks up a link).
  // Only a change of the store's search re-runs this, never typing in the box.
  $effect(() => {
    const search = jobs.search;
    untrack(() => {
      if (searchText !== search) {
        searchText = search;
        clearTimeout(searchTimer);
      }
    });
  });

  // ---- the "⋯" menu ----
  const finished = $derived(jobs.counts.completed + jobs.counts.failed + jobs.counts.cancelled);
  let menuOpen = $state(false);
  let menuButton = $state<HTMLButtonElement>();
  let menu = $state<HTMLDivElement>();

  async function openMenu() {
    menuOpen = true;
    await tick();
    menuItems(menu)[0]?.focus();
  }

  function closeMenu(refocus: boolean) {
    if (!menuOpen) return;
    menuOpen = false;
    if (refocus) menuButton?.focus();
  }

  function onMenuKey(event: KeyboardEvent) {
    if (event.key === "Tab") {
      closeMenu(false);
      return;
    }
    if (event.key === "Escape") closeMenu(true);
    else if (!moveFocusInMenu(event, menuItems(menu))) return;
    event.preventDefault();
  }

  $effect(() => {
    if (!menuOpen) return;
    return closeOnPressOutside(() => [menu, menuButton], () => closeMenu(false));
  });

  function run(action: () => unknown) {
    closeMenu(true);
    void action();
  }

  async function openDownloads() {
    try {
      await api.openFolder(settings.destDir);
    } catch (error) {
      jobs.error = toSyphraError(error);
    }
  }
</script>

<div class="toolbar">
  <div class="tabs" role="tablist" aria-label="Filter by status" {@attach roving({ role: "tab" })}>
    {#each FILTERS as f (f)}
      <button
        type="button"
        role="tab"
        aria-selected={jobs.filter === f}
        class={["tab", { selected: jobs.filter === f }]}
        onclick={() => jobs.setFilter(f)}
      >
        {filterText[f]}
        <span class="n num">{jobs.counts[f]}</span>
      </button>
    {/each}
  </div>
  <span class="spacer"></span>
  <div class="search">
    <Icon name="search" size={14} class="search-icon" />
    <label for="{id}-search" class="sr-only">Search the queue and history</label>
    <input
      id="{id}-search"
      class="queue-search"
      type="search"
      placeholder="Search titles or links"
      autocomplete="off"
      spellcheck="false"
      bind:value={searchText}
      oninput={onSearchInput}
      onkeydown={(e) => e.key === "Escape" && clearSearch()}
    />
  </div>
  <div class="menu-wrap">
    <button
      type="button"
      class="btn btn-ghost btn-icon btn-sm more"
      bind:this={menuButton}
      aria-label="Queue actions"
      title="Queue actions"
      aria-haspopup="menu"
      aria-expanded={menuOpen}
      aria-controls={menuOpen ? `${id}-menu` : undefined}
      onclick={() => (menuOpen ? closeMenu(true) : openMenu())}
    >
      <Icon name="more" size={18} />
    </button>
    {#if menuOpen}
      <div id="{id}-menu" class="menu" role="menu" tabindex="-1" aria-label="Queue actions" bind:this={menu} onkeydown={onMenuKey}>
        <button
          type="button"
          role="menuitem"
          disabled={jobs.counts.running + jobs.counts.queued === 0}
          onclick={() => run(() => jobs.pauseAll())}
        >
          <Icon name="pause" size={15} /> Pause all
        </button>
        <button type="button" role="menuitem" disabled={jobs.counts.paused === 0} onclick={() => run(() => jobs.resumeAll())}>
          <Icon name="play" size={15} /> Resume all
          {#if jobs.counts.paused > 0}<span class="num muted">({jobs.counts.paused})</span>{/if}
        </button>
        <button type="button" role="menuitem" disabled={jobs.counts.failed === 0} onclick={() => run(() => jobs.retryFailed())}>
          <Icon name="retry" size={15} /> Retry failed
          {#if jobs.counts.failed > 0}<span class="num muted">({jobs.counts.failed})</span>{/if}
        </button>
        <button type="button" role="menuitem" disabled={finished === 0} onclick={() => run(() => jobs.clearFinished())}>
          <Icon name="trash" size={15} /> Clear finished
        </button>
        <div class="sep" role="separator"></div>
        <button type="button" role="menuitem" disabled={!settings.destDir} onclick={() => run(openDownloads)}>
          <Icon name="folderOpen" size={15} /> Open download folder
        </button>
      </div>
    {/if}
  </div>
</div>

<style>
  .toolbar {
    position: sticky;
    top: 0;
    z-index: 5;
    display: flex;
    align-items: flex-end;
    gap: 12px;
    border-bottom: 1px solid var(--hairline);
    background: var(--bg);
  }

  .tabs {
    display: flex;
    gap: 20px;
    min-width: 0;
    overflow-x: auto;
    scrollbar-width: none;
  }

  .tab {
    flex: none;
    display: inline-flex;
    align-items: center;
    gap: 7px;
    height: 38px;
    margin-bottom: -1px;
    padding: 0 2px;
    border: 0;
    border-bottom: 2px solid transparent;
    background: transparent;
    color: var(--muted);
    font-size: 13px;
    cursor: pointer;
    transition:
      color 0.12s,
      border-color 0.12s;
  }

  .tab:hover {
    color: var(--text);
  }

  .tab.selected {
    border-bottom-color: var(--accent);
    color: var(--text);
    font-weight: 600;
  }

  .tab.selected .n {
    color: var(--muted);
    font-weight: 500;
  }

  .tab:focus-visible {
    outline-offset: -2px;
  }

  .search {
    position: relative;
    flex: none;
    display: flex;
    align-items: center;
    width: 210px;
    height: 32px;
    margin-bottom: 6px;
    border: 1px solid var(--border);
    border-radius: var(--radius-sm);
    background: var(--surface);
  }

  .search:focus-within {
    border-color: var(--border-hover);
  }

  .search :global(.search-icon) {
    position: absolute;
    left: 10px;
    color: var(--subtle);
    pointer-events: none;
  }

  .search input {
    flex: 1;
    min-width: 0;
    height: 100%;
    padding: 0 10px 0 31px;
    border: 0;
    border-radius: inherit;
    background: transparent;
    font-size: 13px;
  }

  .search input:focus-visible {
    outline: none;
  }

  .search input::placeholder {
    color: var(--subtle);
  }

  .menu-wrap {
    position: relative;
    flex: none;
    margin-bottom: 6px;
  }

  .more {
    color: var(--muted);
  }

  .menu {
    position: absolute;
    top: calc(100% + 4px);
    right: 0;
    z-index: 30;
    min-width: 240px;
    padding: 4px;
    border: 1px solid var(--border-strong);
    border-radius: 9px;
    background: var(--menu);
    display: flex;
    flex-direction: column;
    outline: none;
  }

  .menu button {
    display: flex;
    align-items: center;
    gap: 10px;
    height: 34px;
    padding: 0 10px;
    border: 0;
    border-radius: var(--radius-xs);
    background: transparent;
    font-size: 13px;
    text-align: left;
    white-space: nowrap;
    cursor: pointer;
  }

  .menu button :global(svg) {
    color: var(--muted);
  }

  .menu button:hover:not(:disabled),
  .menu button:focus-visible {
    background: var(--field-hover);
    outline: none;
  }

  .menu button:disabled {
    color: var(--disabled-text);
    cursor: default;
  }

  .menu button:disabled :global(svg) {
    color: var(--disabled-text);
  }

  .sep {
    height: 1px;
    margin: 4px 6px;
    background: var(--divider);
  }
</style>
