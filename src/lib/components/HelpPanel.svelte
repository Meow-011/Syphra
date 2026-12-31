<script lang="ts">
  import { app } from "../app.svelte";
  import { presetOptions } from "../messages";
  import { modKey, trayName } from "../platform";
  import { ui } from "../ui.svelte";
  import Icon from "./Icon.svelte";

  let { onOpenLogs, onReport }: { onOpenLogs: () => void; onReport: () => void } = $props();

  const mod = $derived(modKey());
</script>

<div class="prose">
  <section>
    <h3><Icon name="book" size={15} /> Getting started</h3>
    <ol>
      <li>
        <strong>Copy a link</strong> to a video or playlist page. YouTube, Vimeo, SoundCloud, the Internet Archive and
        the many other sites yt-dlp supports all work.
      </li>
      <li>
        <strong>Paste it</strong> into the link box, press <kbd>{mod}</kbd>+<kbd>V</kbd> anywhere in the window, or drag
        the link in from your browser. Syphra fetches the details.
      </li>
      <li>
        <strong>Choose a format</strong> and, for video, a resolution. More options can trim a time range, save one
        file per chapter, cut out or mark sponsored segments on YouTube, and embed or save subtitles, the thumbnail and
        the video's info.
      </li>
      <li>
        <strong>Download.</strong> The download joins the queue, and the file is saved in your download folder once
        it's complete.
      </li>
    </ol>
  </section>

  <section>
    <h3><Icon name="video" size={15} /> Formats</h3>
    <dl>
      {#each presetOptions as preset (preset.id)}
        <div>
          <dt>{preset.short}</dt>
          <dd>{preset.detail}</dd>
        </div>
      {/each}
    </dl>
    <p>
      The resolution is the largest size you want. When a video has nothing that small, the closest larger size is
      downloaded instead. File sizes in the list are estimates from the site's information.
    </p>
  </section>

  <section>
    <h3><Icon name="layers" size={15} /> More you can do</h3>
    <ul>
      <li>
        <strong>Several links at once:</strong> paste or drop a list of links, and Syphra fetches and queues them one
        after another.
      </li>
      <li>
        <strong>Skip the details:</strong> with “Download right away” in
        <button type="button" class="text-link" onclick={() => ui.openSettings("general")}>General</button>, a pasted
        or dropped video goes straight to the queue in the format you used last.
      </li>
      <li>
        <strong>From your browser:</strong> the Send to Syphra add-on for Firefox, or a bookmarklet in any browser,
        puts the page you're on in the link box, ready to fetch. Both are in
        <button type="button" class="text-link" onclick={() => ui.openSettings("general")}>General</button>.
      </li>
      <li>
        <strong>Playlists:</strong> choose which videos to download. Shift-click selects a range. They can go into a
        folder named after the playlist, numbered in playlist order.
      </li>
      <li>
        <strong>Live streams and premieres:</strong> one that's live can be recorded, and one that hasn't started waits
        until it does. Stop saves what was recorded as a normal file, and a recording ends by itself with the stream.
      </li>
      <li>
        <strong>The queue:</strong> waiting downloads are listed in the order they start, and
        <Icon name="arrowUp" size={13} /> moves one to the top. Pause, resume, retry or cancel any download, and
        right-click one for everything else you can do with it. Up to three run at the same time, set in
        <button type="button" class="text-link" onclick={() => ui.openSettings("general")}>General</button>, where you can also
        limit their speed and choose how files are named. Recordings run beside them, without waiting for a turn.
      </li>
      <li>
        <strong>Finished downloads</strong> are grouped by the day they finished. Drag one out of the queue into a
        folder or another app, or right-click it and choose “Download with other options…” to fetch it again in
        another format.
      </li>
      <li>
        <strong>Removed something by mistake?</strong> Undo in the status bar, or <kbd>{mod}</kbd>+<kbd>Z</kbd>, puts it
        back for a few seconds afterwards.
      </li>
      <li>
        <strong>Closing Syphra</strong> pauses running downloads and keeps what's already downloaded, and stops and saves
        recordings. Downloads continue the next time you open Syphra, or wait for you if automatic resuming is off. To let them finish instead, turn on
        “Finish downloads in the background” in General: Syphra then waits in {trayName()} and quits when they're
        done.
      </li>
      <li>
        <strong>Copied links:</strong> when you come back to Syphra with a link copied, it offers to use it. Nothing is
        fetched until you choose to.
      </li>
    </ul>
  </section>

  <section>
    <h3><Icon name="keyboard" size={15} /> Keyboard and mouse</h3>
    <dl class="keys">
      <div>
        <dt><kbd>{mod}</kbd>+<kbd>V</kbd></dt>
        <dd>Paste links, from anywhere in the window</dd>
      </div>
      <div>
        <dt><kbd>{mod}</kbd>+<kbd>L</kbd></dt>
        <dd>Go to the link box</dd>
      </div>
      <div>
        <dt><kbd>Enter</kbd></dt>
        <dd>Fetch the link in the link box</dd>
      </div>
      <div>
        <dt><kbd>{mod}</kbd>+<kbd>Enter</kbd></dt>
        <dd>Download, with the format you chose</dd>
      </div>
      <div>
        <dt><kbd>{mod}</kbd>+<kbd>F</kbd></dt>
        <dd>Search the queue and history</dd>
      </div>
      <div>
        <dt><kbd>{mod}</kbd>+<kbd>,</kbd></dt>
        <dd>Open Settings</dd>
      </div>
      <div>
        <dt><kbd>{mod}</kbd>+<kbd>Z</kbd></dt>
        <dd>Put back what you just removed from the list</dd>
      </div>
      <div>
        <dt><kbd>{mod}</kbd>+<kbd>=</kbd> <kbd>{mod}</kbd>+<kbd>-</kbd> <kbd>{mod}</kbd>+<kbd>0</kbd></dt>
        <dd>Zoom in, zoom out, back to 100%. The mouse wheel with <kbd>{mod}</kbd> held zooms too.</dd>
      </div>
      <div>
        <dt><kbd>Esc</kbd></dt>
        <dd>Close a dialog, menu or list, or clear the search</dd>
      </div>
      <div>
        <dt><kbd>Shift</kbd> + click</dt>
        <dd>Select a range of videos in a playlist</dd>
      </div>
      <div>
        <dt><kbd>↑</kbd> <kbd>↓</kbd> <kbd>←</kbd> <kbd>→</kbd></dt>
        <dd>Move between formats, resolutions and menu items</dd>
      </div>
      <div>
        <dt>Drag and drop</dt>
        <dd>Drop links from your browser anywhere on the window</dd>
      </div>
    </dl>
    <h4>In the queue</h4>
    <dl class="keys">
      <div>
        <dt><kbd>↑</kbd> <kbd>↓</kbd></dt>
        <dd>Move between downloads (<kbd>Tab</kbd> reaches the list)</dd>
      </div>
      <div>
        <dt><kbd>Space</kbd></dt>
        <dd>Pause or resume</dd>
      </div>
      <div>
        <dt><kbd>Enter</kbd> or double-click</dt>
        <dd>Open a finished download</dd>
      </div>
      <div>
        <dt>Drag</dt>
        <dd>Take a finished download's file into a folder, the desktop or another app</dd>
      </div>
      <div>
        <dt><kbd>Delete</kbd></dt>
        <dd>Remove from the list, or cancel a download that's still going (it asks first)</dd>
      </div>
      <div>
        <dt>Right-click, <kbd>Shift</kbd>+<kbd>F10</kbd></dt>
        <dd>Everything else: show in folder, copy the link, open the web page, move to top…</dd>
      </div>
    </dl>
  </section>

  <section>
    <h3><Icon name="wrench" size={15} /> Troubleshooting</h3>
    <ul>
      <li>
        <strong>Bot checks, age-restricted or members-only videos:</strong> turn on browser cookies in
        <button type="button" class="text-link" onclick={() => ui.openSettings("network")}>Network &amp; cookies</button>. On Windows,
        Firefox or a cookies.txt file works best.
      </li>
      <li>
        <strong>Downloads that used to work now fail:</strong> sites change often. Update yt-dlp in
        <button type="button" class="text-link" onclick={() => ui.openSettings("tools")}>Tools</button>.
      </li>
      <li>
        <strong>Video and audio aren't merged, or audio won't convert:</strong> check that FFmpeg is installed in Tools.
      </li>
      <li><strong>YouTube errors, or only low quality:</strong> install Deno in Tools.</li>
      <li>
        <strong>Bot checks keep coming back:</strong> when one stops a link, Syphra tries it again by itself up to three
        times. Beyond that, fewer simultaneous downloads in General and a short break between large batches can help.
      </li>
      <li>
        <strong>Still stuck?</strong> The log files record what happened. They never contain cookies or passwords, but
        they do show file names and folders, so look them over before you attach them when asking for help.
      </li>
      <li>
        <strong>Found a bug?</strong> Report a problem opens the form on GitHub in your browser, with the versions of
        Syphra and yt-dlp and your system already filled in. Nothing else is filled in, and the report goes out only
        when you submit it there.
      </li>
    </ul>
    <div class="actions">
      <button type="button" class="btn btn-xs" onclick={onOpenLogs} disabled={!app.info}>
        <Icon name="folderOpen" size={14} /> Open logs folder
      </button>
      <button type="button" class="btn btn-xs" onclick={onReport} title="Opens in your browser">
        <Icon name="external" size={14} /> Report a problem
      </button>
    </div>
  </section>
</div>

<style>
  /* Both lists of keys start their second column at the same place. */
  .keys {
    grid-template-columns: minmax(max-content, 200px) 1fr;
  }

  .keys dt {
    white-space: nowrap;
  }

  h4 {
    margin: 6px 0 0;
    font-size: 13px;
    font-weight: 600;
  }

  .actions {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
  }
</style>
