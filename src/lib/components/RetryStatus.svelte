<script lang="ts">
  // Under a bot check's error: Syphra trying the link again by itself. The wait
  // counts down, with a line that runs out with it; then the try itself; or, when
  // none got past the check, how many were made. Try now and Cancel are with the
  // error's other buttons (Preview.svelte).
  import type { AutoRetry } from "../compose.svelte";
  import Icon from "./Icon.svelte";

  let { retry }: { retry: AutoRetry } = $props();

  let now = $state(Date.now());

  $effect(() => {
    if (retry.phase !== "waiting") return;
    now = Date.now();
    const timer = setInterval(() => (now = Date.now()), 250);
    return () => clearInterval(timer);
  });

  const msLeft = $derived(retry.phase === "waiting" ? Math.max(0, retry.at - now) : 0);
</script>

<div class="retry">
  <p class="status" role="status">
    {#if retry.phase === "waiting"}
      <Icon name="clock" size={14} class="status-icon" />
      <!-- Read out once per try, not every second. -->
      <span aria-hidden="true">
        Trying again in <span class="secs">{Math.ceil(msLeft / 1000)}</span> s
        <span class="count">({retry.attempt} of {retry.of})</span>
      </span>
      <span class="sr-only">Trying again in {retry.seconds} seconds, {retry.attempt} of {retry.of}.</span>
    {:else if retry.phase === "trying"}
      <Icon name="refresh" size={14} class="status-icon spin" />
      <span>Trying again… <span class="count">({retry.attempt} of {retry.of})</span></span>
    {:else}
      <Icon name="info" size={14} class="status-icon" />
      <span>Syphra tried {retry.of} more times and got the same answer.</span>
    {/if}
  </p>
  {#if retry.phase === "waiting"}
    <span class="bar" aria-hidden="true">
      <span class="left" style:width="{(msLeft / (retry.seconds * 1000)) * 100}%"></span>
    </span>
  {/if}
</div>

<style>
  .retry {
    position: relative;
    display: flex;
    flex-direction: column;
    gap: 8px;
  }

  .status {
    display: flex;
    align-items: center;
    gap: 8px;
    color: var(--text-2);
    font-size: 13px;
  }

  .status :global(.status-icon) {
    flex: none;
    color: var(--accent-text);
  }

  .secs {
    font-variant-numeric: tabular-nums;
  }

  .count {
    color: var(--muted);
  }

  /* The wait, running out: a thin line, no box. */
  .bar {
    display: block;
    height: 2px;
    border-radius: 1px;
    background: var(--hairline);
    overflow: hidden;
  }

  .left {
    display: block;
    height: 100%;
    background: var(--accent);
    transition: width 0.25s linear;
  }
</style>
