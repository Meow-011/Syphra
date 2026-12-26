<script lang="ts">
  import type { DependencyReport } from "../bindings/DependencyReport";
  import Icon from "./Icon.svelte";

  let { report }: { report: DependencyReport } = $props();

  const missing = $derived(
    [report.ytDlp, report.ffmpeg, report.ffprobe]
      .filter((tool) => !tool.found || tool.error)
      .map((tool) => tool.name),
  );
</script>

{#if !report.ready}
  <div class="notice danger" role="status">
    <Icon name="alert" size={18} class="icon" />
    <div>
      <p class="title">ยังดาวน์โหลดไม่ได้: ไม่พบ {missing.join(", ")}</p>
      <p>
        ระหว่างที่ตัวจัดการเครื่องมือในแอปยังไม่เสร็จ ให้รัน <code>scripts\fetch-deps.ps1</code> ในโฟลเดอร์โปรเจกต์
        (ดาวน์โหลดจาก GitHub ทางการและตรวจ SHA-256 ให้) หรือวางไฟล์ไว้ที่
        <code class="path">{report.binDir}</code> แล้วกดปุ่มตรวจสอบอีกครั้งที่มุมขวาบน
      </p>
    </div>
  </div>
{:else if report.ytDlpOutdated}
  <div class="notice warn" role="status">
    <Icon name="alert" size={18} class="icon" />
    <div>
      <p class="title">yt-dlp เวอร์ชัน {report.ytDlp.version} เก่าเกินไป</p>
      <p>YouTube หลายคลิปจะดาวน์โหลดไม่ได้ ควรอัปเดต yt-dlp เป็นเวอร์ชันล่าสุด</p>
    </div>
  </div>
{:else if !report.deno.found || report.deno.error}
  <div class="notice warn" role="status">
    <Icon name="alert" size={18} class="icon" />
    <div>
      <p class="title">ไม่พบ Deno</p>
      <p>yt-dlp ใช้ Deno ถอดรหัสวิดีโอ YouTube ถ้าไม่มี บางคลิปอาจดาวน์โหลดไม่ได้หรือได้คุณภาพต่ำ</p>
    </div>
  </div>
{/if}

<style>
  .notice {
    display: flex;
    gap: 10px;
    padding: 12px 14px;
    border-radius: var(--radius);
  }

  .notice :global(.icon) {
    flex: none;
    margin-top: 3px;
  }

  .danger {
    background: var(--danger-soft);
  }

  .danger :global(.icon) {
    color: var(--danger);
  }

  .warn {
    background: var(--warn-soft);
  }

  .warn :global(.icon) {
    color: var(--warn);
  }

  .title {
    font-weight: 600;
  }

  code {
    font-family: var(--mono);
    font-size: 12px;
    padding: 1px 5px;
    border-radius: 4px;
    background: var(--surface);
    overflow-wrap: anywhere;
    user-select: text;
  }
</style>
