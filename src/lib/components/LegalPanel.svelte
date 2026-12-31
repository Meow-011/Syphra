<script lang="ts">
  import licenseText from "../../../LICENSE?raw";
  import { ui } from "../ui.svelte";
  import Icon from "./Icon.svelte";

  /** Whether the GPL's full text is shown. */
  let showLicense = $state(false);

  /** Whether the libraries' licenses are shown. */
  let showLibraries = $state(false);
  /** THIRD-PARTY-LICENSES.txt: long, so it's loaded the first time it's opened. */
  let libraryLicenses = $state<string | null>(null);

  async function toggleLibraries(): Promise<void> {
    showLibraries = !showLibraries;
    if (!showLibraries || libraryLicenses !== null) return;
    try {
      libraryLicenses = (await import("../../../THIRD-PARTY-LICENSES.txt?raw")).default;
    } catch (error) {
      console.error("couldn't load THIRD-PARTY-LICENSES.txt", error);
      libraryLicenses = "The list couldn't be loaded. It's also in THIRD-PARTY-LICENSES.txt in Syphra's source code.";
    }
  }
</script>

<div class="prose">
  <section>
    <h3><Icon name="shield" size={15} /> Acceptable use</h3>
    <p>
      Syphra is a tool for saving videos and audio you're allowed to save: your own uploads, content whose owner has
      given permission, or content published under a license that allows it, such as Creative Commons or the public
      domain. You're responsible for what you download and how you use it.
    </p>
  </section>

  <section>
    <h3><Icon name="scale" size={15} /> Copyright and site terms</h3>
    <p>
      Copyright law and each site's terms of service can restrict downloading. YouTube's Terms of Service, for example,
      allow downloading only where YouTube offers a download button or link, or with permission from YouTube and the
      rights holders. Check the site's terms and the rights to the content before you download, and don't share copies
      you have no right to share.
    </p>
    <p>Syphra doesn't circumvent DRM or other technical protection measures. Protected videos can't be downloaded.</p>
  </section>

  <section>
    <h3><Icon name="info" size={15} /> No affiliation</h3>
    <p>
      Syphra isn't affiliated with, endorsed by or sponsored by YouTube, Google or any other site it works with. Site
      and product names are trademarks of their owners and are used only to describe what Syphra works with.
    </p>
  </section>

  <section>
    <h3><Icon name="lock" size={15} /> Privacy</h3>
    <ul>
      <li>
        <strong>No account and no tracking.</strong> Syphra has no sign-in, analytics or ads, and sends no usage data or
        crash reports.
      </li>
      <li>
        <strong>Your data stays on this computer.</strong> Settings, the download history (titles, links and file
        locations) and logs are kept in the app's data folder, shown in
        <button type="button" class="text-link" onclick={() => ui.openSettings("about")}>About</button>. Clear finished downloads from
        the queue's ⋯ menu, or delete the data folder to remove everything.
      </li>
      <li>
        <strong>Network connections</strong> go only to the sites you download from (including the thumbnails shown in
        the app), to GitHub (to look for newer versions of Syphra and its tools, to install yt-dlp, FFmpeg and Deno,
        and to download a new Syphra when you choose Update), to SponsorBlock as below, and through your proxy if you
        set one.
      </li>
      <li>
        <strong>SponsorBlock</strong> is asked only when you choose to mark or remove sponsored segments, and only for
        YouTube videos. yt-dlp then looks up the segments at sponsor.ajay.app, a free service run by volunteers. It
        sends only the first four characters of a hash of the video's ID, which many videos share, so the service
        can't tell which video you're downloading. Nothing about you is sent beyond what any connection reveals, such
        as your IP address.
      </li>
      <li>
        <strong>Cookies</strong> are used only if you turn them on in
        <button type="button" class="text-link" onclick={() => ui.openSettings("network")}>Network &amp; cookies</button>, and only to
        fetch details and download. Syphra doesn't keep a copy of them or write them to its logs. A cookies.txt file is
        copied for each download, and the copy is deleted afterwards.
      </li>
      <li>
        <strong>The clipboard</strong> is read only when you press Paste, or when you come back to Syphra while
        “Suggest copied links” is on. Only links are taken from it, and nothing is stored or logged.
      </li>
      <li>
        <strong>Links from your browser</strong> come only when you send one with the Send to Syphra add-on or the
        bookmarklet. The page's address goes into the link box and nowhere else, and it isn't looked up, kept or
        logged unless you fetch or download it. The add-on itself collects nothing.
      </li>
      <li>
        <strong>Report a problem</strong>, in Help, opens GitHub's bug report form in your browser. To fill it in, the
        versions of Syphra and yt-dlp and your system's name and version go to GitHub in the form's address. Nothing
        else does, and nothing is reported unless you submit the form.
      </li>
      <li>
        <strong>Logs</strong> record what the app did, such as the names and folders of finished files and errors, to
        help with troubleshooting. They never contain cookies, passwords or proxy credentials. Up to seven daily log
        files are kept.
      </li>
      <li>
        <strong>The settings file</strong> keeps the proxy address you enter, with any user name in it, and the location
        of your cookies.txt file, as plain text on this computer. A proxy password is kept in your system's keychain
        instead; only where none can be used does it stay in the settings. Deleting the data folder doesn't remove it
        from the keychain: use Forget the password in
        <button type="button" class="text-link" onclick={() => ui.openSettings("network")}>Network &amp; cookies</button>.
      </li>
    </ul>
  </section>

  <section>
    <h3><Icon name="book" size={15} /> Syphra's license</h3>
    <p>
      Copyright © 2026 Meow-011. Syphra is free software: you can share it and change it under the terms of the GNU
      General Public License, version 3 or (at your option) any later version, as published by the Free Software
      Foundation. A changed version you share must use the same license and come with its source code. Syphra's own
      source code is on GitHub, linked in
      <button type="button" class="text-link" onclick={() => ui.openSettings("about")}>About</button>.
    </p>
    <p>
      The license doesn't cover the Syphra name and logo. A changed version you share needs a name and logo of its own
      (section 7 of the license, points c and e).
    </p>
    <p>
      <button
        type="button"
        class="text-link"
        aria-expanded={showLicense}
        aria-controls="license-text"
        onclick={() => (showLicense = !showLicense)}
      >
        {showLicense ? "Hide the license" : "Read the license"}
      </button>
    </p>
    <pre id="license-text" class="license-text" hidden={!showLicense}>{licenseText}</pre>
  </section>

  <section>
    <h3><Icon name="fileText" size={15} /> Third-party software</h3>
    <p>Syphra runs these tools, downloaded from their official releases, and is built with these projects:</p>
    <dl>
      <div>
        <dt>yt-dlp</dt>
        <dd>The Unlicense (public domain)</dd>
      </div>
      <div>
        <dt>FFmpeg</dt>
        <dd>
          LGPL and GPL. Syphra installs GPL builds: yt-dlp/FFmpeg-Builds on Windows and Linux, and jellyfin-ffmpeg on
          macOS. Source code is available at ffmpeg.org and from those projects.
        </dd>
      </div>
      <div>
        <dt>Deno</dt>
        <dd>MIT License</dd>
      </div>
      <div>
        <dt>Tauri</dt>
        <dd>MIT License or Apache License 2.0</dd>
      </div>
      <div>
        <dt>Svelte</dt>
        <dd>MIT License</dd>
      </div>
      <div>
        <dt>SQLite</dt>
        <dd>Public domain</dd>
      </div>
      <div>
        <dt>IBM Plex Sans Thai</dt>
        <dd>SIL Open Font License 1.1</dd>
      </div>
      <div>
        <dt>Lucide icons</dt>
        <dd>ISC License</dd>
      </div>
    </dl>
    <p>
      Other Rust and JavaScript libraries are used under the MIT License, the Apache License 2.0 and similar licenses.
      Every library built into Syphra is listed with its full license and copyright notices.
    </p>
    <p>
      <button
        type="button"
        class="text-link"
        aria-expanded={showLibraries}
        aria-controls="library-licenses"
        onclick={toggleLibraries}
      >
        {showLibraries ? "Hide the libraries' licenses" : "Read the libraries' licenses"}
      </button>
    </p>
    <pre id="library-licenses" class="license-text" hidden={!showLibraries}>{libraryLicenses ?? "Loading…"}</pre>
  </section>

  <section>
    <h3><Icon name="alert" size={15} /> No warranty</h3>
    <p>
      Syphra is provided “as is”, without warranty of any kind, as sections 15 and 16 of its license set out. Sites
      change often, so downloads can stop working or give unexpected results. To the extent the law allows, the
      developers aren't liable for any damage or loss from using it.
    </p>
  </section>

  <p class="note">This page is general information, not legal advice. Laws differ from country to country.</p>
</div>

<style>
  .note {
    color: var(--muted);
    font-size: 12.5px;
  }

  /* The GPL as published: plain text, laid out for a fixed-width font. */
  .license-text {
    margin: 0;
    color: var(--text-2);
    font-family: var(--mono);
    font-size: 11.5px;
    line-height: 1.55;
    white-space: pre-wrap;
    overflow-wrap: anywhere;
  }
</style>
