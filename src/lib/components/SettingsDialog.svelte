<script lang="ts" module>
  export type SettingsTab = "general" | "tools" | "network" | "about";
</script>

<script lang="ts">
  import { api, toSyphraError } from "../api";
  import type { AppInfo } from "../bindings/AppInfo";
  import type { Browser } from "../bindings/Browser";
  import type { CookieMode } from "../bindings/CookieMode";
  import type { Settings } from "../bindings/Settings";
  import type { SyphraError } from "../bindings/SyphraError";
  import { browserText, cookieModeText } from "../messages";
  import { settings } from "../settings.svelte";
  import ErrorBox from "./ErrorBox.svelte";
  import Icon, { type IconName } from "./Icon.svelte";
  import ToolsPanel from "./ToolsPanel.svelte";

  let { open = $bindable(false), tab = $bindable<SettingsTab>("general") }: { open?: boolean; tab?: SettingsTab } =
    $props();

  const TABS: { id: SettingsTab; label: string; icon: IconName }[] = [
    { id: "general", label: "ทั่วไป", icon: "sliders" },
    { id: "tools", label: "เครื่องมือ", icon: "wrench" },
    { id: "network", label: "เครือข่ายและคุกกี้", icon: "globe" },
    { id: "about", label: "เกี่ยวกับ", icon: "info" },
  ];
  const MODES: CookieMode[] = ["off", "whenNeeded", "always"];

  let dialog = $state<HTMLDialogElement>();
  let info = $state<AppInfo | null>(null);
  let localError = $state<SyphraError | null>(null);

  const s = $derived(settings.value);
  const net = $derived(s?.network);
  const source = $derived(net?.cookieSource);
  const browsers = $derived(
    (Object.keys(browserText) as Browser[]).filter((b) => b !== "safari" || info?.os === "macos"),
  );

  // Text fields save when they lose focus (or on Enter), not on every keystroke.
  let proxyText = $state("");
  let profileText = $state("");
  $effect(() => {
    if (!open) return;
    proxyText = settings.value?.network.proxy ?? "";
    const src = settings.value?.network.cookieSource;
    profileText = src?.kind === "browser" ? (src.profile ?? "") : "";
  });

  $effect(() => {
    if (!dialog) return;
    if (open && !dialog.open) {
      dialog.showModal();
      localError = null;
      if (!info) api.appInfo().then((i) => (info = i)).catch(() => {});
    } else if (!open && dialog.open) {
      dialog.close();
    }
  });

  async function attempt(action: () => Promise<unknown>) {
    localError = null;
    try {
      await action();
    } catch (error) {
      localError = toSyphraError(error);
    }
  }

  function toggle(key: "resumeOnStartup" | "checkUpdatesOnStart" | "notifyOnFinish" | "suggestClipboardLinks") {
    return (event: Event & { currentTarget: HTMLInputElement }) => {
      const on = event.currentTarget.checked;
      void settings.update((d: Settings) => {
        d[key] = on;
      });
    };
  }

  function chooseFolder() {
    void attempt(async () => {
      const picked = await api.pickFolder(settings.destDir || null);
      if (picked) await settings.update((d) => (d.destDir = picked));
    });
  }

  function useBrowser(browser: Browser) {
    void settings.update((d) => {
      const profile = d.network.cookieSource.kind === "browser" ? d.network.cookieSource.profile : null;
      d.network.cookieSource = { kind: "browser", browser, profile };
    });
  }

  function chooseCookieFile() {
    void attempt(async () => {
      const path = await api.pickCookieFile();
      if (path) await settings.update((d) => (d.network.cookieSource = { kind: "file", path }));
    });
  }

  function saveProfile() {
    void settings.update((d) => {
      if (d.network.cookieSource.kind === "browser") {
        d.network.cookieSource.profile = profileText.trim() || null;
      }
    });
  }

  function saveProxy() {
    void settings.update((d) => (d.network.proxy = proxyText.trim() || null));
  }
</script>

<dialog
  bind:this={dialog}
  class="settings"
  aria-labelledby="settings-title"
  onclose={() => (open = false)}
  onclick={(e) => e.target === dialog && (open = false)}
