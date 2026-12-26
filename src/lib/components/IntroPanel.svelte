<script lang="ts">
  import { tools } from "../tools.svelte";
  import Icon from "./Icon.svelte";
  import type { SettingsTab } from "./SettingsDialog.svelte";

  let { onOpenSettings }: { onOpenSettings: (tab: SettingsTab) => void } = $props();

  const mod = $derived(tools.os === "macos" ? "⌘" : "Ctrl");
</script>

<!-- Fills the link column on wide windows while nothing is open in it. -->
<section class="card intro" aria-labelledby="intro-title">
  <h2 id="intro-title">Getting started</h2>
  <ol class="steps">
    <li>
      <span class="n num" aria-hidden="true">1</span>
      <div>
        <p class="step-title">Paste a link</p>
        <p class="step-text">
          Use the box above, press <kbd>{mod}</kbd>+<kbd>V</kbd> anywhere, or drag a link in from your browser. Several
          links at once work too.
        </p>
      </div>
    </li>
    <li>
      <span class="n num" aria-hidden="true">2</span>
      <div>
        <p class="step-title">Choose a format</p>
        <p class="step-text">
          MP4 plays almost anywhere, Best quality keeps the highest resolution, or save just the audio. You can also trim
          a clip or embed subtitles.
        </p>
      </div>
    </li>
    <li>
      <span class="n num" aria-hidden="true">3</span>
      <div>
        <p class="step-title">Download</p>
        <p class="step-text">
          Downloads run in the queue on the right. If you close Syphra, they pause and pick up where they left off.
        </p>
      </div>
    </li>
  </ol>
  <div class="links">
    <button type="button" class="btn btn-xs" onclick={() => onOpenSettings("help")}>
      <Icon name="help" size={14} /> Help and shortcuts
    </button>
    <button type="button" class="btn btn-xs" onclick={() => onOpenSettings("legal")}>
      <Icon name="scale" size={14} /> Legal &amp; privacy
    </button>
  </div>
  <p class="rights"><Icon name="shield" size={13} /> Only download content you have the right to download.</p>
</section>

<style>
  .intro {
    display: flex;
    flex-direction: column;
    gap: 16px;
    padding: 18px 20px 20px;
  }

  h2 {
    font-size: 15px;
    font-weight: 600;
  }

  .steps {
    list-style: none;
    margin: 0;
    padding: 0;
    display: flex;
    flex-direction: column;
    gap: 14px;
  }

  .steps li {
    display: flex;
    gap: 12px;
  }

  .n {
    flex: none;
    display: grid;
    place-items: center;
    width: 24px;
    height: 24px;
    border-radius: 50%;
    background: var(--accent-soft);
    color: var(--accent-text);
    font-size: 12.5px;
    font-weight: 600;
  }

  .step-title {
    font-weight: 600;
  }

  .step-text {
    color: var(--muted);
    font-size: 13px;
    text-align: justify;
    hyphens: auto;
  }

  .links {
    display: flex;
    gap: 6px;
    flex-wrap: wrap;
  }

  .rights {
    display: flex;
    align-items: center;
    gap: 6px;
    padding-top: 14px;
    border-top: 1px solid var(--hairline);
    color: var(--muted);
    font-size: 12.5px;
  }

  .rights :global(svg) {
    flex: none;
  }
</style>
