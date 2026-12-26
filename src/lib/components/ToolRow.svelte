<script lang="ts">
  import type { Tool } from "../bindings/Tool";
  import { formatBytes } from "../format";
  import { jobs } from "../jobs.svelte";
  import { toolText } from "../messages";
  import { tools } from "../tools.svelte";
  import ErrorBox from "./ErrorBox.svelte";
  import Icon from "./Icon.svelte";

  let { tool }: { tool: Tool } = $props();

  const status = $derived(tools.status(tool));
  const update = $derived(tools.update(tool));
  const installing = $derived(tools.installing?.tool === tool);
  const missing = $derived(tools.missing.includes(tool));
  const busyJobs = $derived(jobs.counts.running > 0);
  const source = $derived(!status?.found ? "ไม่พบ" : status.source === "app" ? "ติดตั้งโดย Syphra" : "จากระบบ");

  const stage = $derived.by(() => {
    const p = tools.installing?.progress;
    if (!installing) return "";
    if (!p) return "กำลังเริ่ม…";
    switch (p.stage) {
      case "downloading":
        return p.total
          ? `กำลังดาวน์โหลด ${formatBytes(p.received)} / ${formatBytes(p.total)}`
          : `กำลังดาวน์โหลด ${formatBytes(p.received)}`;
      case "verifying":
        return "กำลังตรวจ SHA-256…";
      case "extracting":
        return "กำลังแตกไฟล์…";
      case "installing":
        return "กำลังติดตั้ง…";
    }
  });

  const percent = $derived.by(() => {
    const p = tools.installing?.progress;
    if (!installing || p?.stage !== "downloading" || !p.total) return null;
    return Math.min(100, (p.received / p.total) * 100);
  });
</script>

<li class="tool">
  <div class="info">
    <p class="name">
      {toolText[tool].name}
      {#if missing}
        <span class="badge danger"><Icon name="alert" size={12} /> ไม่พบ</span>
      {:else if update?.updateAvailable}
        <span class="badge warn">มีเวอร์ชันใหม่</span>
      {:else if update && !update.error}
        <span class="badge ok"><Icon name="check" size={12} /> ล่าสุดแล้ว</span>
      {/if}
    </p>
    <p class="muted small">{toolText[tool].role}</p>
    <p class="small num">
      <span class="muted">ที่ใช้อยู่:</span>
      {status?.found ? (status.version ?? "?") : "–"}
      <span class="muted">({source})</span>
      {#if update?.latest}
        <span class="muted">· ล่าสุด:</span>
        {update.latest}
        {#if update.sizeBytes}<span class="muted">({formatBytes(update.sizeBytes)})</span>{/if}
      {/if}
    </p>
    {#if status?.path}
      <p class="path small muted" title={status.path}><span dir="ltr">{status.path}</span></p>
    {/if}
    {#if status?.error}
      <p class="small warn-text">{status.error}</p>
    {/if}
    {#if update?.error}
      <p class="small warn-text">ตรวจหาเวอร์ชันใหม่ไม่ได้: {update.error}</p>
    {/if}
    {#if installing}
      <div class="progress">
        <div class={["bar", { indeterminate: percent == null }]}>
          <div class="fill" style:width={percent != null ? `${percent}%` : null}></div>
        </div>
        <span class="small num">{stage}</span>
      </div>
    {/if}
    {#if tools.installError?.tool === tool}
      <ErrorBox error={tools.installError.error} label="ติดตั้งไม่สำเร็จ" variant="compact" />
    {/if}
  </div>
  <div class="action">
    {#if installing}
      <button type="button" class="btn btn-xs" onclick={() => tools.cancelInstall()}>ยกเลิก</button>
    {:else if !tools.installable(tool)}
      {#if tool === "ffmpeg" && tools.os === "macos"}
        <span class="small muted manual">ติดตั้งด้วย Homebrew:<br /><code>brew install ffmpeg</code></span>
      {:else}
        <span class="small muted manual">ไม่มีเวอร์ชันสำหรับระบบนี้</span>
      {/if}
    {:else}
      <button
        type="button"
        class={["btn btn-xs", { "btn-primary": missing || update?.updateAvailable }]}
        onclick={() => tools.install(tool)}
        disabled={tools.installing != null || busyJobs}
        title={busyJobs ? "หยุดการดาวน์โหลดที่กำลังทำงานก่อน" : ""}
      >
        <Icon name={missing ? "download" : "arrowUp"} size={14} />
        {missing ? "ติดตั้ง" : update?.updateAvailable ? "อัปเดต" : "ติดตั้งใหม่"}
      </button>
    {/if}
  </div>
</li>

<style>
  .tool {
    display: flex;
    gap: 12px;
    padding: 12px 14px;
    border-top: 1px solid var(--divider);
  }

  .tool:first-child {
    border-top: 0;
  }

  .info {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 2px;
  }

  .name {
    display: flex;
    align-items: center;
    gap: 8px;
    font-weight: 600;
  }

  .small {
    font-size: 12.5px;
  }

  .path {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    direction: rtl;
    text-align: left;
  }

  .badge {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    height: 20px;
    padding: 0 7px;
    border-radius: 5px;
    font-size: 11.5px;
    font-weight: 600;
  }

  .badge.ok {
    background: var(--ok-soft);
    color: var(--ok);
  }

  .badge.warn {
    background: var(--warn-soft);
    color: var(--warn);
  }

  .badge.danger {
    background: var(--danger-soft);
    color: var(--danger);
  }

  .warn-text {
    color: var(--warn);
    overflow-wrap: anywhere;
  }

  .action {
    flex: none;
    display: flex;
    align-items: flex-start;
  }

  .manual {
    text-align: right;
  }

  code {
    font-family: var(--mono);
    user-select: text;
  }

  .progress {
    display: flex;
    flex-direction: column;
    gap: 4px;
    margin-top: 6px;
  }

  .bar {
    position: relative;
    height: 4px;
    border-radius: 2px;
    background: var(--bar-track);
    overflow: hidden;
  }

  .fill {
    height: 100%;
    width: 0;
    background: var(--accent);
    transition: width 0.2s linear;
  }

  .indeterminate .fill {
    position: absolute;
    width: 30%;
    animation: slide 1.4s ease-in-out infinite;
  }

  @keyframes slide {
    from {
      left: -30%;
    }
    to {
      left: 100%;
    }
  }
</style>
