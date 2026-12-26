<script lang="ts">
  import { SvelteSet } from "svelte/reactivity";
  import type { PlaylistSummary } from "../bindings/PlaylistSummary";
  import { formatClock } from "../format";
  import Icon from "./Icon.svelte";

  let {
    playlist,
    selected,
  }: {
    playlist: PlaylistSummary;
    /** Indices (PlaylistEntry.index) of the chosen entries; owned by the parent. */
    selected: SvelteSet<number>;
  } = $props();

  const STEP = 200;
  let shown = $state(STEP);
  let lastClicked: number | null = null;

  const available = $derived(playlist.entries.filter((e) => e.available));
  const unavailableCount = $derived(playlist.entries.length - available.length);
  const visible = $derived(playlist.entries.slice(0, shown));
  const allSelected = $derived(available.length > 0 && selected.size === available.length);

  function selectAll() {
    for (const e of available) selected.add(e.index);
  }

  function selectNone() {
    selected.clear();
  }

  function toggle(index: number, event: MouseEvent) {
    // Shift-click selects (or clears) the whole range from the last click.
    if (event.shiftKey && lastClicked != null) {
      const [from, to] = [Math.min(lastClicked, index), Math.max(lastClicked, index)];
      const turnOn = !selected.has(index);
      for (const e of available) {
        if (e.index >= from && e.index <= to) {
          if (turnOn) selected.add(e.index);
          else selected.delete(e.index);
        }
      }
    } else if (selected.has(index)) {
      selected.delete(index);
    } else {
      selected.add(index);
    }
    lastClicked = index;
  }

  const totalDuration = $derived(
    available
      .filter((e) => selected.has(e.index))
      .reduce((sum, e) => sum + (e.duration ?? 0), 0),
  );
</script>

<div class="playlist">
  <div class="head">
    <div class="icon"><Icon name="list" size={22} /></div>
    <div class="meta">
      <h2 class="title" title={playlist.title ?? ""}>{playlist.title ?? "เพลย์ลิสต์"}</h2>
      <p class="muted">
        {playlist.channel ? `${playlist.channel} · ` : ""}{playlist.count ?? playlist.entries.length} รายการ
        {#if unavailableCount}· ไม่พร้อมใช้งาน {unavailableCount}{/if}
      </p>
    </div>
  </div>

  {#if playlist.truncated}
    <p class="note">เพลย์ลิสต์นี้ยาวมาก แสดงเฉพาะ {playlist.entries.length.toLocaleString()} รายการแรก</p>
  {/if}

  <div class="toolbar">
    <span class="count">
      เลือกแล้ว <strong>{selected.size}</strong> / {available.length}
      {#if totalDuration > 0}<span class="muted">· รวม {formatClock(totalDuration)}</span>{/if}
    </span>
    <span class="spacer"></span>
    <button type="button" class="btn btn-sm btn-ghost" onclick={selectAll} disabled={allSelected}>
      เลือกทั้งหมด
    </button>
    <button type="button" class="btn btn-sm btn-ghost" onclick={selectNone} disabled={selected.size === 0}>
      ไม่เลือกเลย
    </button>
  </div>

  <ul class="entries" aria-label="รายการในเพลย์ลิสต์">
    {#each visible as entry (entry.index)}
      <li class={["entry", { off: !entry.available, on: selected.has(entry.index) }]}>
        <label title={entry.available ? entry.title : "วิดีโอนี้เป็นส่วนตัว ถูกลบ หรือไม่ใช่วิดีโอ"}>
          <input
            type="checkbox"
            checked={selected.has(entry.index)}
            disabled={!entry.available}
            onclick={(e) => {
              e.preventDefault();
              toggle(entry.index, e);
            }}
          />
          <span class="index">{entry.index}</span>
          <span class="mini-thumb">
            {#if entry.thumbnail}
              <img src={entry.thumbnail} alt="" loading="lazy" referrerpolicy="no-referrer" />
            {/if}
          </span>
          <span class="name">{entry.title}</span>
          <span class="dur">{entry.available ? formatClock(entry.duration) : "ไม่พร้อมใช้งาน"}</span>
        </label>
      </li>
    {/each}
  </ul>
  {#if shown < playlist.entries.length}
    <button type="button" class="btn btn-sm more" onclick={() => (shown += STEP)}>
      แสดงเพิ่มอีก {Math.min(STEP, playlist.entries.length - shown)} รายการ
    </button>
  {/if}
  <p class="tip muted">กด Shift ค้างแล้วคลิก เพื่อเลือกหลายรายการติดกัน</p>
</div>

<style>
  .playlist {
    display: flex;
    flex-direction: column;
    gap: 10px;
  }

  .head {
    display: flex;
    gap: 12px;
    align-items: center;
  }

  .icon {
    flex: none;
    display: grid;
    place-items: center;
    width: 44px;
    height: 44px;
    border-radius: 10px;
    background: var(--accent-soft);
    color: var(--accent);
  }

  .meta {
    min-width: 0;
  }

  .title {
    font-size: 16px;
    font-weight: 600;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .note {
    padding: 6px 10px;
    border-radius: var(--radius-sm);
    background: var(--warn-soft);
    font-size: 13px;
  }

  .toolbar {
    display: flex;
    align-items: center;
    gap: 4px;
    font-size: 13px;
  }

  .spacer {
    flex: 1;
  }

  .entries {
    list-style: none;
    margin: 0;
    padding: 4px;
    max-height: 320px;
    overflow-y: auto;
    border: 1px solid var(--border);
    border-radius: var(--radius-sm);
    background: var(--surface-2);
  }

  .entry label {
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 4px 8px;
    border-radius: 6px;
    cursor: pointer;
    user-select: none;
  }

  .entry label:hover {
    background: var(--surface);
  }

  .entry.on label {
    background: var(--accent-soft);
  }

  .entry.off label {
    cursor: default;
    opacity: 0.55;
  }

  .entry input {
    flex: none;
    accent-color: var(--accent);
  }

  .index {
    flex: none;
    width: 3.2em;
    text-align: right;
    color: var(--muted);
    font-size: 12px;
    font-variant-numeric: tabular-nums;
  }

  .mini-thumb {
    flex: none;
    width: 48px;
    aspect-ratio: 16 / 9;
    border-radius: 4px;
    overflow: hidden;
    background: var(--border);
  }

  .mini-thumb img {
    width: 100%;
    height: 100%;
    object-fit: cover;
  }

  .name {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-size: 13px;
  }

  .dur {
    flex: none;
    color: var(--muted);
    font-size: 12px;
    font-variant-numeric: tabular-nums;
  }

  .more {
    align-self: center;
  }

  .tip {
    font-size: 12px;
  }
</style>
