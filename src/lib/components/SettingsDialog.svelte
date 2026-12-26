<script lang="ts" module>
  export type SettingsTab = "general" | "tools" | "network" | "help" | "legal" | "about";
</script>

<script lang="ts">
  import appLogo from "../../assets/brand/Syphra-logo.svg";
  import { api, toSyphraError } from "../api";
  import type { AppInfo } from "../bindings/AppInfo";
  import type { Browser } from "../bindings/Browser";
  import type { CookieMode } from "../bindings/CookieMode";
  import type { FileNameStyle } from "../bindings/FileNameStyle";
  import type { Settings } from "../bindings/Settings";
  import type { SyphraError } from "../bindings/SyphraError";
  import { browserText, cookieModeText } from "../messages";
  import { settings } from "../settings.svelte";
  import { ZOOM_STEPS, ui } from "../ui.svelte";
  import ErrorBox from "./ErrorBox.svelte";
  import HelpPanel from "./HelpPanel.svelte";
  import Icon, { type IconName } from "./Icon.svelte";
  import LegalPanel from "./LegalPanel.svelte";
  import ToolsPanel from "./ToolsPanel.svelte";

  let { open = $bindable(false), tab = $bindable<SettingsTab>("general") }: { open?: boolean; tab?: SettingsTab } =
    $props();

  const TABS: { id: SettingsTab; label: string; icon: IconName }[] = [
    { id: "general", label: "General", icon: "sliders" },
    { id: "tools", label: "Tools", icon: "wrench" },
    { id: "network", label: "Network & cookies", icon: "globe" },
    { id: "help", label: "Help", icon: "help" },
    { id: "legal", label: "Legal & privacy", icon: "scale" },
    { id: "about", label: "About", icon: "info" },
  ];
  const MODES: CookieMode[] = ["off", "whenNeeded", "always"];
  const NAME_STYLES: { id: FileNameStyle; label: string; example: string }[] = [
    { id: "titleId", label: "Title [ID]", example: "Sunset timelapse [aB3dE5fG7hI].mp4" },
    { id: "title", label: "Title", example: "Sunset timelapse.mp4" },
    { id: "channelTitle", label: "Channel - Title", example: "Sky Studio - Sunset timelapse.mp4" },
  ];
  /** KiB per second in a mebibyte, the unit speeds are shown in. */
  const KIB_PER_MB = 1024;
  const DEFAULT_LIMIT = 5 * KIB_PER_MB;

  /** A limit in KiB/s as MB/s for the box: "5", "2.5", "0.05". */
  function mbText(kib: number): string {
    return String(Math.round((kib / KIB_PER_MB) * 100) / 100);
  }

  let dialog = $state<HTMLDialogElement>();
  let content = $state<HTMLDivElement>();
  let info = $state<AppInfo | null>(null);
  let localError = $state<SyphraError | null>(null);

  const s = $derived(settings.value);
  const net = $derived(s?.network);
  const source = $derived(net?.cookieSource);
  const browsers = $derived(
    (Object.keys(browserText) as Browser[]).filter((b) => b !== "safari" || info?.os === "macos"),
  );

  const mod = $derived(info?.os === "macos" ? "⌘" : "Ctrl+");
  const nameStyle = $derived(NAME_STYLES.find((n) => n.id === s?.fileNames) ?? NAME_STYLES[0]);
  /** The zoom steps, with the current zoom too if it was set to something else. */
  const zoomChoices = $derived(
    [...new Set([...ZOOM_STEPS, ui.zoom])].sort((a, b) => a - b),
  );

  // Text fields save when they lose focus (or on Enter), not on every keystroke.
  let proxyText = $state("");
  let profileText = $state("");
  let limitText = $state("");
  $effect(() => {
    if (!open) return;
    proxyText = settings.value?.network.proxy ?? "";
    const src = settings.value?.network.cookieSource;
    profileText = src?.kind === "browser" ? (src.profile ?? "") : "";
    limitText = mbText(settings.value?.speedLimit ?? DEFAULT_LIMIT);
  });

  function setLimit(on: boolean) {
    void settings.update((d) => (d.speedLimit = on ? (d.speedLimit ?? DEFAULT_LIMIT) : null));
  }

  function saveLimit() {
    const mb = Number(limitText.replace(",", "."));
    if (!Number.isFinite(mb) || mb <= 0) {
      limitText = mbText(s?.speedLimit ?? DEFAULT_LIMIT);
      return;
    }
    // 0.05 to about 976 MB/s: what Rust accepts.
    const kib = Math.min(1_000_000, Math.max(50, Math.round(mb * KIB_PER_MB)));
    limitText = mbText(kib);
    void settings.update((d) => (d.speedLimit = kib));
  }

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

  // Each tab starts at its top, not where the previous one was scrolled to.
  $effect(() => {
    void tab;
    if (content) content.scrollTop = 0;
  });

  async function attempt(action: () => Promise<unknown>) {
    localError = null;
    try {
      await action();
    } catch (error) {
      localError = toSyphraError(error);
    }
  }

  function toggle(
    key: "resumeOnStartup" | "checkUpdatesOnStart" | "notifyOnFinish" | "suggestClipboardLinks" | "keepAwake",
  ) {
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

  function openFolder(path: string) {
    void attempt(() => api.openFolder(path));
  }

  function openGithub() {
    void attempt(() => api.openGithub());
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
    <h2 id="settings-title">Settings</h2>
    <button type="button" class="btn btn-ghost btn-icon btn-sm" onclick={() => (open = false)} aria-label="Close">
      <Icon name="close" />
    </button>
  </header>

  <div class="layout">
    <nav aria-label="Settings sections">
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

    <div class="content" bind:this={content}>
      {#if settings.error}
        <ErrorBox error={settings.error} label="Couldn't save" variant="compact" />
      {/if}
      {#if localError}
        <ErrorBox error={localError} variant="compact" />
      {/if}

      {#if tab === "help"}
        <HelpPanel {info} onGo={(t) => (tab = t)} onOpenLogs={() => info && openFolder(info.logDir)} />
      {:else if tab === "legal"}
        <LegalPanel onGo={(t) => (tab = t)} />
      {:else if !s || !net || !source}
        <p class="muted">Loading…</p>
      {:else if tab === "general"}
        <section>
          <h3>Download folder</h3>
          <div class="path-row">
            <Icon name="folder" class="row-icon" />
            <span class="path selectable" title={settings.destDir}><span dir="ltr">{settings.destDir || "Not chosen yet"}</span></span>
            <button type="button" class="btn btn-xs" onclick={chooseFolder}>Change…</button>
          </div>
        </section>

        <section>
          <h3 id="names-label">File names</h3>
          <div class="segments" role="radiogroup" aria-labelledby="names-label">
            {#each NAME_STYLES as style (style.id)}
              <button
                type="button"
                role="radio"
                aria-checked={s.fileNames === style.id}
                class={["segment", { selected: s.fileNames === style.id }]}
                onclick={() => settings.update((d) => (d.fileNames = style.id))}
              >
                {style.label}
              </button>
            {/each}
          </div>
          <p class="hint">
            For example “{nameStyle.example}”.
            {#if s.fileNames !== "titleId"}
              Without the ID, a file with a name that's taken gets a number, like “Sunset timelapse (1).mp4”.
            {/if}
          </p>
        </section>

        <section>
          <h3 id="parallel-label">Simultaneous downloads</h3>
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
          <p class="hint">
            The rest wait in the queue. Too many at once can make YouTube ask you to prove you're not a bot.
          </p>
        </section>

        <section>
          <h3>While downloading</h3>
          <div class="limit-row">
            <label class="check">
              <input type="checkbox" checked={s.speedLimit != null} onchange={(e) => setLimit(e.currentTarget.checked)} />
              <span>Limit the speed of each download to</span>
            </label>
            <input
              class="input limit"
              type="text"
              inputmode="decimal"
              aria-label="Speed limit in megabytes per second"
              disabled={s.speedLimit == null}
              bind:value={limitText}
              onchange={saveLimit}
              onkeydown={(e) => e.key === "Enter" && e.currentTarget.blur()}
            />
            <span class="unit">MB/s</span>
          </div>
          <p class="hint">
            Leaves room for other things on your connection. Parts of a video that FFmpeg fetches itself, such as a time
            range, may go faster.
          </p>
          <label class="check">
            <input type="checkbox" checked={s.keepAwake} onchange={toggle("keepAwake")} />
            <span>
              Keep the computer awake
              <span class="hint block">
                Stops the computer from going to sleep on its own while downloads run. The screen can still turn off.
              </span>
            </span>
          </label>
        </section>

        <section>
          <h3>When downloads finish</h3>
          <label class="check">
            <input type="checkbox" checked={s.notifyOnFinish} onchange={toggle("notifyOnFinish")} />
            <span>
              Notify me when the queue is done
              <span class="hint block">
                Only while Syphra isn't the active window. A batch of downloads gets a single notification at the end.
              </span>
            </span>
          </label>
        </section>

        <section>
          <h3>Clipboard</h3>
          <label class="check">
            <input type="checkbox" checked={s.suggestClipboardLinks} onchange={toggle("suggestClipboardLinks")} />
            <span>
              Suggest copied links when I come back to Syphra
              <span class="hint block">
                Only links are read from the clipboard. Nothing is stored or logged, and details are fetched only when
                you choose to use a link.
              </span>
            </span>
          </label>
        </section>

        <section>
          <h3>On startup</h3>
          <label class="check">
            <input type="checkbox" checked={s.resumeOnStartup} onchange={toggle("resumeOnStartup")} />
            <span>
              Resume unfinished downloads automatically
              <span class="hint block">When this is off, they stay paused until you resume them.</span>
            </span>
          </label>
          <label class="check">
            <input type="checkbox" checked={s.checkUpdatesOnStart} onchange={toggle("checkUpdatesOnStart")} />
            <span>Check for new versions of yt-dlp, FFmpeg and Deno</span>
          </label>
        </section>

        <section>
          <h3><label for="zoom-select">Zoom</label></h3>
          <select
            id="zoom-select"
            class="input zoom"
            value={ui.zoom}
            onchange={(e) => ui.setZoom(Number(e.currentTarget.value))}
          >
            {#each zoomChoices as z (z)}
              <option value={z}>{Math.round(z * 100)}%</option>
            {/each}
          </select>
          <p class="hint">
            <kbd>{mod}=</kbd> and <kbd>{mod}-</kbd> zoom in and out anywhere in Syphra, and <kbd>{mod}0</kbd> goes back
            to 100%. So does the mouse wheel with <kbd>{info?.os === "macos" ? "⌘" : "Ctrl"}</kbd> held down.
          </p>
        </section>
      {:else if tab === "tools"}
        <ToolsPanel />
      {:else if tab === "network"}
        <section>
          <h3><Icon name="cookie" size={15} /> Browser cookies</h3>
          <p class="hint">
            For videos that need you to be signed in, such as age-restricted or members-only videos. Syphra doesn't keep
            the cookies or write them to its logs. Use them only with your own accounts and content.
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
              <div class="segments" role="radiogroup" aria-label="Cookie source">
                <button
                  type="button"
                  role="radio"
                  aria-checked={source.kind === "browser"}
                  class={["segment", { selected: source.kind === "browser" }]}
                  onclick={() => source.kind !== "browser" && useBrowser("firefox")}
                >
                  From a browser
                </button>
                <button
                  type="button"
                  role="radio"
                  aria-checked={source.kind === "file"}
                  class={["segment", { selected: source.kind === "file" }]}
                  onclick={() => source.kind !== "file" && chooseCookieFile()}
                >
                  From a cookies.txt file
                </button>
              </div>

              {#if source.kind === "browser"}
                <div class="fields">
                  <label>
                    Browser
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
                    Profile (optional)
                    <input
                      class="input"
                      type="text"
                      placeholder="Default profile"
                      spellcheck="false"
                      bind:value={profileText}
                      onchange={saveProfile}
                    />
                  </label>
                </div>
                {#if info?.os === "windows" && source.browser !== "firefox"}
                  <p class="hint warn-text">
                    On Windows, recent versions of Chrome, Edge and other Chromium browsers encrypt cookies in a way yt-dlp
                    can't read, and the browser has to be closed first. Firefox or a cookies.txt file is recommended.
                  </p>
                {/if}
              {:else}
                <div class="path-row">
                  <Icon name="fileText" class="row-icon" />
                  <span class="path selectable" title={source.path}><span dir="ltr">{source.path || "No file chosen"}</span></span>
                  <button type="button" class="btn btn-xs" onclick={chooseCookieFile}>Choose file…</button>
                </div>
                <p class="hint">
                  A Netscape-format file exported with a browser extension. Syphra copies it for each download and deletes
                  the copy afterwards. Your original file isn't changed.
                </p>
              {/if}
            </div>
          {/if}
        </section>

        <section>
          <h3><Icon name="globe" size={15} /> Proxy</h3>
          <input
            class="input wide"
            type="text"
            placeholder="No proxy, for example socks5://127.0.0.1:1080"
            spellcheck="false"
            autocomplete="off"
            bind:value={proxyText}
            onchange={saveProxy}
            onkeydown={(e) => e.key === "Enter" && e.currentTarget.blur()}
          />
          <p class="hint">Used for yt-dlp and for tool downloads. Supports http, https, socks4 and socks5.</p>
        </section>
      {:else if tab === "about"}
        <section>
          <div class="about-head">
            <img class="about-logo" src={appLogo} alt="" width="88" height="88" />
            <div>
              <h3>Syphra {info?.version ?? ""}</h3>
              <p class="hint">{info ? `${info.os} · ${info.arch}` : ""}</p>
            </div>
          </div>
          <p class="text-2">
            A desktop app for saving videos and audio you have the right to download, built on yt-dlp and FFmpeg. Terms
            of use, privacy and licenses are in
            <button type="button" class="text-link" onclick={() => (tab = "legal")}>Legal &amp; privacy</button>.
          </p>
        </section>
        <section>
          <h3>The name</h3>
          <dl class="names">
            <div>
              <dt>Siphon <span class="say">say SY-fon</span></dt>
              <dd class="text-2">
                A tube that draws liquid from one place to another, which is just what Syphra does with clips. The word has a
                technical ring to it, too.
              </dd>
            </div>
            <div>
              <dt>Syphra <span class="say">say SIF-rah</span></dt>
              <dd class="text-2">
                Siphon blended with a hint of Cipher, as in decoding. It stands for working out how a stream is put together,
                then cleverly drawing it down for you to keep.
              </dd>
            </div>
          </dl>
        </section>
        <section>
          <h3>Made by</h3>
          <div class="path-row">
            <span class="label-col">GitHub</span>
            <span class="path selectable"><span dir="ltr">github.com/Meow-011</span></span>
            <button type="button" class="btn btn-xs" onclick={openGithub} title="Opens in your browser">
              <Icon name="external" size={14} /> Open
            </button>
          </div>
        </section>
        {#if info}
          <section>
            <h3>App files</h3>
            <div class="path-row">
              <span class="label-col">App data and tools</span>
              <span class="path selectable" title={info.dataDir}><span dir="ltr">{info.dataDir}</span></span>
              <button type="button" class="btn btn-xs" onclick={() => openFolder(info!.dataDir)}>
                <Icon name="folderOpen" size={14} /> Open
              </button>
            </div>
            <div class="path-row">
              <span class="label-col">Logs</span>
              <span class="path selectable" title={info.logDir}><span dir="ltr">{info.logDir}</span></span>
              <button type="button" class="btn btn-xs" onclick={() => openFolder(info!.logDir)}>
                <Icon name="folderOpen" size={14} /> Open
              </button>
            </div>
            <p class="hint">
              Logs never contain cookies, passwords or proxy credentials, but they do show file names and folders. Look
              them over before you share them.
            </p>
          </section>
        {/if}
      {/if}
    </div>
  </div>
</dialog>

<style>
  .settings {
    width: min(880px, calc(100vw - 32px));
    height: min(720px, calc(100vh - 32px));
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
    padding: 18px 22px 22px;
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

  /* Explanations are justified; titles, buttons and paths stay left-aligned. */
  .hint,
  .text-2 {
    text-align: justify;
    hyphens: auto;
  }

  .block {
    display: block;
  }

  .text-2 {
    color: var(--text-2);
  }

  .about-head {
    display: flex;
    align-items: center;
    gap: 16px;
    margin-bottom: 4px;
  }

  .about-logo {
    flex: none;
    width: 88px;
    height: 88px;
  }

  .about-head h3 {
    font-size: 16px;
  }

  /* Where the name comes from: each word, how to say it, what it means. */
  .names {
    display: flex;
    flex-direction: column;
    gap: 12px;
    margin: 0;
  }

  .names dt {
    display: flex;
    align-items: baseline;
    gap: 8px;
    font-weight: 600;
  }

  .say {
    color: var(--muted);
    font-size: 12.5px;
    font-weight: 400;
  }

  .names dd {
    margin: 2px 0 0;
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

  .limit-row {
    display: flex;
    align-items: center;
    gap: 10px;
    flex-wrap: wrap;
  }

  .limit {
    width: 72px;
    height: 32px;
    text-align: right;
  }

  .limit:disabled {
    color: var(--disabled-text);
  }

  .unit {
    color: var(--muted);
    font-size: 13px;
  }

  .zoom {
    width: 120px;
    height: 36px;
  }

  h3 label {
    cursor: default;
  }

  @media (max-width: 640px) {
    nav {
      width: 150px;
    }
  }
</style>
