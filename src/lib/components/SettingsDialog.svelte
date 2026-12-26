<script lang="ts" module>
  export type SettingsTab = "general" | "tools" | "network" | "about";
</script>

<script lang="ts">
  import { api, toSyphraError } from "../api";
  import type { AppInfo } from "../bindings/AppInfo";
  import type { Browser } from "../bindings/Browser";
  import type { CookieMode } from "../bindings/CookieMode";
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
    <button type="button" class="btn btn-ghost btn-icon" onclick={() => (open = false)} aria-label="ปิด">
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
          <Icon name={t.icon} size={15} />
          {t.label}
        </button>
      {/each}
    </nav>

    <div class="content">
      {#if settings.error}
        <ErrorBox error={settings.error} compact />
      {/if}
      {#if localError}
        <ErrorBox error={localError} compact />
      {/if}

      {#if !s || !net || !source}
        <p class="muted">กำลังโหลด…</p>
      {:else if tab === "general"}
        <section>
          <h3>โฟลเดอร์ดาวน์โหลด</h3>
          <div class="folder-row">
            <Icon name="folder" class="muted-icon" />
            <span class="path" title={settings.destDir}><span dir="ltr">{settings.destDir || "ยังไม่ได้เลือก"}</span></span>
            <button type="button" class="btn btn-sm" onclick={chooseFolder}>เปลี่ยน…</button>
          </div>
        </section>

        <section>
          <h3>ดาวน์โหลดพร้อมกัน</h3>
          <div class="segmented" role="radiogroup" aria-label="จำนวนที่ดาวน์โหลดพร้อมกัน">
            {#each [1, 2, 3] as n (n)}
              <button
                type="button"
                role="radio"
                aria-checked={s.parallelDownloads === n}
                class={{ selected: s.parallelDownloads === n }}
                onclick={() => settings.update((d) => (d.parallelDownloads = n))}
              >
                {n}
              </button>
            {/each}
          </div>
          <p class="hint">ที่เหลือจะรอคิว มากเกินไปอาจทำให้ YouTube ขอยืนยันว่าไม่ใช่บอท</p>
        </section>

        <section>
          <h3>เมื่อเปิดแอป</h3>
          <label class="check">
            <input
              type="checkbox"
              checked={s.resumeOnStartup}
              onchange={(e) => settings.update((d) => (d.resumeOnStartup = e.currentTarget.checked))}
            />
            <span>ดาวน์โหลดที่ค้างไว้ต่อโดยอัตโนมัติ (ถ้าไม่เลือก จะหยุดชั่วคราวไว้ให้กดต่อเอง)</span>
          </label>
          <label class="check">
            <input
              type="checkbox"
              checked={s.checkUpdatesOnStart}
              onchange={(e) => settings.update((d) => (d.checkUpdatesOnStart = e.currentTarget.checked))}
            />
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
                  <span class="hint">{cookieModeText[mode].detail}</span>
                </span>
              </label>
            {/each}
          </div>

          {#if net.cookieMode !== "off"}
            <div class="source">
              <div class="segmented" role="radiogroup" aria-label="แหล่งคุกกี้">
                <button
                  type="button"
                  role="radio"
                  aria-checked={source.kind === "browser"}
                  class={{ selected: source.kind === "browser" }}
                  onclick={() => source.kind !== "browser" && useBrowser("firefox")}
                >
                  จากเบราว์เซอร์
                </button>
                <button
                  type="button"
                  role="radio"
                  aria-checked={source.kind === "file"}
                  class={{ selected: source.kind === "file" }}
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
                <div class="folder-row">
                  <Icon name="fileText" class="muted-icon" />
                  <span class="path" title={source.path}><span dir="ltr">{source.path || "ยังไม่ได้เลือกไฟล์"}</span></span>
                  <button type="button" class="btn btn-sm" onclick={chooseCookieFile}>เลือกไฟล์…</button>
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
          <p class="hint">
            {info ? `${info.os} · ${info.arch}` : ""}
          </p>
          <p class="hint">
            ใช้กับเนื้อหาที่คุณมีสิทธิ์ดาวน์โหลดเท่านั้น เช่น ผลงานของคุณเอง หรือเนื้อหาที่เจ้าของอนุญาต
            โปรดเคารพลิขสิทธิ์และข้อกำหนดของแต่ละเว็บไซต์
          </p>
        </section>
        {#if info}
          <section>
            <h3>ไฟล์ของแอป</h3>
            <div class="folder-row">
              <span class="label-col">ข้อมูลแอปและเครื่องมือ</span>
              <span class="path" title={info.dataDir}><span dir="ltr">{info.dataDir}</span></span>
              <button type="button" class="btn btn-sm" onclick={() => attempt(() => api.openFolder(info!.dataDir))}>
                <Icon name="folderOpen" size={14} /> เปิด
              </button>
            </div>
            <div class="folder-row">
              <span class="label-col">ไฟล์ log</span>
              <span class="path" title={info.logDir}><span dir="ltr">{info.logDir}</span></span>
              <button type="button" class="btn btn-sm" onclick={() => attempt(() => api.openFolder(info!.logDir))}>
                <Icon name="folderOpen" size={14} /> เปิด
              </button>
            </div>
            <p class="hint">log ไม่มีคุกกี้ รหัสผ่าน หรือรหัสผ่านพร็อกซี ส่งให้ผู้พัฒนาช่วยตรวจปัญหาได้</p>
          </section>
        {/if}
        <section>
          <h3>ซอฟต์แวร์ที่ใช้</h3>
          <p class="hint">
            yt-dlp (Unlicense) · FFmpeg (GPL/LGPL, ชุดสร้างของ yt-dlp) · Deno (MIT) · Tauri · Svelte
          </p>
        </section>
      {/if}
    </div>
  </div>
</dialog>

<style>
  .settings {
    width: min(760px, calc(100vw - 32px));
    height: min(620px, calc(100vh - 32px));
    padding: 0;
    border: 1px solid var(--border);
    border-radius: var(--radius);
    background: var(--surface);
    color: var(--text);
    box-shadow: 0 20px 50px rgb(0 0 0 / 25%);
  }

  .settings[open] {
    display: flex;
    flex-direction: column;
  }

  .settings::backdrop {
    background: rgb(10 14 20 / 45%);
  }

  header {
    display: flex;
    align-items: center;
    justify-content: space-between;
    padding: 12px 16px;
    border-bottom: 1px solid var(--border);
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
    width: 190px;
    padding: 10px;
    border-right: 1px solid var(--border);
    display: flex;
    flex-direction: column;
    gap: 2px;
  }

  .tab {
    display: flex;
    align-items: center;
    gap: 8px;
    height: 34px;
    padding: 0 10px;
    border: none;
    border-radius: var(--radius-sm);
    background: transparent;
    text-align: left;
    cursor: pointer;
  }

  .tab:hover {
    background: var(--surface-2);
  }

  .tab.selected {
    background: var(--accent-soft);
    color: var(--accent);
    font-weight: 600;
  }

  .content {
    flex: 1;
    min-width: 0;
    overflow-y: auto;
    padding: 16px 18px;
    display: flex;
    flex-direction: column;
    gap: 18px;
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
    font-size: 12px;
  }

  .warn-text {
    color: var(--warn);
  }

  .folder-row {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 6px 6px 6px 12px;
    border: 1px solid var(--border);
    border-radius: var(--radius-sm);
    background: var(--surface-2);
  }

  .folder-row :global(.muted-icon) {
    flex: none;
    color: var(--muted);
  }

  .label-col {
    flex: none;
    width: 140px;
    color: var(--muted);
    font-size: 12px;
  }

  .path {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    direction: rtl;
    text-align: left;
    font-size: 13px;
  }

  .segmented {
    display: inline-flex;
    width: fit-content;
    border: 1px solid var(--border-strong);
    border-radius: var(--radius-sm);
    overflow: hidden;
  }

  .segmented button {
    min-width: 44px;
    height: 32px;
    padding: 0 14px;
    border: none;
    border-right: 1px solid var(--border);
    background: var(--surface);
    cursor: pointer;
  }

  .segmented button:last-child {
    border-right: none;
  }

  .segmented button.selected {
    background: var(--accent);
    color: var(--on-accent);
    font-weight: 600;
  }

  .check {
    display: flex;
    align-items: flex-start;
    gap: 8px;
    cursor: pointer;
  }

  .check input,
  .option input {
    margin-top: 5px;
    accent-color: var(--accent);
  }

  .options {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }

  .option {
    display: flex;
    gap: 10px;
    padding: 8px 12px;
    border: 1px solid var(--border);
    border-radius: var(--radius-sm);
    cursor: pointer;
  }

  .option.selected {
    border-color: var(--accent);
    background: var(--accent-soft);
  }

  .option > span {
    display: flex;
    flex-direction: column;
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
    font-size: 13px;
  }

  .fields .input {
    height: 34px;
    min-width: 200px;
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
