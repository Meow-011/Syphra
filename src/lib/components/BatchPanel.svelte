<script lang="ts">
  import { batch, type BatchItem } from "../batch.svelte";
  import { errorInfo, plural, shortLink } from "../messages";
  import Icon, { type IconName } from "./Icon.svelte";

  let {
    onOpen,
    onClose,
  }: {
    /** Open one link on its own (a playlist, to choose its clips). */
    onOpen: (url: string) => void;
    onClose: () => void;
  } = $props();

  const STATE: Record<BatchItem["state"], { text: string; icon: IconName; tone: string }> = {
    pending: { text: "Waiting", icon: "clock", tone: "muted" },
    fetching: { text: "Fetching", icon: "refresh", tone: "busy" },
    queued: { text: "Queued", icon: "check", tone: "ok" },
    failed: { text: "Failed", icon: "alert", tone: "bad" },
    playlist: { text: "Playlist", icon: "list", tone: "muted" },
    live: { text: "Live · open it on its own to record it", icon: "info", tone: "muted" },
    ended: { text: "Just ended · its video will be ready soon", icon: "clock", tone: "muted" },
  };
</script>

<div class="batch">
  <div class="head">
    <span class="icon"><Icon name="layers" size={20} /></span>
    <div class="meta">
      <h2>Multiple links</h2>
      <p class="muted">
        <span class="num">{batch.items.length}</span> {plural(batch.items.length, "link")}
        {#if batch.queued}· <span class="num">{batch.queued}</span> queued{/if}
        {#if batch.running}· checking <span class="num">{batch.done + 1}</span> of <span class="num">{batch.items.length}</span>{/if}
      </p>
    </div>
    <button
      type="button"
      class="btn btn-ghost btn-icon btn-sm close"
      onclick={onClose}
      disabled={batch.running}
      title="Close"
      aria-label="Close the list of links"
    >
      <Icon name="close" size={16} />
    </button>
  </div>

  <ul class="links" aria-label="Links to download">
    {#each batch.items as item, i (item.url)}
      <li class={["link", item.state]}>
        <span class="index num">{i + 1}</span>
        <span class="text">
          <span class="title" title={item.url}>{item.title ?? shortLink(item.url)}</span>
          {#if item.state === "failed" && item.error}
            <span class="why">{errorInfo(item.error).title}</span>
          {/if}
        </span>
        <span class={["state", STATE[item.state].tone]}>
          <Icon name={STATE[item.state].icon} size={13} class={item.state === "fetching" ? "spin" : ""} />
          {STATE[item.state].text}
        </span>
        {#if item.state === "playlist"}
          <button type="button" class="btn btn-xs" onclick={() => onOpen(item.url)} disabled={batch.running}>
            Choose videos
          </button>
        {:else if !batch.running && (item.state === "pending" || item.state === "failed" || item.state === "ended")}
          <button
            type="button"
            class="btn btn-ghost btn-icon btn-xs remove"
            onclick={() => batch.remove(item.url)}
            title="Remove"
            aria-label="Remove this link"
          >
            <Icon name="close" size={14} />
          </button>
        {/if}
      </li>
    {/each}
  </ul>
  <p class="tip muted">Each link is fetched and queued in turn. For a playlist, choose its videos first.</p>
</div>

<style>
  .batch {
    display: flex;
    flex-direction: column;
    gap: 12px;
  }

  .head {
    display: flex;
    align-items: center;
    gap: 12px;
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

  h2 {
    font-size: 17px;
    font-weight: 600;
  }

  .meta p {
    font-size: 13px;
  }

  /* Reaches 4px past the edge, no more: the page keeps 8px there (App.svelte). */
  .close {
    flex: none;
    align-self: flex-start;
    margin: -6px -4px 0 0;
  }

  .links {
    list-style: none;
    margin: 0;
    padding: 4px;
    max-height: 300px;
    overflow-y: auto;
    border: 1px solid var(--hairline);
    border-radius: var(--radius);
    background: var(--well);
    display: flex;
    flex-direction: column;
    gap: 2px;
  }

  .link {
    display: flex;
    align-items: center;
    gap: 12px;
    min-height: 40px;
    padding: 4px 6px 4px 10px;
    border-radius: 7px;
  }

  .index {
    flex: none;
    min-width: 1.6em;
    text-align: right;
    color: var(--subtle);
    font-size: 12px;
  }

  .text {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
  }

  .title,
  .why {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .title {
    font-size: 13.5px;
  }

  .why {
    color: var(--text-2);
    font-size: 12px;
  }

  .state {
    flex: none;
    display: inline-flex;
    align-items: center;
    gap: 5px;
    font-size: 12.5px;
  }

  .state.muted {
    color: var(--muted);
  }

  .state.busy {
    color: var(--text);
  }

  .state.ok {
    color: var(--ok);
  }

  .state.bad {
    color: var(--danger);
    font-weight: 600;
  }

  .remove {
    width: 30px;
  }

  .tip {
    font-size: 12.5px;
  }
</style>
