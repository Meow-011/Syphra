<script lang="ts">
  import type { DownloadOptions } from "../bindings/DownloadOptions";
  import type { SyphraError } from "../bindings/SyphraError";
  import { disk } from "../disk.svelte";
  import { formatBytes } from "../format";
  import { COMPATIBLE_MAX_HEIGHT, heightShort, isAudioPreset, languageName, presetTitle } from "../messages";
  import { modKey } from "../platform";
  import { settings } from "../settings.svelte";
  import { ui } from "../ui.svelte";
  import ErrorBox from "./ErrorBox.svelte";
  import Icon from "./Icon.svelte";

  let {
    options,
    folderError = null,
    onChooseFolder,
  }: {
    /** What the next link starts with: the options used last. */
    options: DownloadOptions;
    folderError?: SyphraError | null;
    onChooseFolder: () => void;
  } = $props();

  const mod = $derived(modKey());
  const audio = $derived(isAudioPreset(options.preset));

  /** "MP4 video · up to 1080p · Thai subtitles". */
  const format = $derived.by(() => {
    const parts = [presetTitle(options.preset)];
    if (!audio) {
      const cap =
        options.preset === "compatible"
          ? Math.min(options.maxHeight ?? COMPATIBLE_MAX_HEIGHT, COMPATIBLE_MAX_HEIGHT)
          : options.maxHeight;
      parts.push(cap ? `up to ${heightShort(cap)}` : "highest resolution");
    }
    const subs = options.subtitleLangs;
    if (subs.length === 1) parts.push(`${languageName(subs[0])} subtitles`);
    else if (subs.length > 1) parts.push(`subtitles in ${subs.length} languages`);
    return parts.join(" · ");
  });
</script>

<!-- Fills the link column on wide windows while nothing is open in it. -->
<section class="intro" aria-labelledby="intro-title">
  <div class="hero">
    <h2 id="intro-title">Paste a link to start</h2>
    <p class="lead">
      Save video or audio from YouTube, Vimeo, SoundCloud and many other sites. Pick videos from a playlist, trim a clip
      or add subtitles along the way.
    </p>
  </div>

  <ul class="ways" aria-label="Ways to add links">
    <li>
      <span class="way-icon"><Icon name="clipboard" size={18} /></span>
      <p class="way-title">Paste anywhere</p>
      <p class="way-text">Press <kbd>{mod}</kbd>+<kbd>V</kbd> anywhere in the window. No need to click the box first.</p>
    </li>
    <li>
      <span class="way-icon"><Icon name="pointer" size={18} /></span>
      <p class="way-title">Drag it in</p>
      <p class="way-text">Drop a link from your browser's address bar, or straight off a page.</p>
    </li>
    <li>
      <span class="way-icon"><Icon name="layers" size={18} /></span>
      <p class="way-title">Several at once</p>
      <p class="way-text">Paste or drop a whole list. Syphra fetches and queues the links one after another.</p>
    </li>
  </ul>

  <div class="setup">
    <h3 class="sr-only">Before you start</h3>
    <div class="row">
      <Icon name="folder" size={16} class="row-icon" />
      <span class="row-label">Saves to</span>
      <!-- RTL box + LTR text: long paths lose their start, not the folder name. -->
      <span class="value path" title={settings.destDir}>
        <span dir="ltr">{settings.destDir || "No folder chosen"}</span>
      </span>
      {#if disk.unreachable}
        <span class="note unreachable" title="Its drive may be unplugged, or a network folder may be offline.">
          <Icon name="alert" size={13} /> Can't reach it
        </span>
      {:else if disk.current?.free != null}
        <span class="note num">{formatBytes(disk.current.free)} free</span>
      {/if}
      <button type="button" class="btn btn-xs" onclick={onChooseFolder}>Change…</button>
    </div>
    <div class="row">
      <Icon name={audio ? "music" : "video"} size={16} class="row-icon" />
      <span class="row-label">Format</span>
      <span class="value" title={format}>{format}</span>
      {#if settings.value?.downloadRightAway}
        <span
          class="note"
          title="Pasted and dropped links download in this format at once (General settings). Fetch shows the details first."
        >
          Downloads right away
        </span>
      {:else}
        <span class="note" title="You can pick another format once a link is fetched.">Last used</span>
      {/if}
    </div>
  </div>
  {#if folderError}
    <ErrorBox error={folderError} variant="compact" />
  {/if}

  <div class="more">
    <button type="button" class="btn btn-xs" onclick={() => ui.openSettings("help")}>
      <Icon name="help" size={14} /> Help and shortcuts
    </button>
  </div>
</section>

<style>
  /* On the page like the rest of the link column: no box. The status bar
     below carries the rights reminder and the legal link. */
  .intro {
    display: flex;
    flex-direction: column;
    gap: 28px;
    padding-top: 14px;
  }

  .hero {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }

  h2 {
    font-size: 22px;
    font-weight: 600;
    letter-spacing: -0.01em;
  }

  .lead {
    max-width: 600px;
    color: var(--muted);
    font-size: 14px;
    line-height: 1.55;
  }

  /* ---- ways to add links: side by side while there's room ---- */

  .ways {
    list-style: none;
    margin: 0;
    padding: 0;
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(150px, 1fr));
    gap: 24px;
  }

  .ways li {
    display: flex;
    flex-direction: column;
    gap: 4px;
  }

  .way-icon {
    display: grid;
    place-items: center;
    width: 36px;
    height: 36px;
    margin-bottom: 8px;
    border-radius: 10px;
    background: var(--accent-soft);
    color: var(--accent-text);
  }

  .way-title {
    font-weight: 600;
  }

  .way-text {
    color: var(--muted);
    font-size: 13px;
    line-height: 1.5;
  }

  /* ---- where files go and what they start as ---- */

  .setup {
    display: flex;
    flex-direction: column;
    border-top: 1px solid var(--hairline);
  }

  .row {
    display: flex;
    align-items: center;
    gap: 10px;
    min-height: 50px;
    border-bottom: 1px solid var(--hairline);
  }

  .row :global(.row-icon) {
    flex: none;
    color: var(--subtle);
  }

  .row-label {
    flex: none;
    width: 70px;
    color: var(--muted);
    font-size: 13px;
  }

  .value {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    color: var(--text-2);
    font-size: 13.5px;
  }

  .path {
    direction: rtl;
    text-align: left;
  }

  .note {
    flex: none;
    color: var(--subtle);
    font-size: 12.5px;
  }

  .unreachable {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    color: var(--warn);
  }

  .more {
    display: flex;
  }
</style>
