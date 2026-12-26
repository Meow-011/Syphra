<script lang="ts">
  import type { DependencyReport } from "../bindings/DependencyReport";
  import { formatBytes } from "../format";
  import { toolText } from "../messages";
  import { tools } from "../tools.svelte";
  import ErrorBox from "./ErrorBox.svelte";
  import Icon from "./Icon.svelte";

  let { report, onOpenTools }: { report: DependencyReport; onOpenTools: () => void } = $props();

  const missing = $derived(tools.missing);
  const autoInstallable = $derived(missing.filter((t) => tools.installable(t)));
  const manualOnly = $derived(missing.filter((t) => !tools.installable(t)));
  const required = $derived(missing.filter((t) => t !== "deno"));
  const progressText = $derived.by(() => {
    const state = tools.installing;
    if (!state) return "";
    const name = toolText[state.tool].name;
    const p = state.progress;
    if (p?.stage === "downloading") {
      return `กำลังดาวน์โหลด ${name} ${formatBytes(p.received)}${p.total ? ` / ${formatBytes(p.total)}` : ""}`;
    }
    if (p?.stage === "verifying") return `กำลังตรวจ SHA-256 ของ ${name}…`;
    if (p?.stage === "extracting" || p?.stage === "installing") return `กำลังติดตั้ง ${name}…`;
    return `กำลังเริ่มติดตั้ง ${name}…`;
  });
</script>

{#if missing.length || report.ytDlpOutdated}
  <div class={["notice", required.length ? "danger" : "warn"]} role="status">
    <Icon name="alert" size={18} class="icon" />
    <div class="body">
      {#if required.length}
        <p class="title">
          <span class="label">ยังดาวน์โหลดไม่ได้</span>
          ไม่พบ {required.map((t) => toolText[t].name).join(" และ ")}
        </p>
      {:else if missing.includes("deno")}
        <p class="title">ไม่พบ Deno</p>
        <p class="text">yt-dlp ใช้ Deno ถอดรหัสวิดีโอ YouTube ถ้าไม่มี บางคลิปอาจดาวน์โหลดไม่ได้หรือได้คุณภาพต่ำ</p>
      {:else}
        <p class="title">yt-dlp เวอร์ชัน {report.ytDlp.version} เก่าเกินไป</p>
        <p class="text">YouTube หลายคลิปจะดาวน์โหลดไม่ได้ ควรอัปเดตเป็นเวอร์ชันล่าสุด</p>
      {/if}

      {#if tools.installing}
        <p class="progress"><Icon name="refresh" size={14} class="spin" /> {progressText}</p>
      {:else if autoInstallable.length}
        <p class="text">Syphra ติดตั้งให้ได้: ดาวน์โหลดจาก GitHub ทางการ และตรวจ SHA-256 ก่อนใช้งาน</p>
      {/if}
      {#if manualOnly.includes("ffmpeg")}
        <p class="text">FFmpeg บน macOS ให้ติดตั้งด้วย Homebrew: <code>brew install ffmpeg</code> แล้วกดตรวจสอบอีกครั้ง</p>
      {/if}
      {#if tools.installError}
        <ErrorBox error={tools.installError.error} label="ติดตั้งไม่สำเร็จ" variant="compact" />
      {/if}

      <div class="actions">
        {#if autoInstallable.length && !tools.installing}
          <button type="button" class="btn btn-primary btn-sm" onclick={() => tools.installMissing()}>
            <Icon name="download" size={14} />
            ติดตั้ง {autoInstallable.map((t) => toolText[t].name).join(", ")}
          </button>
        {:else if report.ytDlpOutdated && !missing.length && !tools.installing}
          <button type="button" class="btn btn-primary btn-sm" onclick={() => tools.install("ytDlp")}>
            <Icon name="arrowUp" size={14} /> อัปเดต yt-dlp
          </button>
        {/if}
        {#if tools.installing}
          <button type="button" class="btn btn-sm" onclick={() => tools.cancelInstall()}>ยกเลิก</button>
        {:else}
          <button type="button" class="btn btn-sm" onclick={() => tools.refresh()} disabled={tools.loading}>
            <Icon name="refresh" size={14} class={tools.loading ? "spin" : ""} /> ตรวจสอบอีกครั้ง
          </button>
        {/if}
        <button type="button" class="btn btn-sm btn-ghost" onclick={onOpenTools}>รายละเอียด</button>
      </div>
    </div>
  </div>
{/if}

<style>
  .notice {
    display: flex;
    gap: 12px;
    padding: 14px 16px;
    border: 1px solid;
    border-radius: var(--radius-lg);
  }

  .notice :global(.icon) {
    flex: none;
    margin-top: 3px;
  }

  .body {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 4px;
  }

  .danger {
    border-color: #3a1d21;
    background: var(--danger-soft);
  }

  .danger :global(.icon),
  .label {
    color: var(--danger);
  }

  .warn {
    border-color: #3d3020;
    background: var(--warn-soft);
  }

  .warn :global(.icon) {
    color: var(--warn);
  }

  .title {
    display: flex;
    flex-wrap: wrap;
    gap: 0 8px;
    font-weight: 600;
  }

  .text {
    color: var(--text-2);
  }

  .progress {
    display: flex;
    align-items: center;
    gap: 6px;
    color: var(--text-2);
  }

  .actions {
    display: flex;
    gap: 6px;
    margin-top: 6px;
    flex-wrap: wrap;
  }

  code {
    padding: 1px 5px;
    border-radius: 4px;
    background: var(--well);
    font-family: var(--mono);
    font-size: 12px;
    user-select: text;
  }
</style>
