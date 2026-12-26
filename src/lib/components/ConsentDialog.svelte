<script lang="ts">
  import Icon from "./Icon.svelte";

  let {
    open = $bindable(false),
    onAccept,
  }: {
    open?: boolean;
    /** The user agreed; the download they asked for goes ahead. */
    onAccept: () => void;
  } = $props();

  let dialog = $state<HTMLDialogElement>();
  let accept = $state<HTMLButtonElement>();

  $effect(() => {
    if (!dialog) return;
    if (open && !dialog.open) {
      dialog.showModal();
      accept?.focus();
    } else if (!open && dialog.open) {
      dialog.close();
    }
  });
</script>

<dialog bind:this={dialog} class="consent" aria-labelledby="consent-title" aria-describedby="consent-text" onclose={() => (open = false)}>
  <div class="body">
    <span class="icon"><Icon name="shield" size={22} /></span>
    <div class="text">
      <h2 id="consent-title">Before your first download</h2>
      <p id="consent-text">
        Use Syphra only for content you have the right to download: your own work, content whose owner allows it,
        or content published under a license that permits it (such as Creative Commons).
      </p>
      <p class="muted">
        Please respect copyright and each site's terms of service. You'll only see this once. The full terms are in
        Settings › Legal &amp; privacy.
      </p>
    </div>
  </div>
  <footer>
    <button type="button" class="btn btn-ghost" onclick={() => (open = false)}>Cancel</button>
    <button
      type="button"
      class="btn btn-primary"
      bind:this={accept}
      onclick={() => {
        open = false;
        onAccept();
      }}
    >
      I understand, continue
    </button>
  </footer>
</dialog>

<style>
  .consent {
    width: min(500px, calc(100vw - 32px));
  }

  .body {
    display: flex;
    gap: 14px;
    padding: 20px 20px 16px;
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

  .text {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }

  h2 {
    font-size: 17px;
    font-weight: 600;
  }

  .text p:not(.muted) {
    color: var(--text-2);
  }

  .muted {
    font-size: 13px;
  }

  footer {
    display: flex;
    justify-content: flex-end;
    gap: 8px;
    padding: 12px 16px;
    border-top: 1px solid var(--hairline);
  }
</style>
