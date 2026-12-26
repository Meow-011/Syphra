<script lang="ts">
  import type { DependencyReport } from "../bindings/DependencyReport";
  import type { ToolStatus } from "../bindings/ToolStatus";
  import Icon from "./Icon.svelte";

  let {
    report,
    loading,
    onRefresh,
  }: { report: DependencyReport | null; loading: boolean; onRefresh: () => void } = $props();

  type Level = "ok" | "warn" | "missing";

  function level(tool: ToolStatus, optional = false): Level {
    if (tool.found && !tool.error) return "ok";
    return optional ? "warn" : "missing";
  }

  function tooltip(tool: ToolStatus): string {
    if (!tool.found) return `ไม่พบ ${tool.name}`;
    const where = tool.source === "app" ? "ของ Syphra" : "จากระบบ (PATH)";
    return [`${tool.name} ${tool.version ?? ""}`.trim(), `${where}: ${tool.path}`, tool.error]
      .filter(Boolean)
      .join("\n");
  }

  const chips = $derived(
    report
      ? [
          {
            label: "yt-dlp",
            tool: report.ytDlp,
            level: report.ytDlpOutdated ? ("warn" as Level) : level(report.ytDlp),
          },
          { label: "FFmpeg", tool: report.ffmpeg, level: level(report.ffmpeg) },
          { label: "Deno", tool: report.deno, level: level(report.deno, true) },
        ]
      : [],
  );
</script>

<div class="deps" aria-label="สถานะเครื่องมือ">
  {#each chips as chip (chip.label)}
    <span class="chip {chip.level}" title={tooltip(chip.tool)}>
      <span class="dot" aria-hidden="true"></span>
      {chip.label}
      <span class="version">{chip.tool.found ? (chip.tool.version ?? "") : "ไม่พบ"}</span>
    </span>
  {/each}
  <button
    type="button"
    class="btn btn-ghost btn-icon"
    onclick={onRefresh}
    disabled={loading}
    title="ตรวจสอบเครื่องมืออีกครั้ง"
    aria-label="ตรวจสอบเครื่องมืออีกครั้ง"
  >
    <Icon name="refresh" class={loading ? "spin" : ""} />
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
    cursor: default;
  }

  .version {
    color: var(--muted);
    font-weight: 400;
    max-width: 120px;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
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
