<script lang="ts">
  // Links dragged in from a browser: the whole window takes them, and says so
  // while they're held over it.
  import { batch } from "../batch.svelte";
  import { compose } from "../compose.svelte";
  import { jobs } from "../jobs.svelte";
  import { settings } from "../settings.svelte";
  import { dialogOpen } from "../window-input";
  import Icon from "./Icon.svelte";

  let dragging = $state(false);
  /** Enter and leave fire for every element crossed: counted, so leaving a child isn't leaving. */
  let depth = 0;

  /** A link from outside. A finished download dragged out of the queue is passing
   *  over its own window, not coming in. With a dialog open, the link column is
   *  behind it: nothing is taken. */
  function carriesLink(event: DragEvent): boolean {
    if (jobs.draggingOut || dialogOpen()) return false;
    const types = event.dataTransfer?.types ?? [];
    return types.includes("text/uri-list") || types.includes("text/plain");
  }

  function onDragEnter(event: DragEvent) {
    event.preventDefault();
    depth++;
    if (carriesLink(event) && settings.value && !batch.running) dragging = true;
  }

  // Always handled, so the webview never navigates to a dropped link or file.
  function onDragOver(event: DragEvent) {
    event.preventDefault();
    if (event.dataTransfer) event.dataTransfer.dropEffect = carriesLink(event) ? "copy" : "none";
  }

  function onDragLeave() {
    depth = Math.max(0, depth - 1);
    if (depth === 0) dragging = false;
  }

  function onDrop(event: DragEvent) {
    event.preventDefault();
    depth = 0;
    dragging = false;
    const data = event.dataTransfer;
    if (!data || !settings.value || jobs.draggingOut || dialogOpen()) return;
    // text/uri-list has one link per line; lines starting with "#" are comments.
    const uris = data
      .getData("text/uri-list")
      .split(/\r?\n/)
      .filter((line) => line && !line.startsWith("#"))
      .join("\n");
    const text = uris || data.getData("text/plain");
    if (text.trim()) void compose.takeText(text);
    else if (data.files.length) compose.showNote("Files can't be used here. Drag the link of a video page from your browser.");
  }
</script>

<svelte:window ondragenter={onDragEnter} ondragover={onDragOver} ondragleave={onDragLeave} ondrop={onDrop} />

{#if dragging}
  <div class="drop" aria-hidden="true">
    <div class="drop-inner">
      <Icon name="link" size={24} />
      <p>Drop links to fetch them</p>
      <p class="muted">Several links at once work too</p>
    </div>
  </div>
{/if}

<style>
  .drop {
    position: fixed;
    inset: 0;
    z-index: 50;
    padding: 12px;
    background: rgb(11 11 13 / 88%);
    pointer-events: none;
  }

  .drop-inner {
    height: 100%;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 6px;
    border: 2px dashed var(--accent-text);
    border-radius: var(--radius-lg);
    font-size: 16px;
    font-weight: 600;
  }

  .drop-inner :global(svg) {
    color: var(--accent-text);
  }

  .drop-inner .muted {
    font-size: 13px;
    font-weight: 400;
  }
</style>
