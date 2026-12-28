<script lang="ts">
  // Under the link box: the fetched video or playlist (or a list of links, or the
  // fetch error), the format options, the video's details, and the download bar.
  import { tick } from "svelte";
  import { batch } from "../batch.svelte";
  import { compose } from "../compose.svelte";
  import { COOKIE_ERRORS } from "../messages";
  import { settings } from "../settings.svelte";
  import { ui } from "../ui.svelte";
  import BatchPanel from "./BatchPanel.svelte";
  import DetailsSkeleton from "./DetailsSkeleton.svelte";
  import DownloadDock from "./DownloadDock.svelte";
  import ErrorBox from "./ErrorBox.svelte";
  import Icon from "./Icon.svelte";
  import OptionsPanel from "./OptionsPanel.svelte";
  import PlaylistPicker from "./PlaylistPicker.svelte";
  import RetryStatus from "./RetryStatus.svelte";
  import VideoCard from "./VideoCard.svelte";
  import VideoDetails from "./VideoDetails.svelte";

  let optionsPanel = $state<ReturnType<typeof OptionsPanel>>();
  let formatPart = $state<HTMLElement>();
  let tryButton = $state<HTMLButtonElement>();

  /** Syphra is trying the link again by itself (after a bot check). */
  const autoTrying = $derived(compose.autoRetry?.phase === "waiting" || compose.autoRetry?.phase === "trying");

  /** The fetch failed for a reason cookies can fix. A bot check keeps the button
   *  with cookies on, since cookies that didn't stop it may need renewing. */
  const cookieFix = $derived.by(() => {
    const code = compose.fetchError?.code;
    if (!code) return false;
    return code === "botCheck" || (COOKIE_ERRORS.includes(code) && settings.value?.network.cookieMode === "off");
  });

  /** The first button under a failed fetch: Try now while an automatic try waits,
   *  greyed out while one runs, Try again otherwise. One button throughout, so
   *  the keyboard focus stays on it. */
  function tryClick() {
    const retry = compose.autoRetry;
    if (retry?.phase === "waiting") compose.retryNow();
    else if (retry?.phase !== "trying") compose.retry();
  }

  /** Cancel goes away with the countdown; the focus moves to Try again beside it. */
  function cancelRetry() {
    compose.stopRetrying();
    tryButton?.focus();
  }

  /** A chapter's scissors button: download just that part, shown in the format options. */
  async function clipChapter(start: number, end: number) {
    optionsPanel?.clipTo(start, end);
    await tick();
    formatPart?.scrollIntoView({ behavior: "smooth", block: "nearest" });
  }
</script>

<section
  class="preview"
  aria-label={batch.active ? "Multiple links" : compose.playlist ? "Fetched playlist" : "Fetched video"}
>
  <div class="part">
    {#if batch.active}
      <BatchPanel onOpen={(link) => compose.open(link)} onClose={() => compose.close()} />
    {:else if compose.fetchError}
      <div class="fetch-error">
        <ErrorBox error={compose.fetchError} label="Couldn't fetch" />
        {#if compose.autoRetry}
          <RetryStatus retry={compose.autoRetry} />
        {/if}
        <div class="error-actions">
          <button
            type="button"
            class="btn btn-xs"
            aria-disabled={compose.autoRetry?.phase === "trying"}
            bind:this={tryButton}
            onclick={tryClick}
          >
            <Icon name="retry" size={13} />
            {autoTrying ? "Try now" : "Try again"}
          </button>
          {#if compose.autoRetry?.phase === "waiting"}
            <button type="button" class="btn btn-xs" aria-label="Cancel trying again" onclick={cancelRetry}>
              Cancel
            </button>
          {/if}
          {#if cookieFix}
            <button type="button" class="btn btn-xs" onclick={() => ui.openSettings("network")}>
              <Icon name="cookie" size={14} /> Cookie settings
            </button>
          {/if}
          <button type="button" class="btn btn-xs btn-ghost" onclick={() => compose.close()}>Close</button>
        </div>
      </div>
    {:else if compose.fetching}
      <DetailsSkeleton />
    {:else if compose.video}
      {#key compose.video.id}
        <VideoCard
          video={compose.video}
          usedCookies={compose.info?.usedCookies}
          onOpenPlaylist={compose.playlistUrl ? () => compose.openPlaylist() : undefined}
          onClose={() => compose.close()}
        />
      {/key}
    {:else if compose.playlist}
      {#key compose.playlist.id ?? compose.fetchedUrl}
        <PlaylistPicker playlist={compose.playlist} selected={compose.selected} onClose={() => compose.close()} />
      {/key}
    {/if}
  </div>

  {#if !compose.fetchError && compose.options}
    <div class="part format-part" bind:this={formatPart}>
      {#key compose.optionsKey}
        <OptionsPanel
          bind:this={optionsPanel}
          bind:options={compose.options}
          bind:trimError={compose.trimError}
          bind:langError={compose.langError}
          video={compose.video}
          allowTrim={!compose.playlist && !batch.active}
          live={compose.isLive}
        />
      {/key}
    </div>
  {/if}

  <!-- In here so its rule follows the parts above. -->
  {#if compose.video}
    {#key compose.video.id}
      <VideoDetails video={compose.video} onClip={compose.isLive ? undefined : clipChapter} />
    {/key}
  {/if}

  {#if !compose.fetchError}
    {#if compose.folderError}
      <div class="part">
        <ErrorBox error={compose.folderError} variant="compact" />
      </div>
    {/if}
    <DownloadDock />
  {/if}
</section>

<style>
  /* The fetched video, its options, the details and the download bar sit
     straight on the page with rules between them: no box around them. */
  .preview {
    display: flex;
    flex-direction: column;
  }

  .part {
    padding: 16px 0;
  }

  .part:first-child {
    padding-top: 4px;
  }

  .part + .part {
    border-top: 1px solid var(--hairline);
  }

  .format-part {
    padding: 14px 0;
  }

  .fetch-error {
    display: flex;
    flex-direction: column;
    gap: 10px;
  }

  .error-actions {
    display: flex;
    gap: 6px;
    flex-wrap: wrap;
  }

  /* While an automatic try runs: greyed out like a disabled button, but it keeps
     the focus (a disabled button would drop it). */
  .error-actions .btn[aria-disabled="true"],
  .error-actions .btn[aria-disabled="true"]:hover,
  .error-actions .btn[aria-disabled="true"]:active {
    background: var(--disabled-bg);
    border-color: var(--disabled-bg);
    color: var(--disabled-text);
    cursor: default;
  }
</style>
