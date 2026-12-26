<script lang="ts">
  import type { Tool } from "../bindings/Tool";
  import type { ToolStatus } from "../bindings/ToolStatus";
  import { toolText } from "../messages";
  import { tools } from "../tools.svelte";
  import Icon from "./Icon.svelte";

  let { onOpen }: { onOpen: () => void } = $props();

  type Level = "ok" | "warn" | "missing";
  const ORDER: Tool[] = ["ytDlp", "ffmpeg", "deno"];

  function tooltip(tool: ToolStatus, outdated: boolean): string {
    if (!tool.found) return `ไม่พบ ${tool.name} · คลิกเพื่อติดตั้ง`;
    const where = tool.source === "app" ? "ของ Syphra" : "จากระบบ";
    return [
      `${tool.name} ${tool.version ?? ""}`.trim(),
      `${where}: ${tool.path}`,
      tool.error,
      outdated ? "มีเวอร์ชันใหม่ · คลิกเพื่ออัปเดต" : null,
    ]
      .filter(Boolean)
      .join("\n");
  }

  const chips = $derived.by(() => {
    const report = tools.report;
    if (!report) return [];
    return ORDER.map((tool) => {
      const status = tools.status(tool)!;
      const missing = tools.missing.includes(tool);
      const outdated = tools.outdated.includes(tool) || (tool === "ytDlp" && report.ytDlpOutdated);
      const level: Level = missing ? (tool === "deno" ? "warn" : "missing") : outdated ? "warn" : "ok";
      return { tool, status, level, outdated };
    });
  });
</script>

<div class="deps" aria-label="สถานะเครื่องมือ">
  {#each chips as chip (chip.tool)}
    <button
      type="button"
      class="chip {chip.level}"
      title={tooltip(chip.status, chip.outdated)}
      onclick={onOpen}
    >
      <span class="dot" aria-hidden="true"></span>
      {toolText[chip.tool].name}
      <span class="version">{chip.status.found ? (chip.status.version ?? "") : "ไม่พบ"}</span>
      {#if chip.outdated}<Icon name="arrowUp" size={13} class="up" />{/if}
    </button>
  {/each}
  <button
    type="button"
    class="btn btn-ghost btn-icon"
    onclick={() => tools.refresh()}
    disabled={tools.loading}
    title="ตรวจสอบเครื่องมืออีกครั้ง"
    aria-label="ตรวจสอบเครื่องมืออีกครั้ง"
  >
    <Icon name="refresh" class={tools.loading ? "spin" : ""} />
  </button>
</div>

<style>
  .deps {
    display: flex;
    align-items: center;
    gap: 6px;
    flex-wrap: wrap;
    justify-content: flex-end;
  }

  .chip {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    height: 26px;
    padding: 0 10px;
    border: 1px solid var(--border);
    border-radius: 999px;
    background: var(--surface);
    font-size: 12px;
    font-weight: 600;
    cursor: pointer;
  }

  .chip:hover {
    border-color: var(--border-strong);
  }

  .version {
    color: var(--muted);
    font-weight: 400;
    max-width: 120px;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .chip :global(.up) {
    color: var(--warn);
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

  .missing .dot {
    background: var(--danger);
  }
</style>
