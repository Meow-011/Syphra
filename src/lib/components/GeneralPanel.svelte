<script lang="ts">
  // Settings › General: where downloads go and how files are named, what a new link
  // does, sending links from the browser, how many run at once and how, the speed
  // limit, closing the window, notifications, the clipboard, startup and zoom.
  import { api } from "../api";
  import type { FileNameStyle } from "../bindings/FileNameStyle";
  import type { Settings } from "../bindings/Settings";
  import { BOOKMARKLET } from "../bookmarklet";
  import { modKey, shortcut, trayName } from "../platform";
  import { settings } from "../settings.svelte";
  import { roving } from "../roving";
  import { ZOOM_STEPS, ui } from "../ui.svelte";
  import Icon from "./Icon.svelte";

  let {
    attempt,
  }: {
    /** Runs an action; its error shows at the top of Settings. */
    attempt: (action: () => Promise<unknown>) => Promise<void>;
  } = $props();

  const NAME_STYLES: { id: FileNameStyle; label: string; example: string }[] = [
    { id: "titleId", label: "Title [ID]", example: "Sunset timelapse [aB3dE5fG7hI].mp4" },
    { id: "title", label: "Title", example: "Sunset timelapse.mp4" },
    { id: "channelTitle", label: "Channel - Title", example: "Sky Studio - Sunset timelapse.mp4" },
  ];
  /** KiB per second in a mebibyte, the unit speeds are shown in. */
  const KIB_PER_MB = 1024;
  const DEFAULT_LIMIT = 5 * KIB_PER_MB;
  /** The limits Rust accepts, in KiB/s (settings.rs): 0.05 to about 976 MB/s. */
  const MIN_LIMIT = 50;
  const MAX_LIMIT = 1_000_000;

  /** A limit in KiB/s as MB/s for the box: "5", "2.5", "0.05". */
  function mbText(kib: number): string {
    return String(Math.round((kib / KIB_PER_MB) * 100) / 100);
  }

  const s = $derived(settings.value);
  const nameStyle = $derived(NAME_STYLES.find((n) => n.id === s?.fileNames) ?? NAME_STYLES[0]);
  /** The zoom steps, with the current zoom too if it was set to something else. */
  const zoomChoices = $derived([...new Set([...ZOOM_STEPS, ui.zoom])].sort((a, b) => a - b));

  // The box saves when it loses focus (or on Enter), not on every keystroke.
  let limitText = $state("");
  $effect(() => {
    if (!ui.settingsOpen) return;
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
    const kib = Math.min(MAX_LIMIT, Math.max(MIN_LIMIT, Math.round(mb * KIB_PER_MB)));
    limitText = mbText(kib);
    void settings.update((d) => (d.speedLimit = kib));
  }

  let copied = $state(false);

  async function copyBookmarklet() {
    try {
      await navigator.clipboard.writeText(BOOKMARKLET);
      copied = true;
      setTimeout(() => (copied = false), 1500);
    } catch {
      // Clipboard unavailable: the bookmarklet is still selectable.
    }
  }

  function toggle(
    key:
      | "resumeOnStartup"
      | "checkUpdatesOnStart"
      | "notifyOnFinish"
      | "suggestClipboardLinks"
      | "keepAwake"
      | "finishInBackground",
  ) {
    return (event: Event & { currentTarget: HTMLInputElement }) => {
      const on = event.currentTarget.checked;
      void settings.update((d: Settings) => {
        d[key] = on;
      });
    };
  }
</script>

{#if s}
  <div class="settings-pane">
    <section>
      <h3>Download folder</h3>
      <div class="path-row">
        <Icon name="folder" class="row-icon" />
        <span class="path selectable" title={settings.destDir}><span dir="ltr">{settings.destDir || "Not chosen yet"}</span></span>
        <button type="button" class="btn btn-xs" onclick={() => attempt(() => settings.pickDestDir())}>Change…</button>
      </div>
    </section>

    <section>
      <h3 id="names-label">File names</h3>
      <div class="segments" role="radiogroup" {@attach roving({ role: "radio" })} aria-labelledby="names-label">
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
      <h3 id="quick-label">When you paste or drop a link</h3>
      <div class="segments" role="radiogroup" {@attach roving({ role: "radio" })} aria-labelledby="quick-label">
        {#each [false, true] as quick (quick)}
          <button
            type="button"
            role="radio"
            aria-checked={s.downloadRightAway === quick}
            class={["segment", { selected: s.downloadRightAway === quick }]}
            onclick={() => settings.update((d) => (d.downloadRightAway = quick))}
          >
            {quick ? "Download right away" : "Show details first"}
          </button>
        {/each}
      </div>
      <p class="hint">
        {#if s.downloadRightAway}
          A video, or a list of links, goes straight to the queue in the format you used last. Some still open first: a
          playlist, to choose its videos; a live stream or premiere, to record it; and a video you've downloaded before.
          Fetch still shows the details first.
        {:else}
          The video's details and formats open first, and you press Download when you're ready.
        {/if}
      </p>
    </section>

    <section>
      <h3>From your browser</h3>
      <p class="hint">
        Send the page you're on in your browser to the link box. Nothing is looked up or downloaded until you say so,
        even with “Download right away” on. The first time, your browser asks whether to open Syphra.
      </p>
      <div class="path-row">
        <span class="label-col">Firefox add-on</span>
        <span class="path selectable"><span dir="ltr">addons.mozilla.org/firefox/addon/send-to-syphra</span></span>
        <button
          type="button"
          class="btn btn-xs"
          onclick={() => attempt(() => api.openFirefoxAddon())}
          title="Opens in your browser"
        >
          <Icon name="external" size={14} /> Open
        </button>
      </div>
      <div class="path-row">
        <span class="label-col">Bookmarklet</span>
        <span class="path selectable start"><span dir="ltr">{BOOKMARKLET}</span></span>
        <button type="button" class="btn btn-xs" onclick={copyBookmarklet}>
          <Icon name={copied ? "check" : "copy"} size={14} />
          {copied ? "Copied" : "Copy"}
        </button>
      </div>
      <p class="hint">
        The add-on puts a button on Firefox's toolbar, and “Send page to Syphra” and “Send link to Syphra” in the menu
        when you right-click a page or a link. In Chrome, Edge and other browsers, make a new bookmark, paste the
        bookmarklet in as its address, and click it on a video's page.
      </p>
    </section>

    <section>
      <h3 id="parallel-label">Simultaneous downloads</h3>
      <div class="segments" role="radiogroup" {@attach roving({ role: "radio" })} aria-labelledby="parallel-label">
        <!-- Up to 3: what Rust accepts (settings.rs). -->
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
      <h3 id="fragments-label">Pieces fetched at once</h3>
      <div class="segments" role="radiogroup" {@attach roving({ role: "radio" })} aria-labelledby="fragments-label">
        <!-- Up to 8: what Rust accepts (MAX_CONCURRENT_FRAGMENTS in settings.rs). -->
        {#each [1, 2, 4, 8] as n (n)}
          <button
            type="button"
            role="radio"
            aria-checked={s.concurrentFragments === n}
            class={["segment", { selected: s.concurrentFragments === n }]}
            onclick={() => settings.update((d) => (d.concurrentFragments = n))}
          >
            {n}
          </button>
        {/each}
      </div>
      <p class="hint">
        Many sites send a video as a stream of small pieces. Fetching a few at a time can make each of those downloads
        faster, with that many connections to the site. Most YouTube videos come in one piece, so it seldom changes
        them.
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
      <h3>When you close the window</h3>
      <label class="check">
        <input type="checkbox" checked={s.finishInBackground} onchange={toggle("finishInBackground")} />
        <span>
          Finish downloads in the background
          <span class="hint block">
            While downloads run, closing the window hides Syphra in {trayName()} instead of asking. Its icon there
            brings the window back or pauses them, and Syphra quits by itself once the queue is done.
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
            Only links are read from the clipboard. Nothing is stored or logged, and details are fetched only when you
            choose to use a link.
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
        <span>
          Check for new versions of Syphra and its tools
          <span class="hint block">
            Asks GitHub whether there's a newer Syphra, yt-dlp, FFmpeg or Deno, and tells you. Nothing is installed
            unless you ask.
          </span>
        </span>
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
        <kbd>{shortcut("=")}</kbd> and <kbd>{shortcut("-")}</kbd> zoom in and out anywhere in Syphra, and
        <kbd>{shortcut("0")}</kbd> goes back to 100%. So does the mouse wheel with <kbd>{modKey()}</kbd> held down.
      </p>
    </section>
  </div>
{/if}

<style>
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

  /* The bookmarklet reads from its start, unlike a folder. */
  .path.start {
    direction: ltr;
  }
</style>
