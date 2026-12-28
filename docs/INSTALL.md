# Installing Syphra

> **[← Back to the README](../README.md)** ·
> [Features](FEATURES.md) · [Install](INSTALL.md) · [User guide](USER_GUIDE.md) · [Troubleshooting](TROUBLESHOOTING.md) ·
> [Architecture](ARCHITECTURE.md) · [Development](DEVELOPMENT.md) · [Security](../SECURITY.md)

How to get Syphra running, what it needs, where it keeps its files, and how to
update or remove it. To build it yourself instead, see
[Development](DEVELOPMENT.md#building-from-source).

- [Download](#download)
- [Before you open it](#before-you-open-it)
- [Check what you downloaded](#check-what-you-downloaded)
- [The first run](#the-first-run)
- [What it needs](#what-it-needs)
- [Where Syphra keeps its files](#where-syphra-keeps-its-files)
- [Updating](#updating)
- [Removing Syphra](#removing-syphra)

## Download

Installers are attached to each release on the
[Releases](https://github.com/Meow-011/Syphra/releases) page. Pick the one for
your system:

| System | File | Notes |
|---|---|---|
| **Windows 10 or 11** (64-bit) | `.exe` or `.msi` | The `.exe` is the usual choice. The `.msi` suits computers that are managed centrally |
| **macOS** (Apple silicon and Intel) | `.dmg` | One app that runs natively on both kinds of Mac |
| **Linux** (64-bit x86) | `.deb`, `.rpm` or `.AppImage` | `.deb` for Debian and Ubuntu, `.rpm` for Fedora and openSUSE, `.AppImage` for most others |

Syphra draws its window with the system's own web view: Microsoft Edge WebView2
on Windows, WebKit on macOS and WebKitGTK 4.1 on Linux. Windows 11 includes
WebView2; on Windows 10 the installer downloads it if it's missing. On Linux,
Syphra needs glibc 2.35 or newer: Ubuntu 22.04, Debian 12, Fedora 36 or newer,
for example.

## Before you open it

The installers aren't code-signed yet, so the first time you open one, the
system warns that it doesn't know who made it. That's expected for an unsigned
app; [check the download](#check-what-you-downloaded) if you want to be sure it's
the file that was published. How the installers are made, and the plan to sign
the Windows ones, is in the [code signing policy](CODE_SIGNING.md).

- **Windows.** SmartScreen shows "Windows protected your PC". Choose
  **More info**, then **Run anyway**.
- **macOS.** Gatekeeper refuses to open the app the first time. Open
  **System Settings › Privacy & Security**, scroll down to the message about
  Syphra, and choose **Open Anyway**. If macOS says the app is damaged, it's the
  download quarantine flag on an unsigned app; remove it in Terminal with
  `xattr -dr com.apple.quarantine /Applications/Syphra.app` and open it again.
- **Linux.** Install the package with your package manager, for example
  `sudo apt install ./<file>.deb` or `sudo dnf install ./<file>.rpm`. An AppImage
  needs to be made executable first: `chmod +x <file>.AppImage`.

## Check what you downloaded

The release page shows the SHA-256 of every file. Compare it with the one your
computer works out:

| System | Command |
|---|---|
| Windows (PowerShell) | `Get-FileHash .\<file> -Algorithm SHA256` |
| macOS | `shasum -a 256 <file>` |
| Linux | `sha256sum <file>` |

If the two don't match, don't run the file: download it again.

## The first run

<p align="center">
  <img src="../img/for-readme/first-run.png" alt="Syphra on its first run: the link box, three ways to add a link, the download folder and the format, and an empty queue that says No downloads yet" width="100%" />
</p>

1. **Install the tools.** Syphra needs yt-dlp and FFmpeg to download, and Deno for
   YouTube. When any are missing, a notice at the top says which, with a button
   such as **Install yt-dlp, FFmpeg, Deno**. The same buttons are in
   **Settings › Tools**. Each tool comes from its project's official GitHub
   releases and is checked with SHA-256 before it's used. Together they take
   about 330 MB on Windows.
   - **If there's no build for your system**, install the tool with your
     system's package manager instead. Syphra finds copies that are already on
     your system.
2. **Check the download folder.** It starts as your Downloads folder. Change it
   next to "Saves to", or in Settings › General.
3. **Your first download.** Before it starts, Syphra asks you once to confirm
   that you'll use it only for content you have the right to download.

From here, the [user guide](USER_GUIDE.md) takes over.

## What it needs

- **An internet connection**, for the sites you download from and for installing
  the tools.
- **Disk space.** About 330 MB for the tools, plus room for your downloads. A
  download is put together in Syphra's data folder before it's moved to your
  download folder, so the drive that holds the data folder (usually the system
  drive) needs room for the download in progress too. Syphra warns you when
  either drive looks too small for a video.
- **Linux, for finishing downloads in the background:** the AppIndicator library
  (`libayatana-appindicator3` on Debian and Ubuntu). Without it, Syphra simply
  asks before closing while downloads run.

## Where Syphra keeps its files

| | Windows | macOS | Linux |
|---|---|---|---|
| **App data** | `%LOCALAPPDATA%\com.syphra.desktop\` | `~/Library/Application Support/com.syphra.desktop/` | `~/.local/share/com.syphra.desktop/` |
| **Logs** | `%LOCALAPPDATA%\com.syphra.desktop\logs\` | `~/Library/Logs/com.syphra.desktop/` | `~/.local/share/com.syphra.desktop/logs/` |
| **Window size and position** | `%APPDATA%\com.syphra.desktop\` | `~/Library/Application Support/com.syphra.desktop/` | `~/.config/com.syphra.desktop/` |

Inside the app data folder:

| | What it is |
|---|---|
| `syphra.db` | Your history, the queue and your settings, in a SQLite database. If it's ever damaged, Syphra keeps the old file as `syphra.db.broken-*` and starts a new one. If it can't be opened for another reason, such as another program holding it, Syphra leaves it alone and says so in the status bar. |
| `bin/` | The yt-dlp, FFmpeg and Deno that Syphra installed, with `syphra-tools.json` recording each version and SHA-256. |
| `jobs/` | One working folder per download. Removed when the download finishes or is cancelled; a paused download keeps its own so it can carry on. |

The logs are daily files, and the last seven are kept. They record what Syphra
did, including the names and folders of downloaded files, but never cookies,
passwords or proxy credentials. **Settings › About** shows the app data and log
folders, with a button to open each.

The window's size and position are kept in `window-state.json`. Delete it to have
the window open at its default size again.

## Updating

- **Syphra itself** tells you when a new version is out: the status bar says so,
  and so does Settings › About. Choose **Update** and Syphra downloads the new
  version, checks its signature, installs it and opens again. Your settings,
  history and tools are kept, since they live in the app data folder, not in the
  app. If you built Syphra yourself, the notice says **Get it** instead: download
  the new installer from the release page and run it over the old version.
- **yt-dlp, FFmpeg and Deno** update from inside Syphra: press
  **Check for updates** in Settings › Tools. Syphra also checks when it starts,
  unless you turn that off in Settings › General. Sites change often, so when
  downloads that used to work start failing, updating yt-dlp is the first thing
  to try.

## Removing Syphra

1. Uninstall the app: on Windows, from **Settings › Apps › Installed apps**; on
   macOS, by moving Syphra from Applications to the Trash; on Linux, with your
   package manager, or by deleting the AppImage.
2. Uninstalling leaves your data behind, in case you reinstall. To remove
   everything, delete the app data, logs and window folders from the table above,
   or on Windows, tick **Delete the application data** in the uninstaller of the
   `.exe` version. That removes your history, settings, the tools Syphra
   installed and its logs.
   A saved proxy password is kept in your system's keychain instead: press
   **Forget the password** in **Settings › Network & cookies** before you
   uninstall, or delete Syphra's entry from the keychain afterwards.

Downloaded videos and audio are never touched, whether you remove downloads from
the list, clear the history or uninstall Syphra.
