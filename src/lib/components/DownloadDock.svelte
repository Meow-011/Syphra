<script lang="ts">
  // The download bar at the end of the link column: the folder, what will be
  // downloaded, and the Download button, with a note about an earlier download
  // or a download that won't fit.
  import { batch } from "../batch.svelte";
  import { compose } from "../compose.svelte";
  import { formatBytes, formatDateTime, formatWhen } from "../format";
  import { endedAt, isActive } from "../jobs.svelte";
  import { shortcut } from "../platform";
  import { settings } from "../settings.svelte";
  import Icon from "./Icon.svelte";
</script>

<div class="dock">
  {#if compose.previous && !batch.active}
    {@const job = compose.previous.job}
    <p class="seen">
      <Icon name="info" size={14} />
      <span class="seen-text">
        {#if isActive(job)}
          This video is already in the queue.
        {:else}
          You downloaded this video
          <span title={formatDateTime(endedAt(job))}
            >{formatWhen(endedAt(job))}</span
          >.
        {/if}
      </span>
      <button type="button" class="text-link seen-link" onclick={() => compose.showPrevious()}>Show</button>
    </p>
  {/if}
  {#if compose.shortfall && compose.estimate != null && !compose.blockReason}
    {@const short = compose.shortfall}
    <!-- Only a warning: the size is the site's estimate, and space can be freed meanwhile. -->
    <p class="short num" role="status">
      <Icon name="alert" size={14} />
      <span>
        {#if short.where === "folder"}
          This needs about {formatBytes(compose.estimate)}, and the download folder's drive has {formatBytes(short.free)}
          free.
        {:else}
          This needs about {formatBytes(compose.estimate)} for Syphra's temporary files while it downloads, and their
          drive has {formatBytes(short.free)} free.
        {/if}
      </span>
    </p>
  {/if}
  <div class="actions-row">
    <Icon name="folder" size={16} class="folder-icon" />
    <!-- RTL box + LTR text: long paths lose their start, not the folder name. -->
    <span class="path selectable" title={settings.destDir}>
      <span dir="ltr">{settings.destDir || "No folder chosen"}</span>
    </span>
    <button type="button" class="btn btn-xs" onclick={() => compose.chooseFolder()}>Change…</button>
    <span class="spacer"></span>
    {#if batch.running}
      <button type="button" class="btn btn-lg" onclick={() => batch.stop()}>
        <Icon name="pause" size={15} /> Stop adding
      </button>
    {:else}
      {#if compose.blockReason}
        <span class="reason">{compose.blockReason}</span>
      {:else if compose.summary}
        <span class="summary num" title="What will be downloaded">{compose.summary}</span>
      {/if}
      <button
        type="button"
        class="btn btn-primary btn-lg"
        onclick={() => compose.requestDownload()}
        disabled={compose.blockReason != null || compose.enqueuing}
        title={shortcut("Enter")}
      >
        <Icon name={compose.added ? "check" : "download"} />
        {compose.added ? "Added to queue" : compose.downloadLabel}
      </button>
    {/if}
  </div>
</div>

<style>
  /* Last in the column, and held at the bottom of the view while there is more
     above (the column's scroll box in the wide layout, the window above the status
     bar in the narrow one): the details scroll under it, so the folder and the
     Download button are always in reach. Plain page colour behind it, a rule above. */
  .dock {
    position: sticky;
    bottom: 33px;
    z-index: 4;
    display: flex;
    flex-direction: column;
    gap: 2px;
    padding: 4px 0 0;
    border-top: 1px solid var(--hairline);
    background: var(--bg);
  }

  /* Wide: the column is its own scroll box, ending at the status bar. Sticking
     happens inside its padding, so -24px (its bottom padding, App.svelte) puts the
     bar right at the bottom edge. (After the rule above, so it wins.) */
  @media (min-width: 1200px) {
    .dock {
      bottom: -24px;
    }
  }

  .actions-row {
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 8px 0 12px;
  }

  .actions-row :global(.folder-icon) {
    flex: none;
    color: var(--subtle);
  }

  .path {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    direction: rtl;
    text-align: left;
    color: var(--text-2);
    font-size: 13px;
  }

  .summary {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    color: var(--text-2);
    font-size: 13px;
  }

  .reason {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    color: var(--muted);
    font-size: 13px;
  }

  /* "You downloaded this video 3 days ago. Show" */
  .seen {
    display: flex;
    align-items: center;
    gap: 8px;
    padding-top: 6px;
    color: var(--muted);
    font-size: 13px;
  }

  .seen :global(svg) {
    flex: none;
    color: var(--accent-text);
  }

  .seen-text {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .seen-link {
    flex: none;
    font-size: 13px;
  }

  /* "This needs about 4.2 GB, and the download folder's drive has 1.1 GB free." */
  .short {
    display: flex;
    align-items: flex-start;
    gap: 8px;
    padding-top: 6px;
    color: var(--warn);
    font-size: 13px;
  }

  .short :global(svg) {
    flex: none;
    margin-top: 2px;
  }
</style>
