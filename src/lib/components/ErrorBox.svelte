<script lang="ts">
  import type { SyphraError } from "../bindings/SyphraError";
  import { errorInfo } from "../messages";
  import { settings } from "../settings.svelte";
  import Icon, { type IconName } from "./Icon.svelte";

  let {
    error,
    label = "Error",
    variant = "block",
    action,
  }: {
    error: SyphraError;
    /** What failed, in words: red alone can't say it, since red also marks what is selected. */
    label?: string;
    /** block: a tinted box. compact: a smaller box. inline: one line, for list rows. */
    variant?: "block" | "compact" | "inline";
    /** Where the fix is (cookie settings, tools), on the inline line. */
    action?: { label: string; icon: IconName; run: () => void } | null;
  } = $props();

  // Some advice depends on whether cookies are on (a bot check that cookies didn't stop).
  const text = $derived(errorInfo(error, (settings.value?.network.cookieMode ?? "off") !== "off"));
  let copied = $state(false);
  let expanded = $state(false);

  async function copyDetails() {
    const report = [`${error.code}: ${error.message}`, error.detail ?? ""].join("\n\n").trim();
    try {
      await navigator.clipboard.writeText(report);
      copied = true;
      setTimeout(() => (copied = false), 1500);
    } catch {
      // Clipboard unavailable: the text is still selectable.
    }
  }
</script>

{#snippet advice()}
  {#if text.hint}
    <p class="hint">{text.hint}</p>
  {/if}
  {#if text.helps}
    <ul class="helps">
      {#each text.helps as help (help)}
        <li>{help}</li>
      {/each}
    </ul>
  {/if}
{/snippet}

{#snippet technical()}
  <p class="message">{error.message}</p>
  {#if error.detail}
    <pre>{error.detail}</pre>
  {/if}
  <button type="button" class="btn btn-xs" onclick={copyDetails}>
    <Icon name={copied ? "check" : "copy"} size={14} />
    {copied ? "Copied" : "Copy details"}
  </button>
{/snippet}

{#if variant === "inline"}
  <div class="error inline">
    <p class="line">
      <Icon name="alert" size={14} class="icon" />
      <span class="label">{label}</span>
      <span class="what" title={text.title}>{text.title}</span>
      <button type="button" class="toggle" aria-expanded={expanded} onclick={() => (expanded = !expanded)}>
        Details
        <Icon name="chevronDown" size={12} class={expanded ? "chev open" : "chev"} />
      </button>
      {#if action}
        <button type="button" class="fix" onclick={action.run}>
          <Icon name={action.icon} size={13} />
          {action.label}
        </button>
      {/if}
    </p>
    {#if expanded}
      <div class="more">
        {@render advice()}
        {@render technical()}
      </div>
    {/if}
  </div>
{:else}
  <div class={["error", "box", variant]} role="alert">
    <Icon name="alert" size={variant === "block" ? 18 : 16} class="icon" />
    <div class="body">
      <p class="title">
        <span class="label">{label}</span>
        <span>{text.title}</span>
      </p>
      {@render advice()}
      <details>
        <summary>Technical details</summary>
        <div class="more">
          {@render technical()}
        </div>
      </details>
    </div>
  </div>
{/if}

<style>
  .box {
    display: flex;
    gap: 10px;
    padding: 12px 14px;
    border: 1px solid var(--danger-border);
    border-radius: var(--radius);
    background: var(--danger-soft);
  }

  .box.compact {
    padding: 8px 12px;
    border-radius: var(--radius-sm);
    font-size: 13px;
  }

  .box :global(.icon) {
    flex: none;
    margin-top: 3px;
    color: var(--danger);
  }

  .body {
    flex: 1;
    min-width: 0;
  }

  .title {
    display: flex;
    flex-wrap: wrap;
    gap: 0 8px;
    font-weight: 600;
  }

  .label {
    color: var(--danger);
    font-weight: 600;
  }

  .hint {
    color: var(--text-2);
  }

  .helps {
    display: flex;
    flex-direction: column;
    gap: 2px;
    margin: 4px 0 0;
    padding-left: 18px;
    color: var(--text-2);
  }

  .helps li::marker {
    color: var(--danger);
  }

  /* In a queue row's details the column's gap already spaces it. */
  .more .helps {
    margin-top: 0;
  }

  summary {
    width: fit-content;
    margin-top: 4px;
    color: var(--muted);
    font-size: 12px;
    cursor: pointer;
  }

  .more {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: 8px;
    margin-top: 6px;
  }

  .message {
    overflow-wrap: anywhere;
    font-size: 13px;
  }

  pre {
    align-self: stretch;
    margin: 0;
    padding: 8px 10px;
    max-height: 180px;
    overflow: auto;
    border: 1px solid var(--hairline);
    border-radius: var(--radius-xs);
    background: var(--well);
    color: var(--text-2);
    font-family: var(--mono);
    font-size: 11px;
    line-height: 1.5;
    white-space: pre-wrap;
    overflow-wrap: anywhere;
    user-select: text;
  }

  /* ---- inline, in a queue row ---- */

  .inline {
    min-width: 0;
    font-size: 12.5px;
  }

  .line {
    display: flex;
    align-items: center;
    gap: 6px;
    min-width: 0;
  }

  .line :global(.icon) {
    flex: none;
    color: var(--danger);
  }

  .what {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    color: var(--text-2);
  }

  .toggle {
    flex: none;
    display: inline-flex;
    align-items: center;
    gap: 3px;
    padding: 0 4px;
    border: 0;
    border-radius: 4px;
    background: transparent;
    color: var(--muted);
    font-size: 12px;
    cursor: pointer;
  }

  .toggle:hover {
    color: var(--text);
  }

  .toggle :global(.chev) {
    transition: transform 0.15s;
  }

  .toggle :global(.chev.open) {
    transform: rotate(180deg);
  }

  /* Where to fix it: the way out of the error, so in a red that can be read
     (5.4:1 on a failed row), like the app's text links. */
  .fix {
    flex: none;
    display: inline-flex;
    align-items: center;
    gap: 4px;
    padding: 0 4px;
    border: 0;
    border-radius: 4px;
    background: transparent;
    color: var(--accent-text);
    font-size: 12px;
    cursor: pointer;
  }

  .fix:hover {
    color: var(--text);
  }

  /* The message and the technical details can be selected and copied. */
  .message,
  .what,
  .hint,
  .helps {
    user-select: text;
  }
</style>
