<div align="center">
  <h1><img src="src/assets/brand/Syphra-logo-navbar.svg" alt="Syphra" width="480" /></h1>

  <p><b>Paste a link, see exactly what you'll get, and save the video or audio you have the right to keep.</b></p>

  <p>
    <a href="https://github.com/Meow-011/Syphra/releases/latest"><img src="https://img.shields.io/github/v/release/Meow-011/Syphra?color=dc2626" alt="Latest release" /></a>
    <img src="https://img.shields.io/badge/platform-Windows%20%7C%20macOS%20%7C%20Linux-dc2626.svg" alt="Windows | macOS | Linux" />
    <img src="https://img.shields.io/badge/built%20with-Tauri%202%20%2B%20Svelte%205-dc2626.svg" alt="Built with Tauri 2 and Svelte 5" />
    <img src="https://img.shields.io/badge/powered%20by-yt--dlp%20%2B%20FFmpeg-dc2626.svg" alt="Powered by yt-dlp and FFmpeg" />
    <img src="https://img.shields.io/badge/license-GPL--3.0--or--later-dc2626.svg" alt="License: GPL-3.0-or-later" />
  </p>

  <p>
    <a href="https://github.com/Meow-011/Syphra/releases"><b>Download</b></a> ·
    <a href="docs/FEATURES.md">Features</a> ·
    <a href="docs/INSTALL.md">Install</a> ·
    <a href="docs/USER_GUIDE.md">User guide</a> ·
    <a href="docs/TROUBLESHOOTING.md">Troubleshooting</a> ·
    <a href="https://github.com/sponsors/Meow-011">Sponsor</a>
  </p>
</div>

<p align="center">
  <img src="img/for-readme/main.png" alt="Syphra with a video's details on the left, ready to download as MP4, and the queue on the right with downloads running, waiting, paused and finished" width="100%" />
  <br />
  <sub>The videos and channels in these screenshots are made up for this page.</sub>
</p>

