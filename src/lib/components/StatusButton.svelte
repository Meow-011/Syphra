<script lang="ts">
  import type { Tool } from "../bindings/Tool";
  import { toolText } from "../messages";
  import { tools } from "../tools.svelte";
  import Icon from "./Icon.svelte";

  let { onOpen }: { onOpen: () => void } = $props();

  type Level = "ok" | "warn" | "error" | "busy";
  const ORDER: Tool[] = ["ytDlp", "ffmpeg", "deno"];

  const current = $derived.by((): { level: Level; text: string } => {
    const report = tools.report;
    if (tools.installing) {
      return { level: "busy", text: `Installing ${toolText[tools.installing.tool].name}` };
    }
    if (!report) {
      return tools.error
        ? { level: "error", text: "Couldn't check tools" }
        : { level: "busy", text: "Checking tools" };
    }
    const required = tools.missing.filter((t) => t !== "deno");
    if (required.length) return { level: "error", text: `Missing ${required.map((t) => toolText[t].name).join(", ")}` };
    if (report.ytDlpOutdated) return { level: "warn", text: "yt-dlp is out of date" };
    if (tools.missing.includes("deno")) return { level: "warn", text: "Deno not found" };
    if (tools.outdated.length) return { level: "warn", text: "Tool updates available" };
    return { level: "ok", text: "Tools ready" };
  });

  const details = $derived.by(() => {
    if (!tools.report) return "";
    return ORDER.map((tool) => {
      const s = tools.status(tool);
      const name = toolText[tool].name;
      if (!s?.found) return `${name}: not found`;
      const newer = tools.update(tool)?.updateAvailable ? " · update available" : "";
      return `${name} ${s.version ?? ""}${newer}`.trim();
    }).join("\n");
  });
</script>

<button
  type="button"
  class={["status", current.level]}
  onclick={onOpen}
  title={details ? `${details}\nClick for details` : undefined}
>
  {#if current.level === "busy"}
    <Icon name="refresh" size={13} class="spin" />
  {:else}
    <span class="dot" aria-hidden="true"></span>
  {/if}
  {current.text}
</button>

<style>
  .status {
    display: inline-flex;
    align-items: center;
    gap: 8px;
    height: 32px;
    padding: 0 12px;
    border: 1px solid var(--border);
    border-radius: var(--radius-sm);
    background: transparent;
    color: var(--muted);
    font-size: 13px;
    white-space: nowrap;
    cursor: pointer;
    transition:
      border-color 0.12s,
      color 0.12s;
  }

  .status:hover {
    border-color: var(--border-hover);
    color: var(--text);
  }

  .dot {
    width: 7px;
    height: 7px;
    border-radius: 50%;
    background: var(--ok);
  }

  .warn .dot {
    background: var(--warn);
  }

  .error {
    color: var(--text-2);
  }

  .error .dot {
    background: var(--danger);
  }
</style>
