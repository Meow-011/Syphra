# Security and privacy

> **[← Back to the README](README.md)** · [Features](docs/FEATURES.md) · [Install](docs/INSTALL.md) ·
> [User guide](docs/USER_GUIDE.md) · [Troubleshooting](docs/TROUBLESHOOTING.md) · [Architecture](docs/ARCHITECTURE.md)

- [Reporting a vulnerability](#reporting-a-vulnerability)
- [Scope](#scope)
- [What Syphra is for](#what-syphra-is-for)
- [How Syphra protects you](#how-syphra-protects-you)
- [What leaves the machine](#what-leaves-the-machine)
- [What stays on the machine](#what-stays-on-the-machine)
- [Supported versions](#supported-versions)

## Reporting a vulnerability

Please report security problems **privately**, never with the details in a
public issue, pull request or discussion.

- Use the repository's **Security** tab and choose **Report a vulnerability**,
  or go straight to the
  [private report form](https://github.com/Meow-011/Syphra/security/advisories/new).
  That opens a private advisory that only the maintainers can see.
- If that option isn't there, open an issue that says only
  *"Security issue, requesting a private channel"*, with no details, and you'll
  be given one.

**What helps:** the versions of Syphra and yt-dlp (both are in the status bar),
your system, what you did, what happened and what you expected. Leave out
cookies, passwords and anything else personal; they're never needed to show a
problem.

## Scope

In scope: the Syphra app, meaning the window, the Tauri shell and the
`syphra-core` engine, how it installs and runs its tools, and how it handles
links, files, cookies and proxy credentials, and the Send to Syphra add-on for
Firefox (`extension/firefox`).

Out of scope: problems in yt-dlp, FFmpeg or Deno themselves, which belong with
those projects, and the behavior of the sites Syphra downloads from.

## What Syphra is for

Saving videos and audio you have the right to save: your own uploads, content
whose owner has given permission, or content published under a license that
allows it, such as Creative Commons. Syphra doesn't circumvent DRM or other
technical protection, and it never will.

## How Syphra protects you

- **No account and no tracking.** No sign-in, analytics, ads or crash reports, and
  no usage data is sent anywhere.
- **Cookies only when you turn them on.** They're read from your browser or your
  `cookies.txt` file at the moment they're needed. Syphra never keeps its own
  copy, apart from a copy of `cookies.txt` made for each download and deleted
  afterwards, and never writes cookies to its logs.
- **Logs without secrets.** Command lines pass through a redaction step before
  they're logged, so cookies, passwords and proxy credentials never reach the log
  files.
- **The proxy's password in the system's keychain.** A password written into the
  proxy address moves to Windows Credential Manager, the macOS Keychain or the
  Secret Service on Linux, and the settings keep the address without it. yt-dlp
  gets the proxy through its environment, not its command line, which other
  programs on the computer can read. Changing the proxy address forgets the
  password, and the keychain keeps it with the address it was given for, so
  it's never sent to a different proxy, not even when the settings change
  outside Syphra.
- **Nothing goes around the proxy.** Not even the pictures in the window:
  Syphra fetches them itself, and the window's content security policy lets it
  load no picture from the web directly. FFmpeg, which yt-dlp hands some
  downloads to, can only use an http:// proxy. With a SOCKS or https:// one, streams go
  through yt-dlp's own downloader, FFmpeg is given a proxy address where nothing
  answers, so a download it's still handed fails rather than connecting
  directly, and clips and live recordings, which only FFmpeg makes, wait for an
  http:// proxy.
- **Links can't become commands.** yt-dlp is started with an argument list, never
  through a shell, always with `--ignore-config`, and with the link after `--`.
  Links that start with `-` are refused.
- **Web pages can't start downloads.** Any web page can open a `syphra://`
  link, which the browser add-on and the bookmarklet use to send links. Syphra
  takes only a web link from one, checked like a typed link, and only puts it in
  the link box: nothing is looked up or downloaded until you ask, whatever the
  settings say. The link itself isn't logged.
- **Tools from official sources only.** yt-dlp, FFmpeg and Deno come from their
  projects' GitHub releases over HTTPS, are checked with SHA-256 before they're
  installed, and are installed all or nothing, so a failed update can't leave a
  half-written tool behind.
- **Signed updates of Syphra itself.** Every update file is signed with Syphra's
  own update key, and the app has the matching public key built in. Update
  installs a file only if its signature matches and it was signed for the very
  version announced, so a changed file, or an older release passed off as a new
  one, is refused. Nothing installs until you choose **Update**. The private key
  never leaves the developer's computer and the repository's encrypted secrets,
  and only a release's own signing step can read it there: the steps that build
  Syphra, and run the build scripts of its dependencies, never get it.
- **A window with few powers.** The web page has only Tauri's `core:default`
  permissions and a strict content security policy. Opening files, the
  clipboard, dragging files out and similar actions are done in Rust, which
  accepts only paths and links it recorded itself: it opens only the files of
  completed downloads, and only `http` and `https` web pages.
- **Your files are safe from Syphra.** It never overwrites a file, never deletes
  a download you remove from the list, and keeps its working files out of your
  download folder. Playlist folder names are cleaned so they can't point outside
  the folder you chose.
- **Unsigned installers, for now.** Until they're code-signed, check the SHA-256
  of what you download against the release page. See
  [Install](docs/INSTALL.md#check-what-you-downloaded).

## What leaves the machine

| Where | When | What is sent |
|---|---|---|
| **The site you download from** | When you fetch a link's details and when you download | yt-dlp's ordinary requests for the page and the media. Your cookies only if you turned them on. Through your proxy, if you set one |
| **The site's image servers** | While the window shows thumbnails and channel pictures | Requests for those pictures, made by Syphra rather than the window, never with cookies. Only `https` pictures are fetched. Through your proxy, if you set one |
| **YouTube channel pages** | When a YouTube video's details are shown | A request for the channel's page, to read its picture and verified badge, once per channel and never with cookies |
| **GitHub** | When Syphra checks for a newer version of itself or of the tools (at startup, unless you turn that off, or when you ask), when it installs a tool, and when you choose **Update** | Requests for the latest release information, the tool's files and Syphra's update file. Through your proxy, if you set one |
| **GitHub's bug report form**, in your browser | Only when you choose **Report a problem** in Settings › Help | Nothing by itself: the form opens with the versions of Syphra and yt-dlp and your system filled in, and only what you submit there is sent. Nothing about your downloads is in it |
| **SponsorBlock** (`sponsor.ajay.app`) | Only for YouTube videos, and only when you choose to mark or remove sponsored segments | The first four characters of a hash of the video's ID, which many videos share, so the service can't tell which video you're downloading |

Nothing about you is sent beyond what any connection reveals, such as your IP
address. There is no Syphra server: nothing is ever sent to the developers.

## What stays on the machine

| What | Where it's kept |
|---|---|
| Your settings, download history (titles, links and file locations) and the queue | `syphra.db` in the app data folder |
| Logs: what Syphra did, including the names and folders of downloaded files, and errors | Daily files in the logs folder, the last seven kept |
| The proxy address you entered, with any user name in it, and where your `cookies.txt` is | In the settings, as plain text |
| The proxy's password | In the system's keychain. Only where none can be used, such as a Linux desktop without a Secret Service, does it stay in the proxy address in the settings, as plain text |
| The tools Syphra installed | `bin/` in the app data folder |
| Downloads in progress | `jobs/` in the app data folder, removed when each download finishes or is cancelled. One that couldn't be moved into its folder stays there until **Save again** moves it or it's removed |

The clipboard is read only when you press **Paste**, or when you come back to
Syphra while "Suggest copied links" is on. Only links are taken from it, and
nothing is stored or logged.

A link from your browser comes only when you send one with the add-on or the
bookmarklet. The add-on can't see a page until you use it on that page, keeps
nothing and collects nothing.

To remove everything Syphra keeps, delete its folders, listed in
[Where Syphra keeps its files](docs/INSTALL.md#where-syphra-keeps-its-files).
Settings › About shows them too.

## Supported versions

Syphra is young, and only the latest release receives fixes. The tools it runs
are updated separately, from Settings › Tools.