Syphra is a desktop app for Windows, macOS and Linux that saves video and audio
from YouTube, Vimeo, SoundCloud, the Internet Archive and the many other sites
[yt-dlp](https://github.com/yt-dlp/yt-dlp) supports. It shows you what a link
holds before anything is downloaded, keeps a queue that survives restarts, and
sets up yt-dlp, FFmpeg and Deno for you. No account, no ads and no tracking.

*(Honestly, I made Syphra for myself. If it turns out useful to you too, that makes me happy.)*

## What it does

### 🔗 See what you'll get first
- Paste a link anywhere in the window, drag it in from your browser, or drop a whole list of links at once.
- Or send the page you're on from your browser: the Send to Syphra add-on for Firefox, or a bookmarklet in any browser, puts it in the link box. Nothing downloads until you say so.
- The thumbnail, channel, views, likes, chapters, subtitles and license (such as Creative Commons) show up before you download, along with the resolution, frame rate and codecs you'll get and roughly how big the file will be.
- Says so when you've downloaded the video before, when it's already in the queue, or when the drive is short on space.
- On YouTube, a graph shows the most replayed moments, and the scissors beside a chapter download just that part.

<p align="center">
  <img src="img/for-readme/details.png" alt="The details of a video: the most replayed graph with its peak marked, and the list of chapters, each with a scissors button" width="100%" />
</p>

### 🎞️ Formats and options
- MP4 that plays almost anywhere, the best quality there is (up to 4K or 8K, in MKV, in the codec you choose), the original audio track, or MP3, with a resolution limit if you want one.
- On dubbed videos, the audio language you want, or every language in one file.
- Trim to a time range, save one file per chapter, or cut out or mark sponsored segments on YouTube with SponsorBlock.
- Embed or save subtitles in the languages you choose, the thumbnail, the chapters and the video's info.

<p align="center">
  <img src="img/for-readme/options.png" alt="The four formats, the resolution menu with the size of each choice, a line saying exactly what the file will contain, and More options opened" width="100%" />
</p>

### 📋 Queue, playlists and history
- Choose videos from a playlist (Shift-click selects a range), saved in order into a folder named after it.
- Up to three downloads at a time. Pause, resume, retry, move one to the top, or limit their speed.
- The queue is still there after you close Syphra, and it can finish in the background from the notification area, menu bar or system tray.
- Finished downloads are grouped by day. Open them, drag them into another app, or fetch one again in another format.

<p align="center">
  <img src="img/for-readme/playlist.png" alt="A playlist of twelve videos with checkboxes, one marked unavailable, and the option to save them in a folder named after the playlist" width="100%" />
</p>

### 🧰 The tools, looked after
- Installs and updates yt-dlp, FFmpeg and Deno from their official GitHub releases, and checks each download with SHA-256 before using it.
- Six pixel hearts in the corner show at a glance whether everything is ready.
- Tells you when a new version of Syphra is out, and installs it when you press **Update**, once its signature checks out.
- When a site asks you to prove you're not a bot, Syphra tries again by itself, then explains what helps.

## Built to stay out of your way

- **Nothing to sign up for.** No account, analytics, ads or crash reports. Your settings, history and logs stay on your computer. [What leaves the machine](SECURITY.md#what-leaves-the-machine).
- **Your download folder stays tidy.** Each download is put together in a working folder of its own and moved over only when it's finished. A name that's taken gets a number instead of being overwritten, and cancelling leaves nothing behind.
- **Cookies and a proxy only when you need them.** For age-restricted or members-only videos, from your browser or a `cookies.txt` file. Syphra never keeps a copy of your cookies or writes them to its logs.
- **The window never freezes.** Downloads, and reading yt-dlp's output, run in the background.
- **Errors in plain words.** A failed download says what went wrong and what to try, with a button to the setting that fixes it.

## Get started

1. Download the installer for your system from **[Releases](https://github.com/Meow-011/Syphra/releases)**: `.msi` or `.exe` for Windows, `.dmg` for macOS (Apple silicon and Intel), and `.deb`, `.rpm` or `.AppImage` for Linux. The installers aren't signed yet, so Windows and macOS warn the first time you open one: [what to do about it](docs/INSTALL.md#before-you-open-it). You can also [build it from source](docs/DEVELOPMENT.md#building-from-source).
2. Open Syphra and press **Install** on the notice at the top. It sets up yt-dlp, FFmpeg and Deno.
3. Copy a video's link, press **Ctrl+V** (**⌘V** on a Mac) anywhere in the window, choose a format and press **Download**.

The [user guide](docs/USER_GUIDE.md) walks through everything else, step by step.

## The name

**Syphra** (say *SIF-rah*) blends **siphon**, a tube that draws liquid from one
place to another, which is just what Syphra does with clips, with a hint of
**cipher**, as in decoding: working out how a stream is put together, then
drawing it down for you to keep.

## Documentation

| | |
|---|---|
| **[Features in detail](docs/FEATURES.md)** | Everything Syphra does, and why it works the way it does |
| **[Install](docs/INSTALL.md)** | Requirements, unsigned installers, the first run, where files are kept, updating and removing |
| **[User guide](docs/USER_GUIDE.md)** | Adding links, formats, the queue, settings and shortcuts, step by step |
| **[Troubleshooting](docs/TROUBLESHOOTING.md)** | Symptoms, causes and fixes, from bot checks to missing tools |
| **[Changelog](CHANGELOG.md)** | What's new in each version |
| **[Architecture](docs/ARCHITECTURE.md)** · **[Development](docs/DEVELOPMENT.md)** | For developers: how it's built, building from source, tests and releases |
| **[Contributing](CONTRIBUTING.md)** · **[Code of conduct](CODE_OF_CONDUCT.md)** | Reporting a problem, suggesting an idea or sending a change, and how everyone taking part treats each other |
| **[Security and privacy](SECURITY.md)** · **[Third-party notices](THIRD-PARTY-NOTICES.md)** | What leaves the machine, reporting a problem, and the software Syphra uses |
| **[Code signing policy](docs/CODE_SIGNING.md)** | How the installers are built and approved, and why they aren't signed |

## Support Syphra

Syphra is free. If it's useful to you,
[sponsoring it on GitHub](https://github.com/sponsors/Meow-011) helps keep it
going. Starring the repository,
[reporting a problem or suggesting an idea](CONTRIBUTING.md) helps too.

## License and use

Syphra is free software under the
[GNU General Public License, version 3 or later](LICENSE): you can use it, study
it, share it and change it. A changed version you share has to be under the same
license, with its source code. Syphra comes with no warranty. The tools it runs
and the libraries it's built with keep their own licenses: see
[`THIRD-PARTY-NOTICES.md`](THIRD-PARTY-NOTICES.md), and
[`THIRD-PARTY-LICENSES.txt`](THIRD-PARTY-LICENSES.txt) for every library's full
license.

The license covers the code, not the Syphra name and logo. If you share a changed
version, give it a name and logo of its own, so nobody mistakes it for Syphra.
These are additional terms under section 7 of the license, points (c) and (e).

Use Syphra only for content you have the right to download: your own uploads,
content whose owner has given permission, or content published under a license
that allows it, such as Creative Commons. Copyright law and each site's terms of
service can restrict downloading. Syphra doesn't get around DRM, isn't
affiliated with YouTube or any other site, and the developers hold no liability
for misuse.

Built with [Tauri](https://tauri.app/), [Svelte](https://svelte.dev/),
[Rust](https://www.rust-lang.org/) and [SQLite](https://sqlite.org/), and runs
[yt-dlp](https://github.com/yt-dlp/yt-dlp), [FFmpeg](https://ffmpeg.org/) and
[Deno](https://deno.com/).
