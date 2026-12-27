<script lang="ts">
  // Settings › About: the version and whether a newer one is out, the copyright
  // and license, where the name comes from, who made it and how to support it,
  // and where Syphra keeps its files.
  import appLogo from "../../assets/brand/Syphra-logo.svg";
  import { api } from "../api";
  import { app } from "../app.svelte";
  import { jobs } from "../jobs.svelte";
  import { plural } from "../messages";
  import { ui } from "../ui.svelte";
  import Icon from "./Icon.svelte";

  let {
    attempt,
  }: {
    /** Runs an action; its error shows at the top of Settings. */
    attempt: (action: () => Promise<unknown>) => Promise<void>;
  } = $props();

  const info = $derived(app.info);
</script>

<div class="settings-pane">
  <section>
    <div class="about-head">
      <img class="about-logo" src={appLogo} alt="" width="88" height="88" />
      <div>
        <h3>Syphra {info?.version ?? ""}</h3>
        <p class="hint">{info ? `${info.os} · ${info.arch}` : ""}</p>
        <p class="update-line text-2">
          {#if app.update && app.updateStep === "confirm"}
            <span class="num">{jobs.counts.running}</span>
            {plural(jobs.counts.running, "download")}
            {jobs.counts.running === 1 ? "is" : "are"} running and will pause while Syphra updates.
            <button type="button" class="text-link strong" onclick={() => app.installUpdate()}>Update now</button>
            <button type="button" class="text-link" onclick={() => app.cancelUpdate()}>Not now</button>
          {:else if app.update && app.updateStep === "working"}
            <span class="new">
              {app.updateActivity} Syphra <span class="num">{app.update.version}</span>{#if app.updateAmount}
                {" · "}<span class="num">{app.updateAmount}</span>{:else}…{/if}
            </span>
            {#if app.updateCancellable}
              <button type="button" class="text-link" onclick={() => app.cancelUpdate()}>Cancel</button>
            {/if}
          {:else if app.updateStep === "restarting"}
            <span class="new">Syphra is closing and the new version will open in a moment.</span>
          {:else if app.checkingUpdate}
            Checking for a newer version…
          {:else if app.update && app.installError}
            {app.installErrorText}
            {#if app.installError.code !== "unsupportedPlatform"}
              <button
                type="button"
                class="text-link"
                onclick={() => app.requestUpdate(jobs.counts.running)}
                title={app.installError.message}
              >
                Try again
              </button>
            {/if}
            <button
              type="button"
              class="text-link"
              onclick={() => attempt(() => app.openReleasesPage())}
              title="Opens the release page in your browser"
            >
              Get it
            </button>
          {:else if app.update}
            <span class="new">Syphra <span class="num">{app.update.version}</span> is available.</span>
            {#if app.update.installable}
              <button
                type="button"
                class="text-link strong"
                onclick={() => app.requestUpdate(jobs.counts.running)}
                title="Downloads and installs it, then opens the new version"
              >
                Update
              </button>
              <button
                type="button"
                class="text-link"
                onclick={() => attempt(() => app.openReleasesPage())}
                title="Opens the release page in your browser"
              >
                What's new
              </button>
            {:else}
              <button
                type="button"
                class="text-link"
                onclick={() => attempt(() => app.openReleasesPage())}
                title="Opens the release page in your browser"
              >
                Get it
              </button>
            {/if}
          {:else if app.updateError}
            Couldn't check for a newer version.
            <button type="button" class="text-link" onclick={() => app.checkForUpdate(true)} title={app.updateError.message}>
              Try again
            </button>
          {:else if app.updateChecked}
            You have the latest version.
            <button type="button" class="text-link" onclick={() => app.checkForUpdate(true)}>Check again</button>
          {:else}
            <button type="button" class="text-link" onclick={() => app.checkForUpdate(true)}>
              Check for a newer version
            </button>
          {/if}
        </p>
      </div>
    </div>
    <p class="text-2">
      A desktop app for saving videos and audio you have the right to download, built on yt-dlp and FFmpeg.
    </p>
    <p class="text-2">
      Copyright © 2026 Meow-011. Syphra is free software: you can share it and change it under the GNU General Public
      License, version 3 or later. It comes with no warranty. The license, terms of use and privacy are in
      <button type="button" class="text-link" onclick={() => ui.openSettings("legal")}>Legal &amp; privacy</button>.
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
      <button type="button" class="btn btn-xs" onclick={() => attempt(() => api.openGithub())} title="Opens in your browser">
        <Icon name="external" size={14} /> Open
      </button>
    </div>
    <div class="path-row">
      <span class="label-col">Source code</span>
      <span class="path selectable"><span dir="ltr">github.com/Meow-011/Syphra</span></span>
      <button
        type="button"
        class="btn btn-xs"
        onclick={() => attempt(() => api.openRepository())}
        title="Opens in your browser"
      >
        <Icon name="external" size={14} /> Open
      </button>
    </div>
    <div class="path-row">
      <span class="label-col">Sponsor</span>
      <span class="path selectable"><span dir="ltr">github.com/sponsors/Meow-011</span></span>
      <button
        type="button"
        class="btn btn-xs"
        onclick={() => attempt(() => api.openSponsorPage())}
        title="Opens in your browser"
      >
        <Icon name="external" size={14} /> Open
      </button>
    </div>
    <p class="hint">Syphra is free. If it's useful to you, sponsoring it on GitHub helps keep it going.</p>
  </section>
  {#if info}
    <section>
      <h3>App files</h3>
      <div class="path-row">
        <span class="label-col">App data and tools</span>
        <span class="path selectable" title={info.dataDir}><span dir="ltr">{info.dataDir}</span></span>
        <button type="button" class="btn btn-xs" onclick={() => attempt(() => api.openFolder(info.dataDir))}>
          <Icon name="folderOpen" size={14} /> Open
        </button>
      </div>
      <div class="path-row">
        <span class="label-col">Logs</span>
        <span class="path selectable" title={info.logDir}><span dir="ltr">{info.logDir}</span></span>
        <button type="button" class="btn btn-xs" onclick={() => attempt(() => api.openFolder(info.logDir))}>
          <Icon name="folderOpen" size={14} /> Open
        </button>
      </div>
      <p class="hint">
        Logs never contain cookies, passwords or proxy credentials, but they do show file names and folders. Look them
        over before you share them.
      </p>
    </section>
  {/if}
</div>

<style>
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

  .update-line {
    margin-top: 4px;
    font-size: 13px;
  }

  .update-line .new {
    color: var(--text);
  }

  .update-line .strong {
    font-weight: 600;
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
</style>
