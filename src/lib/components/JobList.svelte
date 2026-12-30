<script lang="ts">
  // The download queue and history: the rows of the open tab, the keys that move
  // between them, and their right-click menu.
  import type { JobView } from "../bindings/JobView";
  import { contextMenu } from "../contextmenu.svelte";
  import { formatCount } from "../format";
  import { jobMenu } from "../jobmenu";
  import { byDay, jobs, rowActions } from "../jobs.svelte";
  import ErrorBox from "./ErrorBox.svelte";
  import JobCard from "./JobCard.svelte";
  import QueueToolbar from "./QueueToolbar.svelte";
  import QueueWelcome from "./QueueWelcome.svelte";

  const id = $props.id();

  let section = $state<HTMLElement>();
  let toolbar = $state<ReturnType<typeof QueueToolbar>>();

  const filtered = $derived(jobs.filter !== "all" || jobs.search.trim() !== "");
  /** Both groups on one tab: each gets a heading. */
  const grouped = $derived(jobs.filter === "all" && jobs.active.length > 0 && jobs.finished.length > 0);

  /** Read again each minute, so the day groups move on at midnight. */
  let now = $state(Date.now());
  $effect(() => {
    const timer = setInterval(() => (now = Date.now()), 60_000);
    return () => clearInterval(timer);
  });
  /** Finished downloads in Today, Yesterday and Earlier. */
  const days = $derived(byDay(jobs.finished, now));
  /** Day headings, when there's more than one group to tell apart. */
  const dayHeadings = $derived(grouped || days.length > 1);
  const notListed = $derived(jobs.search.trim() ? 0 : Math.max(0, jobs.counts.active - jobs.active.length));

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
    // What its buttons and menu offer too.
    const actions = rowActions(view, {
      position: jobs.positions.get(view.job.id),
      stopping: jobs.stopping[view.job.id],
    });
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
        // A live recording says how to end it instead (jobs.pause).
        if (actions.toggle?.action === "resume") void jobs.resume(view);
        else if (actions.toggle) void jobs.pause(view);
        else return;
        break;
      case "Enter":
        if (actions.open) void jobs.open(view);
        else return;
        break;
      case "Delete":
        if (actions.cancel) jobs.requestCancel(view);
        else if (actions.remove) removeRow(view, row);
        break;
      default:
        return;
    }
    event.preventDefault();
  }

  // ---- keeping the focus in the queue ----

  /** A row's id and the rows around it, for when it goes. */
  type Place = { id: string; neighbours: string[] };

  function placeOf(row: HTMLElement): Place | null {
    const id = row.dataset.id;
    if (!id) return null;
    const all = rows();
    const at = all.indexOf(row);
    const neighbours = [all[at + 1], all[at - 1]].flatMap((r) => (r?.dataset.id ? [r.dataset.id] : []));
    return { id, neighbours };
  }

  /** The row whose button was just used. The button can lose the focus before
   *  the list changes: Pause is disabled while the download stops. */
  let pressed: (Place & { until: number }) | null = null;
  /** The row the focus was in just before the list changed. */
  let before: Place | null = null;

  function onClick(event: MouseEvent) {
    const row = (event.target as HTMLElement).closest("button")?.closest<HTMLElement>("article.job");
    const place = row ? placeOf(row) : null;
    pressed = place ? { ...place, until: Date.now() + 5000 } : null;
  }

  /** A click anywhere else means the focus is meant to go there. */
  function forgetPress(event: PointerEvent) {
    const row = (event.target as Element | null)?.closest?.<HTMLElement>("article.job");
    if (pressed && row?.dataset.id !== pressed.id) pressed = null;
  }

  $effect.pre(() => {
    void jobs.items;
    const row = document.activeElement?.closest<HTMLElement>("article.job");
    before = row && section?.contains(row) ? placeOf(row) : null;
  });

  // A row that moves to the other group (Retry, or a download that ends) is made
  // anew, and a removed one is gone, along with the focus: it would fall back to
  // the page, and Tab would start again from the top. It goes to the same row
  // instead, or to one next to it, unless it went somewhere else meanwhile.
  $effect(() => {
    void jobs.items;
    const recent = pressed && Date.now() < pressed.until ? pressed : null;
    const place = before ?? recent;
    before = null;
    const active = document.activeElement;
    if (!place || (active && active !== document.body)) return;
    pressed = null;
    const find = (id: string) => section?.querySelector<HTMLElement>(`article.job[data-id="${CSS.escape(id)}"]`);
    focusRow(find(place.id) ?? place.neighbours.map(find).find((r) => r != null) ?? undefined);
  });

  // ---- the right-click menu of a row ----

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
    contextMenu.show(x, y, jobMenu(view, row, () => removeRow(view, row)), view.job.title, row);
  }
</script>

<svelte:window onpointerdown={forgetPress} />

<!-- Keys and right-clicks on the rows are handled here, for all of them at once. -->
<!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
<section
  class="jobs"
  aria-labelledby="{id}-title"
  bind:this={section}
  onkeydown={onRowKey}
  onclick={onClick}
  onfocusin={onFocusIn}
  oncontextmenu={onContextMenu}
>
  <h2 id="{id}-title" class="sr-only">Download queue and history</h2>

  {#if jobs.counts.all > 0}
    <QueueToolbar bind:this={toolbar} />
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
          {notListed ? `${formatCount(notListed)} more waiting` : "More downloads are waiting"}
        </p>
      {/if}
    {/if}
    {#each days as day (day.key)}
      {#if dayHeadings}<h3 class="group">{day.label}</h3>{/if}
      <div class="rows">
        {#each day.views as view (view.job.id)}
          <JobCard {view} tabbable={view.job.id === tabId} />
        {/each}
      </div>
    {/each}
  {:else if !jobs.loading}
    {#if filtered && jobs.counts.all > 0}
      <div class="empty">
        <p>No matching downloads</p>
        <button
          type="button"
          class="btn btn-xs"
          onclick={() => {
            toolbar?.clearSearch();
            jobs.setFilter("all");
          }}
        >
          Show all
        </button>
      </div>
    {:else}
      <QueueWelcome />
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

  /* "Active" over the queue on the All tab, and "Today", "Yesterday" or "Earlier"
     over the finished downloads. The rows under them sit straight on the page,
     with no box around them (JobCard.svelte). */
  .group {
    margin: 4px 0 -4px;
    color: var(--muted);
    font-size: 12px;
    font-weight: 600;
    letter-spacing: 0.02em;
  }

  .more-waiting {
    margin-top: -4px;
    font-size: 12.5px;
  }

  .empty {
    display: flex;
    flex-direction: column;
    align-items: center;
    gap: 4px;
    padding: 32px 24px;
    text-align: center;
  }

  .load-more {
    align-self: center;
  }
</style>
