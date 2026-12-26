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
    <button
      type="button"
      class="btn btn-sm"
      onclick={() => tools.checkUpdates(true)}
      disabled={tools.checking || tools.installing != null}
    >
      <Icon name="refresh" size={14} class={tools.checking ? "spin" : ""} />
      ตรวจหาอัปเดต
    </button>
  </div>

  {#if tools.checkError}
    <ErrorBox error={tools.checkError} compact />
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

  .list {
    list-style: none;
    margin: 0;
    padding: 0;
    display: flex;
    flex-direction: column;
    gap: 8px;
  }

  .note {
    font-size: 12px;
  }
</style>
