<script lang="ts">
  // Settings › Network & cookies: browser cookies, only for the videos that need
  // them, and a proxy, whose password the system's credential store keeps.
  import { tick } from "svelte";
  import { api } from "../api";
  import { app } from "../app.svelte";
  import type { Browser } from "../bindings/Browser";
  import type { CookieMode } from "../bindings/CookieMode";
  import type { PasswordPlace } from "../bindings/PasswordPlace";
  import { browserText, cookieModeText } from "../messages";
  import { roving } from "../roving";
  import { settings } from "../settings.svelte";
  import { ui } from "../ui.svelte";
  import Icon from "./Icon.svelte";

  let {
    attempt,
  }: {
    /** Runs an action; its error shows at the top of Settings. */
    attempt: (action: () => Promise<unknown>) => Promise<void>;
  } = $props();

  const MODES: CookieMode[] = ["off", "whenNeeded", "always"];

  const net = $derived(settings.value?.network);
  const source = $derived(net?.cookieSource);
  const browsers = $derived(
    (Object.keys(browserText) as Browser[]).filter((b) => b !== "safari" || app.os === "macos"),
  );

  // Where the system keeps passwords, by name.
  const KEYCHAIN: Record<string, string> = {
    windows: "Windows Credential Manager",
    macos: "your Keychain",
    linux: "your system's keyring",
  };
  const keychain = $derived(KEYCHAIN[app.os] ?? "your system's password store");

  // Text fields save when they lose focus (or on Enter), not on every keystroke.
  let proxyText = $state("");
  let profileText = $state("");
  $effect(() => {
    if (!ui.settingsOpen) return;
    proxyText = settings.value?.network.proxy ?? "";
    const src = settings.value?.network.cookieSource;
    profileText = src?.kind === "browser" ? (src.profile ?? "") : "";
  });

  let passwordPlace = $state<PasswordPlace>("none");
  async function refreshPasswordPlace() {
    passwordPlace = await api.proxyPasswordPlace().catch(() => "none" as const);
  }
  $effect(() => {
    if (ui.settingsOpen) void refreshPasswordPlace();
  });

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

  // A save that fails puts back the settings from before it, and with them the
  // text saved before; what was typed comes back after that, to be corrected
  // (the error at the top of Settings says what's wrong).
  async function saveProfile() {
    const typed = profileText;
    const saved = await settings.update((d) => {
      if (d.network.cookieSource.kind === "browser") {
        d.network.cookieSource.profile = typed.trim() || null;
      }
    });
    if (!saved) {
      await tick();
      profileText = typed;
    }
  }

  async function saveProxy() {
    const typed = proxyText;
    if (await settings.update((d) => (d.network.proxy = typed.trim() || null))) {
      await refreshPasswordPlace();
    } else {
      await tick();
      proxyText = typed;
    }
  }

  function forgetPassword() {
    void attempt(async () => {
      settings.value = await api.forgetProxyPassword();
      passwordPlace = "none";
    });
  }
</script>

{#if net && source}
  <div class="settings-pane">
    <section>
      <h3><Icon name="cookie" size={15} /> Browser cookies</h3>
      <p class="hint">
        For videos that need you to be signed in, such as age-restricted or members-only videos. Syphra doesn't keep the
        cookies or write them to its logs. Use them only with your own accounts and content.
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
          <!-- Arrow keys only move here: choosing the file opens a dialog. -->
          <div class="segments" role="radiogroup" aria-label="Cookie source" {@attach roving({ role: "radio", select: false })}>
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
                <select class="input" value={source.browser} onchange={(e) => useBrowser(e.currentTarget.value as Browser)}>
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
            {#if app.os === "windows" && source.browser !== "firefox"}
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
      {#if passwordPlace !== "none"}
        <p class="password">
          <Icon name="lock" size={13} />
          <span>
            {passwordPlace === "keychain"
              ? `Its password is kept in ${keychain}, not in Syphra's settings.`
              : "No password store could be used here, so its password is saved in Syphra's settings."}
          </span>
          <button type="button" class="text-link" onclick={forgetPassword}>Forget the password</button>
        </p>
      {/if}
      <p class="hint">
        Used for yt-dlp, the pictures in the window and tool downloads. Supports http, https, socks4 and socks5. If the proxy needs a password,
        write it in once, as in http://name:password@host:port.
        {#if passwordPlace !== "settings"}Syphra then keeps it in {keychain} and shows the address without it.{/if}
        Clips (a time range under More options) and live recordings need an http:// proxy: FFmpeg, which cuts clips and
        records streams, can't use the other kinds, and Syphra won't let it go around the proxy.
      </p>
    </section>
  </div>
{/if}

<style>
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

  .option input {
    flex: none;
    width: 16px;
    height: 16px;
    margin: 3px 0 0;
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

  /* Where the password is: a line of its own between the address and the hint. */
  .password {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 4px 8px;
    margin-top: 8px;
    color: var(--text-2);
    font-size: 13px;
  }

  .password :global(svg) {
    flex: none;
    color: var(--accent);
  }
</style>
