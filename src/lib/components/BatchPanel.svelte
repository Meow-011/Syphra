<script lang="ts">
  import { batch, type BatchItem } from "../batch.svelte";
  import { errorText, shortLink } from "../messages";
  import Icon, { type IconName } from "./Icon.svelte";

  let {
    onOpen,
    onClose,
  }: {
    /** Open one link on its own (a playlist, to choose its clips). */
    onOpen: (url: string) => void;
    onClose: () => void;
  } = $props();

  const STATE: Record<BatchItem["state"], { text: string; icon: IconName; tone: string }> = {
    pending: { text: "รอเพิ่มเข้าคิว", icon: "clock", tone: "muted" },
    fetching: { text: "กำลังดึงข้อมูล", icon: "refresh", tone: "busy" },
    queued: { text: "เข้าคิวแล้ว", icon: "check", tone: "ok" },
    failed: { text: "ไม่สำเร็จ", icon: "alert", tone: "bad" },
    playlist: { text: "เป็นเพลย์ลิสต์", icon: "list", tone: "muted" },
    live: { text: "ไลฟ์ · ข้าม", icon: "info", tone: "muted" },
  };
</script>

<div class="batch">
  <div class="head">
    <span class="icon"><Icon name="layers" size={20} /></span>
    <div class="meta">
      <h2>ลิงก์หลายรายการ</h2>
      <p class="muted">
        <span class="num">{batch.items.length}</span> ลิงก์
        {#if batch.queued}· เข้าคิวแล้ว <span class="num">{batch.queued}</span>{/if}
        {#if batch.running}· กำลังตรวจ <span class="num">{batch.done + 1}</span>/<span class="num">{batch.items.length}</span>{/if}
      </p>
    </div>
    <button
      type="button"
      class="btn btn-ghost btn-icon btn-sm close"
      onclick={onClose}
      disabled={batch.running}
      title="ปิด"
      aria-label="ปิดรายการลิงก์"
    >
      <Icon name="close" size={16} />
    </button>
  </div>

  <ul class="links" aria-label="ลิงก์ที่จะดาวน์โหลด">
    {#each batch.items as item, i (item.url)}
      <li class={["link", item.state]}>
        <span class="index num">{i + 1}</span>
        <span class="text">
          <span class="title" title={item.url}>{item.title ?? shortLink(item.url)}</span>
          {#if item.state === "failed" && item.error}
            <span class="why">{(errorText[item.error.code] ?? errorText.unknown).title}</span>
          {/if}
        </span>
        <span class={["state", STATE[item.state].tone]}>
          <Icon name={STATE[item.state].icon} size={13} class={item.state === "fetching" ? "spin" : ""} />
          {STATE[item.state].text}
        </span>
        {#if item.state === "playlist"}
          <button type="button" class="btn btn-xs" onclick={() => onOpen(item.url)} disabled={batch.running}>
            เลือกคลิป
          </button>
        {:else if !batch.running && (item.state === "pending" || item.state === "failed")}
          <button
            type="button"
            class="btn btn-ghost btn-icon btn-xs remove"
            onclick={() => batch.remove(item.url)}
            title="เอาออก"
            aria-label="เอาลิงก์นี้ออก"
          >
            <Icon name="close" size={14} />
          </button>
        {/if}
      </li>
    {/each}
  </ul>
  <p class="tip muted">ดึงข้อมูลทีละลิงก์แล้วเพิ่มเข้าคิวทันที เพลย์ลิสต์ต้องเลือกคลิปเองก่อน</p>
</div>

<style>
  .batch {
    display: flex;
    flex-direction: column;
    gap: 12px;
  }

  .head {
    display: flex;
    align-items: center;
    gap: 12px;
  }

  .icon {
    flex: none;
    display: grid;
    place-items: center;
    width: 44px;
    height: 44px;
    border-radius: var(--radius);
    background: var(--field);
    color: var(--accent-text);
  }

  .meta {
    flex: 1;
    min-width: 0;
  }

  h2 {
    font-size: 17px;
    font-weight: 600;
  }

  .meta p {
    font-size: 13px;
  }

  .close {
    flex: none;
    align-self: flex-start;
    margin: -6px -6px 0 0;
  }

  .links {
    list-style: none;
    margin: 0;
    padding: 4px;
    max-height: 300px;
    overflow-y: auto;
    border: 1px solid var(--hairline);
    border-radius: var(--radius);
    background: var(--well);
    display: flex;
    flex-direction: column;
    gap: 2px;
  }

  .link {
    display: flex;
    align-items: center;
    gap: 12px;
    min-height: 40px;
    padding: 4px 6px 4px 10px;
    border-radius: 7px;
  }

  .index {
    flex: none;
    min-width: 1.6em;
    text-align: right;
    color: var(--subtle);
    font-size: 12px;
  }

  .text {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
  }

  .title,
  .why {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .title {
    font-size: 13.5px;
  }

  .why {
    color: var(--text-2);
    font-size: 12px;
  }

  .state {
    flex: none;
    display: inline-flex;
    align-items: center;
    gap: 5px;
    font-size: 12.5px;
  }

  .state.muted {
    color: var(--muted);
  }

  .state.busy {
    color: var(--text);
  }

  .state.ok {
    color: var(--ok);
  }

  .state.bad {
    color: var(--danger);
    font-weight: 600;
  }

  .remove {
    width: 30px;
  }

  .tip {
    font-size: 12.5px;
  }
</style>
