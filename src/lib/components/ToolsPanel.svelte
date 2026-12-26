<script lang="ts">
  import type { Tool } from "../bindings/Tool";
  import { jobs } from "../jobs.svelte";
  import { tools } from "../tools.svelte";
  import ErrorBox from "./ErrorBox.svelte";
  import Icon from "./Icon.svelte";
  import ToolRow from "./ToolRow.svelte";

  const ORDER: Tool[] = ["ytDlp", "ffmpeg", "deno"];
</script>

<div class="tools">
  <div class="head">
    <p class="muted">
      ดาวน์โหลดจาก GitHub ของผู้พัฒนาแต่ละโปรแกรมโดยตรง และตรวจ SHA-256 ก่อนติดตั้งทุกครั้ง
      สำเนาที่ Syphra ติดตั้งจะถูกใช้ก่อนสำเนาในระบบ
    </p>
    <div class="buttons">
      <button type="button" class="btn btn-xs" onclick={() => tools.refresh()} disabled={tools.loading}>
        <Icon name="search" size={14} /> ตรวจสอบอีกครั้ง
      </button>
      <button
        type="button"
        class="btn btn-xs"
        onclick={() => tools.checkUpdates(true)}
        disabled={tools.checking || tools.installing != null}
      >
        <Icon name="refresh" size={14} class={tools.checking ? "spin" : ""} />
        ตรวจหาอัปเดต
      </button>
    </div>
  </div>

  {#if tools.error}
    <ErrorBox error={tools.error} label="ตรวจสอบไม่สำเร็จ" variant="compact" />
  {/if}
  {#if tools.checkError}
    <ErrorBox error={tools.checkError} label="ตรวจหาอัปเดตไม่สำเร็จ" variant="compact" />
  {/if}

  <ul class="list">
    {#each ORDER as tool (tool)}
      <ToolRow {tool} />
    {/each}
  </ul>
  {#if jobs.counts.running > 0}
    <p class="note muted">อัปเดตเครื่องมือได้เมื่อไม่มีการดาวน์โหลดที่กำลังทำงาน (หยุดชั่วคราวไว้ก่อนได้)</p>
  {/if}
</div>

<style>
  .tools {
    display: flex;
    flex-direction: column;
    gap: 12px;
  }

  .head {
    display: flex;
    align-items: flex-start;
    gap: 12px;
  }

  .head p {
    flex: 1;
    font-size: 13px;
  }

  .buttons {
    flex: none;
    display: flex;
    flex-direction: column;
    align-items: stretch;
    gap: 6px;
  }

  .list {
    list-style: none;
    margin: 0;
    padding: 0;
    border: 1px solid var(--hairline);
    border-radius: var(--radius-lg);
    background: var(--well);
    overflow: hidden;
  }

  .note {
    font-size: 12.5px;
  }
</style>
