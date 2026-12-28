<script lang="ts">
  import { jobs } from "../jobs.svelte";
  import { TOOLS, tools } from "../tools.svelte";
  import ErrorBox from "./ErrorBox.svelte";
  import Icon from "./Icon.svelte";
  import ToolRow from "./ToolRow.svelte";

</script>

<div class="tools">
  <div class="head">
    <p class="muted">
      Each tool is downloaded straight from official GitHub releases and checked with SHA-256 before it's installed.
      FFmpeg comes from the builds yt-dlp makes, or Jellyfin's on macOS. Copies installed by Syphra are used before
      copies found on your system.
    </p>
    <div class="buttons">
      <button type="button" class="btn btn-xs" onclick={() => tools.refresh()} disabled={tools.loading}>
        <Icon name="search" size={14} /> Check again
      </button>
      <button
        type="button"
        class="btn btn-xs"
        onclick={() => tools.checkUpdates(true)}
        disabled={tools.checking || tools.installing != null}
      >
        <Icon name="refresh" size={14} class={tools.checking ? "spin" : ""} />
        Check for updates
      </button>
    </div>
  </div>

  {#if tools.error}
    <ErrorBox error={tools.error} label="Check failed" variant="compact" />
  {/if}
  {#if tools.checkError}
    <ErrorBox error={tools.checkError} label="Update check failed" variant="compact" />
  {/if}

  <ul class="list">
    {#each TOOLS as tool (tool)}
      <ToolRow {tool} />
    {/each}
  </ul>
  {#if jobs.counts.running > 0}
    <p class="note muted">Tools can be updated while no download is running. You can pause downloads first.</p>
  {:else if tools.lookups > 0}
    <p class="note muted">Tools can be updated once the link being fetched is done.</p>
  {/if}
</div>

<style>
  .tools {
    display: flex;
    flex-direction: column;
    gap: 12px;
  }

  .head {
    display: flex;
    align-items: flex-start;
    gap: 12px;
  }

  /* Explanations are justified, like the rest of the settings text. */
  .head p,
  .note {
    text-align: justify;
    hyphens: auto;
  }

  .head p {
    flex: 1;
    font-size: 13px;
  }

  .buttons {
    flex: none;
    display: flex;
    flex-direction: column;
    align-items: stretch;
    gap: 6px;
  }

  .list {
    list-style: none;
    margin: 0;
    padding: 0;
    border: 1px solid var(--hairline);
    border-radius: var(--radius-lg);
    background: var(--well);
    overflow: hidden;
  }

  .note {
    font-size: 12.5px;
  }
</style>
