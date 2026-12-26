<script lang="ts">
  // The link box with its Paste and Fetch buttons, and the line under it: links
  // copied meanwhile, or a short note.
  import { batch } from "../batch.svelte";
  import { compose } from "../compose.svelte";
  import { shortLink } from "../messages";
  import { settings } from "../settings.svelte";
  import Icon from "./Icon.svelte";

  function onSubmit(event: SubmitEvent) {
    event.preventDefault();
    compose.submit();
  }

  function onPaste(event: ClipboardEvent) {
    const text = (event.clipboardData?.getData("text") ?? "").trim();
    if (batch.active || /\s/.test(text)) {
      // Several words or links: find the links instead of pasting the text.
      event.preventDefault();
      void compose.takeText(text);
      return;
    }
    // One word: let it land in the box, then fetch if it looks like a link (and
    // queue it, with "Download right away").
    setTimeout(() => {
      const link = compose.url.trim();
      if (!/^\S+\.\S+$/.test(link)) return;
      if (settings.value?.downloadRightAway) void compose.quickDownload(link);
      else void compose.fetchInfo();
    }, 0);
  }
</script>

<form class="url-row" onsubmit={onSubmit}>
  <div class="url-box">
    <Icon name="link" size={17} class="url-icon" />
    <label for="url" class="sr-only">Video or playlist link</label>
    <input
      id="url"
      type="text"
      inputmode="url"
      placeholder={batch.running ? "Adding links to the queue…" : "Paste a video or playlist link"}
      autocomplete="off"
      spellcheck="false"
      bind:value={compose.url}
      bind:this={compose.input}
      onpaste={onPaste}
      disabled={batch.running}
    />
    <button
      type="button"
      class="paste"
      onclick={() => compose.pasteFromClipboard()}
      disabled={batch.running}
      title="Paste links from the clipboard"
    >
      <Icon name="clipboard" size={15} /> Paste
    </button>
  </div>
  <button type="submit" class="btn fetch" disabled={!compose.url.trim() || compose.fetching || batch.running}>
    {#if compose.fetching}
      <Icon name="refresh" class="spin" /> Fetching
    {:else}
      Fetch
    {/if}
  </button>
</form>

{#if compose.suggestion}
  {@const links = compose.suggestion}
  <div class="suggest" role="status">
    <Icon name="clipboard" size={15} class="suggest-icon" />
    <span class="suggest-text">
      {#if links.length === 1}
        Copied link: <span class="link-text">{shortLink(links[0])}</span>
      {:else}
        <span class="num">{links.length}</span> links in your clipboard
      {/if}
    </span>
    <button type="button" class="btn btn-xs" onclick={() => compose.useLinks(links)}>
      {links.length === 1 ? "Use it" : "Use all"}
    </button>
    <button
      type="button"
      class="btn btn-ghost btn-icon btn-xs"
      onclick={() => (compose.suggestion = null)}
      title="Dismiss"
      aria-label="Dismiss the copied links"
    >
      <Icon name="close" size={14} />
    </button>
  </div>
{:else if compose.note}
  <p class="note" role="status"><Icon name="info" size={14} /> {compose.note}</p>
{/if}

<style>
  .url-row {
    display: flex;
    gap: 8px;
  }

  .url-box {
    flex: 1;
    min-width: 0;
    height: 44px;
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 0 6px 0 12px;
    border: 1px solid var(--border-strong);
    border-radius: var(--radius);
    background: var(--surface);
    transition: border-color 0.12s;
  }

  .url-box:hover,
  .url-box:focus-within {
    border-color: var(--border-hover);
  }

  /* The link box is focused most of the time: a red border marks it, not a full ring. */
  .url-box:has(input:focus-visible) {
    border-color: var(--accent-text);
  }

  .url-box :global(.url-icon) {
    flex: none;
    color: var(--subtle);
  }

  .url-box input {
    flex: 1;
    min-width: 0;
    height: 100%;
    border: 0;
    background: transparent;
    font-size: 14px;
  }

  .url-box input:focus-visible {
    outline: none;
  }

  .url-box input::placeholder {
    color: var(--subtle);
  }

  .paste {
    flex: none;
    display: inline-flex;
    align-items: center;
    gap: 6px;
    height: 32px;
    padding: 0 10px;
    border: 0;
    border-radius: 7px;
    background: var(--field);
    color: var(--text-2);
    font-size: 13px;
    cursor: pointer;
  }

  .paste:hover:not(:disabled) {
    background: var(--field-hover);
    color: var(--text);
  }

  .paste:disabled {
    color: var(--disabled-text);
    cursor: not-allowed;
  }

  .fetch {
    height: 44px;
    min-width: 104px;
    padding: 0 18px;
    border-radius: var(--radius);
    font-weight: 600;
  }

  .suggest {
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 5px 6px 5px 12px;
    border: 1px solid var(--border);
    border-radius: var(--radius);
    background: var(--surface);
    color: var(--text-2);
    font-size: 13px;
  }

  .suggest :global(.suggest-icon) {
    flex: none;
    color: var(--accent-text);
  }

  .suggest-text {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .link-text {
    color: var(--text);
  }

  .note {
    display: flex;
    align-items: center;
    gap: 8px;
    color: var(--muted);
    font-size: 13px;
  }
</style>