>
  <header>
    <h2 id="settings-title">การตั้งค่า</h2>
    <button type="button" class="btn btn-ghost btn-icon btn-sm" onclick={() => (open = false)} aria-label="ปิด">
      <Icon name="close" />
    </button>
  </header>

  <div class="layout">
    <nav aria-label="หมวดการตั้งค่า">
      {#each TABS as t (t.id)}
        <button
          type="button"
          class={["tab", { selected: tab === t.id }]}
          aria-current={tab === t.id ? "page" : undefined}
          onclick={() => (tab = t.id)}
        >
          <Icon name={t.icon} size={15} class="tab-icon" />
          {t.label}
        </button>
      {/each}
    </nav>

    <div class="content">
      {#if settings.error}
        <ErrorBox error={settings.error} label="บันทึกไม่สำเร็จ" variant="compact" />
      {/if}
      {#if localError}
        <ErrorBox error={localError} variant="compact" />
      {/if}

      {#if !s || !net || !source}
        <p class="muted">กำลังโหลด…</p>
      {:else if tab === "general"}
        <section>
          <h3>โฟลเดอร์ดาวน์โหลด</h3>
          <div class="path-row">
            <Icon name="folder" class="row-icon" />
            <span class="path" title={settings.destDir}><span dir="ltr">{settings.destDir || "ยังไม่ได้เลือก"}</span></span>
            <button type="button" class="btn btn-xs" onclick={chooseFolder}>เปลี่ยน…</button>
          </div>
        </section>

        <section>
          <h3 id="parallel-label">ดาวน์โหลดพร้อมกัน</h3>
          <div class="segments" role="radiogroup" aria-labelledby="parallel-label">
            {#each [1, 2, 3] as n (n)}
              <button
                type="button"
                role="radio"
                aria-checked={s.parallelDownloads === n}
                class={["segment", { selected: s.parallelDownloads === n }]}
                onclick={() => settings.update((d) => (d.parallelDownloads = n))}
              >
                {n}
              </button>
            {/each}
          </div>
          <p class="hint">ที่เหลือจะรอคิว มากเกินไปอาจทำให้ YouTube ขอยืนยันว่าไม่ใช่บอท</p>
        </section>

        <section>
          <h3>เมื่อดาวน์โหลดเสร็จ</h3>
          <label class="check">
            <input type="checkbox" checked={s.notifyOnFinish} onchange={toggle("notifyOnFinish")} />
            <span>
              แจ้งเตือนเมื่อคิวดาวน์โหลดเสร็จ
              <span class="hint block">เฉพาะตอนที่ไม่ได้เปิดหน้าต่าง Syphra อยู่ด้านหน้า ถ้าโหลดหลายคลิปจะแจ้งครั้งเดียวตอนจบ</span>
            </span>
          </label>
        </section>

        <section>
          <h3>คลิปบอร์ด</h3>
          <label class="check">
            <input type="checkbox" checked={s.suggestClipboardLinks} onchange={toggle("suggestClipboardLinks")} />
            <span>
              เสนอลิงก์ที่คัดลอกไว้เมื่อกลับมาที่ Syphra
              <span class="hint block">อ่านเฉพาะลิงก์ในคลิปบอร์ด ไม่เก็บและไม่บันทึกลง log จะดึงข้อมูลเมื่อคุณกดใช้ลิงก์เท่านั้น</span>
            </span>
          </label>
        </section>

        <section>
          <h3>เมื่อเปิดแอป</h3>
          <label class="check">
            <input type="checkbox" checked={s.resumeOnStartup} onchange={toggle("resumeOnStartup")} />
            <span>
              ดาวน์โหลดที่ค้างไว้ต่อโดยอัตโนมัติ
              <span class="hint block">ถ้าไม่เลือก จะหยุดชั่วคราวไว้ให้กดดาวน์โหลดต่อเอง</span>
            </span>
          </label>
          <label class="check">
            <input type="checkbox" checked={s.checkUpdatesOnStart} onchange={toggle("checkUpdatesOnStart")} />
            <span>ตรวจหาเวอร์ชันใหม่ของ yt-dlp, FFmpeg และ Deno</span>
          </label>
        </section>
      {:else if tab === "tools"}
        <ToolsPanel />
      {:else if tab === "network"}
        <section>
          <h3><Icon name="cookie" size={15} /> คุกกี้ของเบราว์เซอร์</h3>
          <p class="hint">
            ใช้สำหรับคลิปที่ต้องลงชื่อเข้าใช้ เช่น จำกัดอายุหรือสำหรับสมาชิก Syphra ไม่เก็บคุกกี้ไว้เอง
            และไม่บันทึกลงไฟล์ log ใช้กับบัญชีและเนื้อหาของคุณเองเท่านั้น
          </p>
          <div class="options">
            {#each MODES as mode (mode)}
              <label class={["option", { selected: net.cookieMode === mode }]}>
                <input
                  type="radio"
                  name="cookie-mode"
                  checked={net.cookieMode === mode}
                  onchange={() => settings.update((d) => (d.network.cookieMode = mode))}
                />
                <span>
                  <span class="option-title">{cookieModeText[mode].title}</span>
                  <span class="hint block">{cookieModeText[mode].detail}</span>
                </span>
              </label>
            {/each}
          </div>

          {#if net.cookieMode !== "off"}
            <div class="source">
              <div class="segments" role="radiogroup" aria-label="แหล่งคุกกี้">
                <button
                  type="button"
                  role="radio"
                  aria-checked={source.kind === "browser"}
                  class={["segment", { selected: source.kind === "browser" }]}
                  onclick={() => source.kind !== "browser" && useBrowser("firefox")}
                >
                  จากเบราว์เซอร์
                </button>
                <button
                  type="button"
                  role="radio"
                  aria-checked={source.kind === "file"}
                  class={["segment", { selected: source.kind === "file" }]}
                  onclick={() => source.kind !== "file" && chooseCookieFile()}
                >
                  จากไฟล์ cookies.txt
                </button>
              </div>

              {#if source.kind === "browser"}
                <div class="fields">
                  <label>
                    เบราว์เซอร์
                    <select
                      class="input"
                      value={source.browser}
                      onchange={(e) => useBrowser(e.currentTarget.value as Browser)}
                    >
                      {#each browsers as b (b)}
                        <option value={b}>{browserText[b]}</option>
                      {/each}
                    </select>
                  </label>
                  <label>
                    โปรไฟล์ (ไม่บังคับ)
                    <input
                      class="input"
                      type="text"
                      placeholder="โปรไฟล์หลัก"
                      spellcheck="false"
                      bind:value={profileText}
                      onchange={saveProfile}
                    />
                  </label>
                </div>
                {#if info?.os === "windows" && source.browser !== "firefox"}
                  <p class="hint warn-text">
                    บน Windows Chrome, Edge และเบราว์เซอร์ตระกูลเดียวกันรุ่นใหม่เข้ารหัสคุกกี้แบบที่ yt-dlp อ่านไม่ได้
                    และต้องปิดเบราว์เซอร์ก่อน แนะนำ Firefox หรือไฟล์ cookies.txt
                  </p>
                {/if}
              {:else}
                <div class="path-row">
                  <Icon name="fileText" class="row-icon" />
                  <span class="path" title={source.path}><span dir="ltr">{source.path || "ยังไม่ได้เลือกไฟล์"}</span></span>
                  <button type="button" class="btn btn-xs" onclick={chooseCookieFile}>เลือกไฟล์…</button>
                </div>
                <p class="hint">
                  ไฟล์แบบ Netscape ที่ส่งออกจากส่วนขยายของเบราว์เซอร์ Syphra คัดลอกไฟล์ไปใช้ชั่วคราวเฉพาะตอนดาวน์โหลด
                  และลบทิ้งเมื่อเสร็จ ไฟล์ต้นฉบับไม่ถูกแก้ไข
                </p>
              {/if}
            </div>
          {/if}
        </section>

        <section>
          <h3><Icon name="globe" size={15} /> พร็อกซี</h3>
          <input
            class="input wide"
            type="text"
            placeholder="ไม่ใช้พร็อกซี เช่น socks5://127.0.0.1:1080"
            spellcheck="false"
            autocomplete="off"
            bind:value={proxyText}
            onchange={saveProxy}
            onkeydown={(e) => e.key === "Enter" && e.currentTarget.blur()}
          />
          <p class="hint">ใช้กับ yt-dlp และการดาวน์โหลดเครื่องมือ รองรับ http, https, socks4, socks5</p>
        </section>
      {:else if tab === "about"}
        <section>
          <h3>Syphra {info?.version ?? ""}</h3>
          <p class="hint">{info ? `${info.os} · ${info.arch}` : ""}</p>
          <p class="text-2">
            ใช้กับเนื้อหาที่คุณมีสิทธิ์ดาวน์โหลดเท่านั้น เช่น ผลงานของคุณเอง หรือเนื้อหาที่เจ้าของอนุญาต
            โปรดเคารพลิขสิทธิ์และข้อกำหนดของแต่ละเว็บไซต์
          </p>
        </section>
        {#if info}
          <section>
            <h3>ไฟล์ของแอป</h3>
            <div class="path-row">
              <span class="label-col">ข้อมูลแอปและเครื่องมือ</span>
              <span class="path" title={info.dataDir}><span dir="ltr">{info.dataDir}</span></span>
              <button type="button" class="btn btn-xs" onclick={() => attempt(() => api.openFolder(info!.dataDir))}>
                <Icon name="folderOpen" size={14} /> เปิด
              </button>
            </div>
            <div class="path-row">
              <span class="label-col">ไฟล์ log</span>
              <span class="path" title={info.logDir}><span dir="ltr">{info.logDir}</span></span>
              <button type="button" class="btn btn-xs" onclick={() => attempt(() => api.openFolder(info!.logDir))}>
                <Icon name="folderOpen" size={14} /> เปิด
              </button>
            </div>
            <p class="hint">log ไม่มีคุกกี้ รหัสผ่าน หรือรหัสผ่านพร็อกซี ส่งให้ผู้พัฒนาช่วยตรวจปัญหาได้</p>
          </section>
        {/if}
        <section>
          <h3>ซอฟต์แวร์ที่ใช้</h3>
          <p class="hint">
            yt-dlp (Unlicense) · FFmpeg (GPL/LGPL, ชุดสร้างของ yt-dlp) · Deno (MIT) · Tauri · Svelte ·
            IBM Plex Sans Thai (SIL Open Font License)
          </p>
        </section>
      {/if}
    </div>
  </div>
</dialog>

<style>
  .settings {
    width: min(780px, calc(100vw - 32px));
    height: min(640px, calc(100vh - 32px));
  }

  .settings[open] {
    display: flex;
    flex-direction: column;
  }

  header {
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding: 10px 12px 10px 18px;
    border-bottom: 1px solid var(--hairline);
  }

  header h2 {
    font-size: 16px;
    font-weight: 600;
  }

  .layout {
    flex: 1;
    min-height: 0;
    display: flex;
  }

  nav {
    flex: none;
    width: 196px;
    padding: 10px;
    border-right: 1px solid var(--hairline);
    display: flex;
    flex-direction: column;
    gap: 2px;
  }

  .tab {
    display: flex;
    align-items: center;
    gap: 9px;
    height: 36px;
    padding: 0 10px;
    border: 0;
    border-radius: var(--radius-sm);
    background: transparent;
    color: var(--muted);
    text-align: left;
    cursor: pointer;
  }

  .tab:hover {
    background: var(--field);
    color: var(--text);
  }

  .tab.selected {
    background: var(--field);
    color: var(--text);
    font-weight: 600;
  }

  .tab.selected :global(.tab-icon) {
    color: var(--accent-text);
  }

  .content {
    flex: 1;
    min-width: 0;
    overflow-y: auto;
    padding: 18px 20px;
    display: flex;
    flex-direction: column;
    gap: 20px;
  }

  section {
    display: flex;
    flex-direction: column;
    gap: 8px;
  }

  h3 {
    display: flex;
    align-items: center;
    gap: 6px;
    font-size: 14px;
    font-weight: 600;
  }

  .hint {
    color: var(--muted);
    font-size: 12.5px;
  }

  .block {
    display: block;
  }

  .text-2 {
    color: var(--text-2);
  }

  .warn-text {
    color: var(--warn);
  }

  .path-row {
    display: flex;
    align-items: center;
    gap: 10px;
    min-height: 44px;
    padding: 6px 6px 6px 12px;
    border: 1px solid var(--hairline);
    border-radius: var(--radius);
    background: var(--well);
  }

  .path-row :global(.row-icon) {
    flex: none;
    color: var(--subtle);
  }

  .label-col {
    flex: none;
    width: 140px;
    color: var(--muted);
    font-size: 12.5px;
  }

  .path {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    direction: rtl;
    text-align: left;
    color: var(--text-2);
    font-size: 13px;
  }

  .segments {
    display: inline-flex;
    width: fit-content;
    gap: 2px;
    padding: 3px;
    border: 1px solid var(--border);
    border-radius: 9px;
    background: var(--well);
  }

  .segment {
    min-width: 44px;
    height: 32px;
    padding: 0 14px;
    border: 1px solid transparent;
    border-radius: 7px;
    background: transparent;
    color: var(--muted);
    font-size: 13px;
    cursor: pointer;
  }

  .segment:hover {
    color: var(--text);
  }

  .segment.selected {
    border-color: var(--accent);
    background: var(--accent-soft);
    color: var(--text);
    font-weight: 600;
  }

  .check {
    display: flex;
    align-items: flex-start;
    gap: 10px;
    cursor: pointer;
  }

  .check input,
  .option input {
    flex: none;
    width: 16px;
    height: 16px;
    margin: 3px 0 0;
  }

  .options {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }

  .option {
    display: flex;
    gap: 10px;
    padding: 10px 12px;
    border: 1px solid var(--border);
    border-radius: var(--radius-sm);
    cursor: pointer;
  }

  .option:hover {
    border-color: var(--border-hover);
  }

  .option.selected {
    border-color: var(--accent);
    background: var(--accent-soft);
  }

  .option-title {
    font-weight: 600;
  }

  .source {
    display: flex;
    flex-direction: column;
    gap: 10px;
    margin-top: 4px;
  }

  .fields {
    display: flex;
    gap: 12px;
    flex-wrap: wrap;
  }

  .fields label {
    display: flex;
    flex-direction: column;
    gap: 4px;
    color: var(--muted);
    font-size: 13px;
  }

  .fields .input {
    height: 36px;
    min-width: 200px;
    color: var(--text);
  }

  .wide {
    width: 100%;
  }

  @media (max-width: 640px) {
    nav {
      width: 150px;
    }
  }
</style>
