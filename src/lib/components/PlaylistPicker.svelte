<script lang="ts">
  import { SvelteSet } from "svelte/reactivity";
  import type { PlaylistSummary } from "../bindings/PlaylistSummary";
  import { formatClock, formatCount } from "../format";
  import { plural } from "../messages";
  import { fileNumberWidth } from "../options";
  import { settings } from "../settings.svelte";
  import Icon from "./Icon.svelte";

  let {
    playlist,
    selected,
    onClose,
  }: {
    playlist: PlaylistSummary;
    /** Indices (PlaylistEntry.index) of the chosen entries; owned by the parent. */
    selected: SvelteSet<number>;
    onClose?: () => void;
  } = $props();

  const STEP = 200;
  let shown = $state(STEP);
  let lastClicked: number | null = null;

  const available = $derived(playlist.entries.filter((e) => e.available));
  const unavailableCount = $derived(playlist.entries.length - available.length);
  const visible = $derived(playlist.entries.slice(0, shown));
  const allSelected = $derived(available.length > 0 && selected.size === available.length);
  const total = $derived(playlist.count ?? playlist.entries.length);
  const meta = $derived(
    [
      playlist.channel,
      `${formatCount(total)} ${plural(total, "video")}`,
      unavailableCount ? `${formatCount(unavailableCount)} unavailable` : null,
    ]
      .filter(Boolean)
      .join(" · "),
  );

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
    available.filter((e) => selected.has(e.index)).reduce((sum, e) => sum + (e.duration ?? 0), 0),
  );

  const inFolder = $derived(settings.value?.playlistFolder ?? true);
  /** "01", "001"...: as many digits as the playlist's last number needs (options.ts). */
  const firstNumber = $derived(
    "1".padStart(fileNumberWidth(Math.max(total, ...playlist.entries.map((e) => e.index))), "0"),
  );
</script>

<div class="playlist">
  <div class="head">
    <span class="icon"><Icon name="list" size={20} /></span>
    <div class="meta">
      <h2 class="title" title={playlist.title ?? ""}>{playlist.title ?? "Playlist"}</h2>
      <p class="muted line">{meta}</p>
    </div>
    {#if onClose}
      <button type="button" class="btn btn-ghost btn-icon btn-sm close" onclick={onClose} title="Close" aria-label="Close the playlist">
        <Icon name="close" size={16} />
      </button>
    {/if}
  </div>

  {#if playlist.truncated}
    <p class="note">
      <Icon name="info" size={14} />
      This playlist is very long. Only the first {formatCount(playlist.entries.length)} videos are shown.
    </p>
  {/if}

  <div class="toolbar">
    <span><strong class="num">{selected.size}</strong> of <span class="num">{available.length}</span> selected</span>
    {#if totalDuration > 0}<span class="muted num">· {formatClock(totalDuration)} in total</span>{/if}
    <span class="spacer"></span>
    <button type="button" class="btn btn-xs btn-ghost" onclick={selectAll} disabled={allSelected}>Select all</button>
    <button type="button" class="btn btn-xs btn-ghost" onclick={selectNone} disabled={selected.size === 0}>Select none</button>
  </div>

  <ul class="entries" aria-label="Videos in the playlist">
    {#each visible as entry (entry.index)}
      <li>
        <label
          class={["entry", { off: !entry.available, on: selected.has(entry.index) }]}
          title={entry.available ? entry.title : "This video is private or removed, or it isn't a video"}
        >
          <input
            type="checkbox"
            checked={selected.has(entry.index)}
            disabled={!entry.available}
            onclick={(e) => {
              e.preventDefault();
              toggle(entry.index, e);
            }}
          />
          <span class="index num">{entry.index}</span>
          <span class="mini-thumb">
            {#if entry.thumbnail}
              <img src={entry.thumbnail} alt="" loading="lazy" referrerpolicy="no-referrer" />
            {/if}
          </span>
          <span class="name">{entry.title}</span>
          <span class="dur num">{entry.available ? formatClock(entry.duration) : "Unavailable"}</span>
        </label>
      </li>
    {/each}
  </ul>
  {#if shown < playlist.entries.length}
    <button type="button" class="btn btn-xs more" onclick={() => (shown += STEP)}>
      Show {Math.min(STEP, playlist.entries.length - shown)} more
    </button>
  {/if}
  <p class="tip muted">Shift-click to select a range of videos.</p>
  <label class="check">
    <input
      type="checkbox"
      checked={inFolder}
      onchange={(e) => {
        const on = e.currentTarget.checked;
        void settings.update((d) => (d.playlistFolder = on));
      }}
    />
    <span>
      Save in a folder named after the playlist
      <span class="muted block">
        Files are numbered in playlist order, like “{firstNumber} - {playlist.entries[0]?.title ?? "First video"}”.
      </span>
    </span>
  </label>
</div>

<style>
  .playlist {
    display: flex;
    flex-direction: column;
    gap: 12px;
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
    border-radius: var(--radius);
    background: var(--field);
    color: var(--accent-text);
  }

  .meta {
    flex: 1;
    min-width: 0;
  }

  .title {
    font-size: 17px;
    font-weight: 600;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .line {
    font-size: 13px;
  }

  /* Reaches 4px past the edge, no more: the page keeps 8px there (App.svelte). */
  .close {
    flex: none;
    align-self: flex-start;
    margin: -6px -4px 0 0;
  }

  .note {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 6px 10px;
    border-radius: var(--radius-sm);
    background: var(--warn-soft);
    color: var(--text-2);
    font-size: 13px;
  }

  .note :global(svg) {
    color: var(--warn);
  }

  .toolbar {
    display: flex;
    align-items: center;
    gap: 6px;
    font-size: 13px;
  }

  .entries {
    list-style: none;
    margin: 0;
    padding: 4px;
    max-height: 340px;
    overflow-y: auto;
    border: 1px solid var(--hairline);
    border-radius: var(--radius);
    background: var(--well);
    display: flex;
    flex-direction: column;
    gap: 2px;
  }

  .entry {
    display: flex;
    align-items: center;
    gap: 12px;
    height: 40px;
    padding: 0 10px;
    border-radius: 7px;
    cursor: pointer;
    user-select: none;
  }

  .entry:hover {
    background: var(--surface);
  }

  .entry.on {
    background: var(--row-on);
  }

  .entry.off {
    cursor: default;
    opacity: 0.6;
  }

  .entry input {
    flex: none;
    width: 16px;
    height: 16px;
    margin: 0;
  }

  .index {
    flex: none;
    min-width: 2.2em;
    text-align: right;
    color: var(--subtle);
    font-size: 12px;
  }

  .mini-thumb {
    flex: none;
    width: 48px;
    height: 27px;
    border-radius: 4px;
    overflow: hidden;
    background: var(--field);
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
    color: var(--text-2);
    font-size: 13.5px;
  }

  .entry.on .name {
    color: var(--text);
  }

  .entry.off .name {
    color: var(--muted);
  }

  .dur {
    flex: none;
    color: var(--muted);
    font-size: 12.5px;
  }

  .more {
    align-self: center;
  }

  .tip {
    font-size: 12.5px;
  }

  .check {
    display: flex;
    align-items: flex-start;
    gap: 10px;
    font-size: 13.5px;
    cursor: pointer;
  }

  .check input {
    flex: none;
    width: 16px;
    height: 16px;
    margin: 3px 0 0;
  }

  .block {
    display: block;
    font-size: 12.5px;
  }
</style>
