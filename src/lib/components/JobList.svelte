<script lang="ts">
  import { tick, untrack } from "svelte";
  import { api, toSyphraError } from "../api";
  import type { StatusFilter } from "../bindings/StatusFilter";
  import { jobs } from "../jobs.svelte";
  import { filterText } from "../messages";
  import { settings } from "../settings.svelte";
  import ErrorBox from "./ErrorBox.svelte";
  import Icon from "./Icon.svelte";
  import JobCard from "./JobCard.svelte";

  const FILTERS: StatusFilter[] = ["all", "active", "completed", "failed"];
  const id = $props.id();

  let searchText = $state(jobs.search);
  let searchTimer: ReturnType<typeof setTimeout> | undefined;

  function onSearchInput() {
    clearTimeout(searchTimer);
    searchTimer = setTimeout(() => jobs.setSearch(searchText), 250);
  }

  function clearSearch() {
    searchText = "";
    clearTimeout(searchTimer);
    jobs.setSearch("");
  }

  // Follow resets made elsewhere (new downloads clear the search to show them).
  // Only a change of the store's search re-runs this, never typing in the box.
  $effect(() => {
    if (jobs.search !== "") return;
    untrack(() => {
      if (searchText !== "") {
        searchText = "";
        clearTimeout(searchTimer);
      }
    });
  });

  const finished = $derived(jobs.counts.completed + jobs.counts.failed + jobs.counts.cancelled);
  const filtered = $derived(jobs.filter !== "all" || jobs.search.trim() !== "");

  // ---- the "⋯" menu ----
  let menuOpen = $state(false);
  let menuButton = $state<HTMLButtonElement>();
  let menu = $state<HTMLDivElement>();

  function menuItems(): HTMLButtonElement[] {
    return [...(menu?.querySelectorAll<HTMLButtonElement>('[role="menuitem"]:not(:disabled)') ?? [])];
  }

  async function openMenu() {
    menuOpen = true;
    await tick();
    menuItems()[0]?.focus();
  }

  function closeMenu(refocus: boolean) {
    if (!menuOpen) return;
    menuOpen = false;
    if (refocus) menuButton?.focus();
  }

  function onMenuKey(event: KeyboardEvent) {
    const items = menuItems();
    const at = items.indexOf(document.activeElement as HTMLButtonElement);
    const move = (to: number) => items[(to + items.length) % items.length]?.focus();
    switch (event.key) {
      case "ArrowDown":
        move(at + 1);
        break;
      case "ArrowUp":
        move(at - 1);
        break;
      case "Home":
        move(0);
        break;
      case "End":
        move(items.length - 1);
        break;
      case "Escape":
        closeMenu(true);
        break;
      case "Tab":
        closeMenu(false);
        return;
      default:
        return;
    }
    event.preventDefault();
  }

  $effect(() => {
    if (!menuOpen) return;
    const onPointerDown = (event: PointerEvent) => {
      const target = event.target as Node;
      if (!menu?.contains(target) && !menuButton?.contains(target)) closeMenu(false);
    };
    document.addEventListener("pointerdown", onPointerDown, true);
    return () => document.removeEventListener("pointerdown", onPointerDown, true);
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

<section class="jobs" aria-labelledby="{id}-title">
  <h2 id="{id}-title" class="sr-only">Download queue and history</h2>

  {#if jobs.counts.all > 0}
    <div class="toolbar">
      <div class="tabs" role="tablist" aria-label="Filter by status">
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
            <button
              type="button"
              role="menuitem"
              disabled={jobs.counts.paused === 0}
              onclick={() => run(() => jobs.resumeAll())}
            >
              <Icon name="play" size={15} /> Resume all
              {#if jobs.counts.paused > 0}<span class="num muted">({jobs.counts.paused})</span>{/if}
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
  {/if}

  {#if jobs.error}
    <ErrorBox error={jobs.error} variant="compact" />
  {/if}

  {#if jobs.items.length}
    <div class="rows">
      {#each jobs.items as view (view.job.id)}
        <JobCard {view} />
      {/each}
    </div>
  {:else if !jobs.loading}
    {#if filtered && jobs.counts.all > 0}
      <div class="empty">
        <p>No matching downloads</p>
        <button
          type="button"
          class="btn btn-xs"
          onclick={() => {
            clearSearch();
            jobs.setFilter("all");
          }}
        >
          Show all
        </button>
      </div>
    {:else}
      <div class="empty">
        <span class="empty-icon"><Icon name="inbox" size={22} /></span>
        <p class="strong">No downloads yet</p>
        <p class="muted">Paste a link, or drag one in from your browser. Several links at once work too.</p>
        <p class="muted small"><Icon name="shield" size={13} /> Only download content you have the right to download.</p>
      </div>
    {/if}
  {/if}

  {#if jobs.hasMore}
    <button type="button" class="btn btn-sm load-more" onclick={() => jobs.loadMore()} disabled={jobs.loading}>
      {jobs.loading ? "Loading…" : "Show older downloads"}
    </button>
  {/if}
</section>

<style>
  .jobs {
    display: flex;
    flex-direction: column;
    gap: 10px;
    /* Set by the page when the list has a column of its own. */
    padding-top: var(--queue-top, 0px);
  }

  /* Tabs and search stay in view while the list scrolls under them. */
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

  .spacer {
    flex: 1;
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

  .rows {
    border: 1px solid var(--hairline);
    border-radius: var(--radius-lg);
    background: var(--surface);
    overflow: hidden;
  }

  .empty {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 4px;
    padding: 32px 24px;
    border: 1px solid var(--hairline);
    border-radius: var(--radius-lg);
    background: var(--surface);
    text-align: center;
  }

  .empty-icon {
    display: grid;
    place-items: center;
    width: 44px;
    height: 44px;
    margin-bottom: 6px;
    border-radius: var(--radius);
    background: var(--field);
    color: var(--muted);
  }

  .strong {
    font-weight: 600;
  }

  .small {
    display: flex;
    align-items: center;
    gap: 6px;
    margin-top: 6px;
    font-size: 12.5px;
  }

  .load-more {
    align-self: center;
  }
</style>
