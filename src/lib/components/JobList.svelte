<script lang="ts">
  import { untrack } from "svelte";
  import type { StatusFilter } from "../bindings/StatusFilter";
  import { jobs } from "../jobs.svelte";
  import { filterText } from "../messages";
  import ErrorBox from "./ErrorBox.svelte";
  import Icon from "./Icon.svelte";
  import JobCard from "./JobCard.svelte";

  const FILTERS: StatusFilter[] = ["all", "active", "completed", "failed", "cancelled"];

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
</script>

<section class="jobs" aria-label="รายการดาวน์โหลด">
  <div class="jobs-head">
    <h2>รายการดาวน์โหลด</h2>
    <div class="bulk">
      {#if jobs.counts.running + jobs.counts.queued > 0}
        <button type="button" class="btn btn-sm btn-ghost" onclick={() => jobs.pauseAll()}>
          <Icon name="pause" size={14} /> หยุดทั้งหมด
        </button>
      {/if}
      {#if jobs.counts.paused > 0}
        <button type="button" class="btn btn-sm btn-ghost" onclick={() => jobs.resumeAll()}>
          <Icon name="play" size={14} /> ดาวน์โหลดต่อทั้งหมด ({jobs.counts.paused})
        </button>
      {/if}
      {#if finished > 0}
        <button type="button" class="btn btn-sm btn-ghost" onclick={() => jobs.clearFinished()}>
          <Icon name="trash" size={14} /> ล้างที่จบแล้ว
        </button>
      {/if}
    </div>
  </div>

  {#if jobs.counts.all > 0}
    <div class="toolbar">
      <div class="filters" role="tablist" aria-label="กรองตามสถานะ">
        {#each FILTERS as f (f)}
          <button
            type="button"
            role="tab"
            aria-selected={jobs.filter === f}
            class={["filter", { selected: jobs.filter === f }]}
            onclick={() => jobs.setFilter(f)}
          >
            {filterText[f]}
            <span class="n">{jobs.counts[f]}</span>
          </button>
        {/each}
      </div>
      <div class="search">
        <Icon name="search" size={14} class="search-icon" />
        <label for="job-search" class="sr-only">ค้นหาในประวัติ</label>
        <input
          id="job-search"
          class="input"
          type="search"
          placeholder="ค้นหาชื่อหรือลิงก์"
          autocomplete="off"
          spellcheck="false"
          bind:value={searchText}
          oninput={onSearchInput}
          onkeydown={(e) => e.key === "Escape" && clearSearch()}
        />
      </div>
    </div>
  {/if}

  {#if jobs.error}
    <ErrorBox error={jobs.error} compact />
  {/if}

  {#each jobs.items as view (view.job.id)}
    <JobCard {view} />
  {:else}
    {#if !jobs.loading}
      <p class="empty muted">
        {#if filtered}
          ไม่พบรายการที่ตรงกัน
          <button type="button" class="btn btn-sm btn-ghost" onclick={() => { clearSearch(); jobs.setFilter("all"); }}>
            ดูทั้งหมด
          </button>
        {:else}
          ยังไม่มีรายการ วางลิงก์ด้านบนเพื่อเริ่ม
        {/if}
      </p>
    {/if}
  {/each}

  {#if jobs.hasMore}
    <button type="button" class="btn more" onclick={() => jobs.loadMore()} disabled={jobs.loading}>
      {jobs.loading ? "กำลังโหลด…" : "แสดงรายการเก่ากว่านี้"}
    </button>
  {/if}
</section>

<style>
  .jobs {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }

  .jobs-head {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
    min-height: 32px;
    flex-wrap: wrap;
  }

  .jobs-head h2 {
    font-size: 15px;
    font-weight: 600;
  }

  .bulk {
    display: flex;
    gap: 2px;
    flex-wrap: wrap;
  }

  .toolbar {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 10px;
    flex-wrap: wrap;
  }

  .filters {
    display: flex;
    gap: 4px;
    flex-wrap: wrap;
  }

  .filter {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    height: 28px;
    padding: 0 10px;
    border: 1px solid var(--border);
    border-radius: 999px;
    background: var(--surface);
    font-size: 13px;
    cursor: pointer;
  }

  .filter:hover {
    border-color: var(--border-strong);
  }

  .filter.selected {
    border-color: var(--accent);
    background: var(--accent-soft);
    color: var(--accent);
    font-weight: 600;
  }

  .n {
    color: var(--muted);
    font-size: 12px;
    font-variant-numeric: tabular-nums;
  }

  .selected .n {
    color: inherit;
  }

  .search {
    position: relative;
    display: flex;
    width: 240px;
    max-width: 100%;
  }

  .search :global(.search-icon) {
    position: absolute;
    left: 10px;
    top: 50%;
    transform: translateY(-50%);
    color: var(--muted);
    pointer-events: none;
  }

  .search .input {
    flex: 1;
    height: 32px;
    padding-left: 30px;
    font-size: 13px;
  }

  .empty {
    display: flex;
    align-items: center;
    justify-content: center;
    gap: 8px;
    padding: 24px;
    border: 1px dashed var(--border-strong);
    border-radius: var(--radius);
    text-align: center;
  }

  .more {
    align-self: center;
  }
</style>
