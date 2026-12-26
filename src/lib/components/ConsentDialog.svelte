<script lang="ts">
  import Icon from "./Icon.svelte";

  let {
    open = $bindable(false),
    onAccept,
  }: {
    open?: boolean;
    /** The user agreed; the download they asked for goes ahead. */
    onAccept: () => void;
  } = $props();

  let dialog = $state<HTMLDialogElement>();
  let accept = $state<HTMLButtonElement>();

  $effect(() => {
    if (!dialog) return;
    if (open && !dialog.open) {
      dialog.showModal();
      accept?.focus();
    } else if (!open && dialog.open) {
      dialog.close();
    }
  });
</script>

<dialog bind:this={dialog} class="consent" aria-labelledby="consent-title" aria-describedby="consent-text" onclose={() => (open = false)}>
  <div class="body">
    <span class="icon"><Icon name="shield" size={22} /></span>
    <div class="text">
      <h2 id="consent-title">ก่อนเริ่มดาวน์โหลดครั้งแรก</h2>
      <p id="consent-text">
        ใช้ Syphra กับเนื้อหาที่คุณมีสิทธิ์ดาวน์โหลดเท่านั้น เช่น ผลงานของคุณเอง เนื้อหาที่เจ้าของอนุญาต
        หรือเผยแพร่ด้วยสัญญาอนุญาตที่เปิดให้นำไปใช้ได้ (เช่น Creative Commons)
      </p>
      <p class="muted">โปรดเคารพลิขสิทธิ์และข้อกำหนดการใช้งานของแต่ละเว็บไซต์ ข้อความนี้จะแสดงครั้งเดียว</p>
    </div>
  </div>
  <footer>
    <button type="button" class="btn btn-ghost" onclick={() => (open = false)}>ยกเลิก</button>
    <button
      type="button"
      class="btn btn-primary"
      bind:this={accept}
      onclick={() => {
        open = false;
        onAccept();
      }}
    >
      รับทราบ ดาวน์โหลดต่อ
    </button>
  </footer>
</dialog>

<style>
  .consent {
    width: min(500px, calc(100vw - 32px));
  }

  .body {
    display: flex;
    gap: 14px;
    padding: 20px 20px 16px;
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

  .text {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }

  h2 {
    font-size: 17px;
    font-weight: 600;
  }

  .text p:not(.muted) {
    color: var(--text-2);
  }

  .muted {
    font-size: 13px;
  }

  footer {
    display: flex;
    justify-content: flex-end;
    gap: 8px;
    padding: 12px 16px;
    border-top: 1px solid var(--hairline);
  }
</style>
