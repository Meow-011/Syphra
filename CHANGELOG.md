# Changelog

All notable changes to Syphra are listed here, newest first. Version numbers
follow [Semantic Versioning](https://semver.org/), and the layout follows
[Keep a Changelog](https://keepachangelog.com/).

## [Unreleased]

## [1.2.0] - 2026-12-28

Syphra can now record live streams and premieres, and this version fixes a
number of problems, among them Linux builds that didn't start on Ubuntu 22.04 or
Debian 12. Coming from 1.1.0, press **Update** in Syphra. Coming from 1.0.0, or
on a Linux system where 1.0 and 1.1 didn't start, install it from the release
page once.

### Added

- **Live streams and premieres.** A stream that's live can be recorded, and
  one that hasn't started waits until it does and is then recorded. **Stop**
  saves what was recorded as a normal file, and a recording ends by itself with
  the stream. Recordings run beside the downloads, without waiting for a turn,
  and closing Syphra saves them.
- **Report a problem**, in Settings › Help, opens GitHub's bug report form in
  your browser with the versions of Syphra and yt-dlp and your system already
  filled in. Nothing about your downloads goes in.

### Changed

- **A smaller app.** The logo and the pictures in the window take about
  1.2 MB less, looking the same: each held the same image six times.

### Fixed

- **Choosing videos in a playlist.** Clicking a video's tick changed the
  selection, but the tick itself stayed as it was.
- **Linux builds start on Ubuntu 22.04 again.** Syphra 1.0 and 1.1 needed glibc
  2.39, from Ubuntu 24.04 on, though the install guide promised 22.04. The Linux
  builds now need glibc 2.35 or newer, such as Ubuntu 22.04 and Debian 12, and
  a release can't go out needing more.
- **YouTube's limit on requests no longer looks like a removed video.**
  "This content isn't available, try again later" now says that YouTube is
  getting too many requests, that the limit can last up to an hour, and what
  helps, and Syphra doesn't try again within seconds, which only adds requests.
  A captcha counts as a bot check too.
- **Saving to another drive.** A download saved to a different drive from
  Syphra's data folder was copied straight under its own name, so if Syphra or
  the computer stopped halfway, a cut-off file that looked finished was left
  behind. It's now copied under a temporary name and takes its own name only
  once it's complete.
- **A history file that can't be opened is no longer set aside.** Syphra used
  to move `syphra.db` aside and start an empty one whenever it couldn't open
  it, even when nothing was wrong with the file: another program holding it
  for a moment, a full disk, or a newer Syphra's history after going back a
  version. Now only a damaged file is moved aside. Otherwise the file is left
  as it is, Syphra opens with a list that lasts until it closes, and the status
  bar says why. Opening it also waits for a file another program holds briefly.
- **"Just now" moves on.** Times such as "just now" and "5 minutes ago" in the
  queue now change while the window stays open.
- **The keyboard focus stays in the queue.** After Retry, Remove, Pause or
  Resume on a row, or when a download ends, the focus went back to the top of
  the window. It now stays on the row, or moves to the next one when the row is
  gone.
- **Screen readers hear each step of a tool install once.** While yt-dlp,
  FFmpeg or Deno downloaded, the notice was read out again with every new byte
  count, several times a second. Now each step is announced once.
- **"Download right away" leaves the focus alone.** When it queued a link
  after you had moved on, typing in another box or going through the queue, it
  pulled the focus back to the link box.
- **A proxy that can't be saved stays in its box.** A mistyped proxy was
  refused, and what you'd typed was replaced with the proxy saved before, so it
  had to be typed again. It now stays, to be corrected. The same goes for a
  browser profile.
- **When Windows' update installer can't start.** If it couldn't, for example
  because its permission prompt was declined, Syphra stayed open but hidden,
  with downloads paused and the queue stopped. Now the window stays, says what
  went wrong, and the downloads carry on.
- **Cmd+Q on a Mac does what closing the window does.** It quit at once, even
  with downloads running: no question first, and no finishing them in the
  background when that's turned on. With the window already hidden, it quits.
- **Clicking Syphra in the Dock brings its window back** when it's hidden,
  finishing downloads in the background, or minimized.
- **Update only in an installed Syphra on a Mac.** A copy built from source and
  run from its build folder offered Update, which can only replace an installed
  app.

### Security

- **No cookies in error details.** When a `cookies.txt` file had a line yt-dlp
  couldn't read, its warning quoted the whole line, cookie value and all, and
  the warning could end up in a failed download's details, and with
  **Copy details** on the clipboard. Syphra now hides such lines, and any user
  name and password in a web address, such as a proxy's, before they're shown
  or logged.
- **Nothing goes around a SOCKS or https:// proxy.** FFmpeg, which yt-dlp
  hands clips and some streams to, can only use an http:// proxy, and through
  any other kind it connected to the site directly. Streams now go through
  yt-dlp's own downloader, which uses the proxy, whatever still reaches FFmpeg
  fails instead of going around it, and clips wait for an http:// proxy:
  the time range says so, and Settings › Network & cookies explains why.
- **The update key stays away from the build.** The key that signs Syphra's
  updates is now read only by a release's own signing step, which runs after
  the build and waits for the maintainer's approval: the steps that build
  Syphra, and run its dependencies' build scripts, never get it. Releases are
  built only from code that passes every check, the build's third-party steps
  are pinned to exact versions, and a weekly check looks for known
  vulnerabilities in the Rust libraries Syphra uses.

## [1.1.0] - 2026-12-27

Syphra can now update itself. Coming from 1.0.0, install this version from the
release page once, as before: from here on, new versions install themselves.

### Added

- **Update from inside Syphra.** When a new version is out, press **Update** in
  the status bar or in Settings › About. Syphra downloads the version made for
  the way you installed it (the `.exe` or `.msi` installer on Windows, the app on
  macOS, the AppImage, `.deb` or `.rpm` on Linux), installs it and opens again.
  If downloads are running, it asks first: they pause and keep what they've
  downloaded. You can cancel while it downloads. Builds from source still get
  **Get it**, which opens the release page.
- **What's new** in Settings › About opens the new version's release notes.
- **Every library's license.** Settings › Legal & privacy can now show the full
  license and copyright notices of every library built into Syphra, also in
  `THIRD-PARTY-LICENSES.txt`.

### Security

- **Signed updates.** Every update file is signed with Syphra's own key, and the
  app has the matching public key built in. A file that doesn't match, or that
  was signed for a different version than the one announced, is never installed.

## [1.0.0] - 2026-12-27

The first public version. Syphra is free software under the GNU General Public
License, version 3 or later.

### Added

- **Links.** Paste a link anywhere in the window, drag it in from a browser, or
  add several at once. Links in the clipboard are offered when the window comes
  to the front, and never fetched by themselves.
- **Details before downloading.** The thumbnail, channel, views, likes,
  chapters, subtitles and license, YouTube's most replayed graph, and exactly
  what the file will contain and roughly how big it will be.
- **Formats.** MP4, the best quality there is (MKV), the original audio or MP3,
  with a resolution limit. Trim to a time range, or download a single chapter.
- **More options.** Subtitles and the thumbnail, embedded or saved as files,
  chapters, one file per chapter, and SponsorBlock on YouTube.
- **Playlists.** Choose the videos you want; they're saved in order into a folder
  named after the playlist.
- **The queue.** Up to three downloads at a time, listed in the order they'll
  run. Pause, resume, retry, move one to the top, limit the speed, and undo a
  removal. The queue survives restarts and can finish in the background from
  the notification area, menu bar or system tray.
- **History.** Finished downloads are grouped by day and say what was saved.
  Search them, open them, drag them into another app, or download one again with
  other options.
- **Files.** Each download is put together in a working folder of its own and
  moved over when it's done. A name that's taken gets a number, and the free
  space on the drive is shown before you download.
- **Tools.** yt-dlp, FFmpeg and Deno are installed and updated from their GitHub
  releases on Windows, macOS and Linux, and each download is checked with SHA-256
  before it's used.
- **Bot checks.** When a site asks for proof that you're not a bot, Syphra tries
  again by itself after 5, 10 and 20 seconds, then explains what helps.
- **Cookies and a proxy**, used only where they're needed. A proxy password is
  kept in the system's keychain, not in Syphra's settings.
- **Desktop.** Progress on the taskbar, one notification when the queue is done,
  the computer kept awake while downloading, the window's size and place
  remembered, right-click menus and keyboard shortcuts.
- **Updates.** Syphra tells you when a newer version is published, in the status
  bar and in Settings › About, with a link to the release page. Nothing installs
  by itself, and the check can be turned off.
- **Settings** with Help and Legal & privacy pages, a zoom setting, and
  announcements for screen readers.
- Installers for Windows, macOS and Linux.

[Unreleased]: https://github.com/Meow-011/Syphra/compare/v1.2.0...HEAD
[1.2.0]: https://github.com/Meow-011/Syphra/compare/v1.1.0...v1.2.0
[1.1.0]: https://github.com/Meow-011/Syphra/compare/v1.0.0...v1.1.0
[1.0.0]: https://github.com/Meow-011/Syphra/releases/tag/v1.0.0
