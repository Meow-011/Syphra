<script lang="ts">
  import { tick, untrack } from "svelte";
  import noDownloadsArt from "../../assets/brand/Syphra-No-downloads.svg";
  import { api, toSyphraError } from "../api";
  import type { JobView } from "../bindings/JobView";
  import type { StatusFilter } from "../bindings/StatusFilter";
  import { contextMenu, type MenuItem } from "../contextmenu.svelte";
  import { isActive, jobs } from "../jobs.svelte";
  import { filterText } from "../messages";
  import { settings } from "../settings.svelte";
  import { tools } from "../tools.svelte";
  import ErrorBox from "./ErrorBox.svelte";
  import Icon from "./Icon.svelte";
  import JobCard from "./JobCard.svelte";

  const FILTERS = ["all", "active", "completed", "failed"] as const satisfies StatusFilter[];
  const id = $props.id();

  let section = $state<HTMLElement>();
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

  const finished = $derived(jobs.counts.completed + jobs.counts.failed + jobs.counts.cancelled);
  const filtered = $derived(jobs.filter !== "all" || jobs.search.trim() !== "");
  /** Both groups on one tab: each gets a heading. */
  const grouped = $derived(jobs.filter === "all" && jobs.active.length > 0 && jobs.finished.length > 0);
  const notListed = $derived(jobs.search.trim() ? 0 : Math.max(0, jobs.counts.active - jobs.active.length));
  const mod = $derived(tools.os === "macos" ? "⌘" : "Ctrl");

  // ---- the rows and the keyboard ----

  /** The row Tab reaches; the arrow keys move between rows from there. */
  let focusId = $state<string | null>(null);
  const tabId = $derived(
    focusId && jobs.items.some((v) => v.job.id === focusId) ? focusId : (jobs.items[0]?.job.id ?? null),
  );

  function rows(): HTMLElement[] {
    return [...(section?.querySelectorAll<HTMLElement>("article.job") ?? [])];
  }

  function focusRow(row: HTMLElement | undefined) {
    if (!row) return;
    focusId = row.dataset.id ?? null;
    row.focus({ preventScroll: true });
    row.scrollIntoView({ block: "nearest" });
  }

  function onFocusIn(event: FocusEvent) {
    const row = (event.target as HTMLElement).closest<HTMLElement>("article.job");
    if (row?.dataset.id) focusId = row.dataset.id;
  }

  /** Remove a finished row, moving the focus to the next one first. */
  function removeRow(view: JobView, row: HTMLElement | null) {
    if (row && row === document.activeElement) {
      const all = rows();
      const at = all.indexOf(row);
      focusRow(all[at + 1] ?? all[at - 1]);
    }
    void jobs.remove(view);
  }

  function onRowKey(event: KeyboardEvent) {
    const row = event.target as HTMLElement;
    // Keys pressed on a button inside a row are the button's own.
    if (!row.matches("article.job") || event.altKey || event.ctrlKey || event.metaKey) return;
    const view = jobs.find(row.dataset.id ?? "");
    if (!view) return;
    const all = rows();
    const at = all.indexOf(row);
    const status = view.job.status;
    switch (event.key) {
      case "ArrowDown":
        focusRow(all[at + 1]);
        break;
      case "ArrowUp":
        focusRow(all[at - 1]);
        break;
      case "Home":
        focusRow(all[0]);
        break;
      case "End":
        focusRow(all.at(-1));
        break;
      case " ":
        if (status === "running" || status === "queued") void jobs.pause(view);
        else if (status === "paused") void jobs.resume(view);
        else return;
        break;
      case "Enter":
        if (status === "completed" && view.fileExists !== false) void jobs.open(view);
        else return;
        break;
      case "Delete":
        if (isActive(view.job)) jobs.requestCancel(view);
        else removeRow(view, row);
        break;
      default:
        return;
    }
    event.preventDefault();
  }

  // ---- the right-click menu of a row ----

  /** The text selected inside `row`, if any. */
  function selectionIn(row: HTMLElement): string {
    const selection = window.getSelection();
    const text = selection?.toString() ?? "";
    return text.trim() && selection?.anchorNode && row.contains(selection.anchorNode) ? text : "";
  }

  function menuFor(view: JobView, row: HTMLElement): MenuItem[] {
    const job = view.job;
    const items: MenuItem[] = [];
    const add = (item: MenuItem) => items.push(item);
    const selected = selectionIn(row);
    if (selected) add({ label: "Copy", icon: "copy", keys: `${mod}+C`, run: () => copyText(selected) });
    const position = jobs.positions.get(job.id);
    const stopping = jobs.stopping[job.id];
    switch (job.status) {
      case "completed":
        if (view.fileExists !== false) {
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
        add({ label: "Retry", icon: "retry", group: true, run: () => jobs.retry(view) });
    }
    add({ label: "Copy link", icon: "link", group: true, run: () => jobs.copyLink(view) });
    add({ label: "Open web page", icon: "external", run: () => jobs.openPage(view) });
    if (isActive(job)) {
      add({
        label: "Cancel download",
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
      add({
        label: "Remove from list",
        icon: "trash",
        keys: "Del",
        group: job.status !== "completed",
        run: () => removeRow(view, row),
      });
    }
    return items;
  }

  function onContextMenu(event: MouseEvent) {
    const row = (event.target as HTMLElement).closest<HTMLElement>("article.job");
    const view = row && jobs.find(row.dataset.id ?? "");
    if (!row || !view) return;
    event.preventDefault();
    let { clientX: x, clientY: y } = event;
    // Opened from the keyboard (the menu key, Shift+F10): at the row.
    if (event.button !== 2) {
      const box = row.getBoundingClientRect();
      x = box.left + 32;
      y = box.top + Math.min(box.height, 44);
    }
    focusId = view.job.id;
    if (document.activeElement !== row && !row.contains(document.activeElement)) row.focus({ preventScroll: true });
    contextMenu.show(x, y, menuFor(view, row), view.job.title, row);
  }

  async function copyText(text: string) {
    try {
      await navigator.clipboard.writeText(text);
    } catch {
      document.execCommand("copy");
    }
  }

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

<!-- Keys and right-clicks on the rows are handled here, for all of them at once. -->
<!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
<section
  class="jobs"
  aria-labelledby="{id}-title"
  bind:this={section}
  onkeydown={onRowKey}
  onfocusin={onFocusIn}
  oncontextmenu={onContextMenu}
>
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
            <button
              type="button"
              role="menuitem"
              disabled={jobs.counts.paused === 0}
              onclick={() => run(() => jobs.resumeAll())}
            >
              <Icon name="play" size={15} /> Resume all
              {#if jobs.counts.paused > 0}<span class="num muted">({jobs.counts.paused})</span>{/if}
            </button>
            <button
              type="button"
              role="menuitem"
              disabled={jobs.counts.failed === 0}
              onclick={() => run(() => jobs.retryFailed())}
            >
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
  {/if}

  {#if jobs.error}
    <ErrorBox error={jobs.error} variant="compact" />
  {/if}

  {#if jobs.items.length}
    {#if jobs.active.length}
      {#if grouped}<h3 class="group">Active</h3>{/if}
      <div class="rows">
        {#each jobs.active as view (view.job.id)}
          <JobCard {view} position={jobs.positions.get(view.job.id) ?? null} tabbable={view.job.id === tabId} />
        {/each}
      </div>
      {#if jobs.activeMore}
        <p class="more-waiting muted">
          {notListed ? `${notListed.toLocaleString("en")} more waiting` : "More downloads are waiting"}
        </p>
      {/if}
    {/if}
    {#if jobs.finished.length}
      {#if grouped}<h3 class="group">Finished</h3>{/if}
      <div class="rows">
        {#each jobs.finished as view (view.job.id)}
          <JobCard {view} tabbable={view.job.id === tabId} />
        {/each}
      </div>
    {/if}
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
      <div class="welcome">
        <!-- Not draggable: dropped on the window, its address would be taken for a link. -->
        <img class="welcome-art" src={noDownloadsArt} alt="" width="1500" height="1500" draggable="false" />
        <p class="welcome-title">No downloads yet</p>
        <p class="welcome-text">Downloads you start show up here, with their progress.</p>
        <!-- Wide windows have the how-to beside the list instead. -->
        <p class="welcome-text narrow-only">Paste a link above, or drag one in from your browser.</p>
        <!-- Only while the status bar has no room for its own. -->
        <p class="welcome-rights"><Icon name="shield" size={13} /> Download only what you have the rights to</p>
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
    /* Fills that column, so an empty list can put its picture in the middle.
       Under the link box the page's height is open, and this does nothing. */
    min-height: 100%;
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

  /* "Active" over the queue and "Finished" over the rest, on the All tab. */
  .group {
    margin: 4px 2px -4px;
    color: var(--muted);
    font-size: 12px;
    font-weight: 600;
    letter-spacing: 0.02em;
  }

  .more-waiting {
    margin-top: -4px;
    padding-left: 2px;
    font-size: 12.5px;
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

  /* Nothing downloaded yet: the picture straight on the page, no box, like the
     link column beside it. */
  .welcome {
    flex: 1;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 6px;
    /* More room below than above: the middle of the column reads a little low. */
    padding: 24px 24px 56px;
    text-align: center;
  }

  .welcome-art {
    display: block;
    width: min(260px, 70%);
    height: auto;
    margin-bottom: 12px;
    user-select: none;
  }

  .welcome-title {
    font-size: 16px;
    font-weight: 600;
  }

  .welcome-text {
    max-width: 360px;
    color: var(--muted);
    font-size: 13.5px;
    line-height: 1.5;
  }

  .welcome-rights {
    display: none;
    align-items: center;
    gap: 6px;
    margin-top: 10px;
    color: var(--subtle);
    font-size: 12.5px;
  }

  .welcome-rights :global(svg) {
    flex: none;
  }

  /* The page's wide layout (the same width as in App.svelte). */
  @media (min-width: 1200px) {
    .narrow-only {
      display: none;
    }
  }

  /* The status bar drops its rights reminder at this width (StatusBar.svelte). */
  @media (max-width: 1100px) {
    .welcome-rights {
      display: flex;
    }
  }

  .load-more {
    align-self: center;
  }
</style>
