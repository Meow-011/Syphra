<script lang="ts">
  import type { SyphraError } from "../bindings/SyphraError";
  import { errorText } from "../messages";
  import Icon from "./Icon.svelte";

  let { error, compact = false }: { error: SyphraError; compact?: boolean } = $props();

  const text = $derived(errorText[error.code] ?? errorText.unknown);
  let copied = $state(false);

  async function copyDetails() {
    const report = [`${error.code}: ${error.message}`, error.detail ?? ""].join("\n\n").trim();
    try {
      await navigator.clipboard.writeText(report);
      copied = true;
      setTimeout(() => (copied = false), 1500);
    } catch {
      // Clipboard unavailable: the text is still selectable below.
    }
  }
</script>

<div class={["error", { compact }]} role="alert">
  <Icon name="alert" size={compact ? 16 : 18} class="icon" />
  <div class="body">
    <p class="title">{text.title}</p>
    {#if text.hint}
      <p class="hint">{text.hint}</p>
    {/if}
    <details>
      <summary>รายละเอียดทางเทคนิค</summary>
      <p class="message">{error.message}</p>
      {#if error.detail}
        <pre>{error.detail}</pre>
      {/if}
      <button type="button" class="btn btn-sm" onclick={copyDetails}>
        <Icon name={copied ? "check" : "copy"} size={14} />
        {copied ? "คัดลอกแล้ว" : "คัดลอกรายละเอียด"}
      </button>
    </details>
  </div>
</div>

<style>
  .error {
    display: flex;
    gap: 10px;
    padding: 12px 14px;
    border-radius: var(--radius-sm);
    background: var(--danger-soft);
    color: var(--text);
  }

  .error.compact {
    padding: 8px 10px;
    font-size: 13px;
  }

  .error :global(.icon) {
    flex: none;
    margin-top: 3px;
    color: var(--danger);
  }

  .body {
    min-width: 0;
    flex: 1;
  }

  .title {
    font-weight: 600;
  }

  .hint {
    color: var(--muted);
  }

  details {
    margin-top: 4px;
  }

  summary {
    cursor: pointer;
    color: var(--muted);
    font-size: 12px;
    width: fit-content;
  }

  .message {
    margin: 6px 0;
    overflow-wrap: anywhere;
  }

  pre {
    margin: 0 0 8px;
    padding: 8px;
    max-height: 180px;
    overflow: auto;
    border-radius: 6px;
    background: var(--surface);
    font-family: var(--mono);
    font-size: 11px;
    line-height: 1.5;
    white-space: pre-wrap;
    overflow-wrap: anywhere;
    user-select: text;
  }
</style>
