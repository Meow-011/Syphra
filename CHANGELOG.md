# Changelog

All notable changes to Syphra are listed here, newest first. Version numbers
follow [Semantic Versioning](https://semver.org/), and the layout follows
[Keep a Changelog](https://keepachangelog.com/).

## [Unreleased]

## [1.4.0] - 2027-01-01

This version takes links from your browser: the new **Send to Syphra**
add-on for Firefox, or a bookmarklet in other browsers, puts the page you're
on in Syphra's link box. You can also choose the audio language of dubbed
videos, and the video codec for Best quality, and it fixes a security
problem on Linux. Coming from 1.1.0 or newer, press **Update** in Syphra.
Coming from 1.0.0, or on a Linux system where 1.1.0 didn't start, install it
from the release page once.

### Added

- **Send links from your browser.** The new **Send to Syphra** add-on for
  Firefox puts a button on the toolbar and items in the right-click menu, and
  a bookmarklet in Settings › General does the same for the page you're on in
  Chrome, Edge and other browsers. The page or link goes into Syphra's link
  box, starting Syphra if it isn't running, and nothing is fetched or
  downloaded until you choose to. For this, the installers register Syphra
  for `syphra://` links.
- **Choose the audio language of dubbed videos.** A video with dubbed audio
  tracks gets an **Audio** menu beside the resolution: its original language,
  another, or all of them in one file, the one you prefer playing first. The
  language you pick is remembered, and used for later videos and playlists
  wherever a video has it. The size estimate follows the choice.
- **Choose the video codec for Best quality.** More options has **Video
  codec**: Any, AV1, VP9 or H.264, for a TV or player that can't play the
  codec a video comes in by default. It lists the codecs the video has, and the
  highest resolution of each, and the size estimate follows the choice.

### Changed

- **Folders and links in Settings are no longer in boxes.** The download
  folder, the cookie file, and the links and folders in About each sit on a
  line of their own between thin rules, as sections do everywhere in Syphra.

### Fixed

- **What Best quality says you'll get matches the download on YouTube.**
  For YouTube, yt-dlp puts the higher-bitrate "Premium" streams first and
  downloads one when a video has it, but Syphra's estimate named another
  stream at the same resolution: AV1 instead of VP9, and a smaller size. The
  estimate now ranks formats in the order yt-dlp uses for each site.
- **A row's right-click menu stays open on macOS and Linux.** With a link
  too long to show whole in the link box, right-clicking a row in the queue
  could open its menu and close it at once: the box scrolling back to the
  start of the link, as the row took the focus, counted as scrolling the
  window.

### Security

- **D-Bus can't lock up on Linux.** zbus, the library Syphra uses to talk
  over D-Bus on Linux, could lock up a D-Bus service so that it stopped
  answering, if another program on the same computer asked about it at the
  wrong moment (RUSTSEC-2026-0752). It's updated to 5.19.3 and 6.12.0, which
  fix it.

## [1.3.1] - 2026-12-30

This version fixes ways a download could be lost, or leave files behind,
while it was moved into its folder: a cancelled **Save again**, a power cut,
or a drive pulled out. It also puts back a tool an interrupted update set
aside, and fixes a security problem on Linux. Coming from 1.1.0 or newer,
press **Update** in Syphra. Coming from 1.0.0, or on a Linux system where
1.1.0 didn't start, install it from the release page once.

### Changed

- **Linux releases are built in an Ubuntu 22.04 container,** as GitHub
  retires its Ubuntu 22.04 machines in April 2027. They run where they did:
  on systems with glibc 2.35 or newer, such as Ubuntu 22.04 and Debian 12.

### Fixed

- **Cancelling a Save again keeps the download.** Cancelling one while it
  was being moved into its folder, which takes a while on another drive,
  deleted the finished download without asking. It's now kept, as it is when
  a waiting one is cancelled, and only removing it from the list deletes it.
  The same goes for the part a recording saves when it starts over. A
  download paused while being moved is cancelled without asking "Cancel and
  delete what's downloaded so far?", since nothing is deleted.
- **A recording that starts over keeps the part it saved.** If the record of
  that move couldn't be deleted, such as while a scanner held it, the new
  recording moved the part back out of the download folder, and it was
  deleted with the recording's own files.
- **A power cut during a move onto another drive loses nothing.** If the
  power went as a download was moved to another drive, the next try could
  delete the copy and save an empty file in its place, marked as done. The
  move now makes sure the file's new name is on the disk before deleting the
  original, and the next try puts a whole copy back where it came from.
- **A drive pulled out during a move is cleaned up once it's back.** If a USB
  drive or network share went away while a download was moved onto it, empty
  files with the download's names and a hidden part copy stayed in the
  folder, and **Save again** saved the download as "(1)". They're now removed
  once the drive is back, and the download keeps its own name. If **Save
  again** finds its download on a drive that's away, the row says to connect
  the drive instead of saying the download is gone.
- **A crash during a move leaves nothing behind.** The empty files holding a
  download's names, and the folder for its chapter files, were written down
  only after they were made, so a crash in between could leave one for good,
  and the download was then saved as "(1)".
- **A fault during a move keeps the download.** If a fault in Syphra stopped
  a download while its file was moved into its folder, as **Save again**
  does, the finished file was deleted with the rest of the download's files.
  It's now kept, as when the move fails, and **Save again** can try once
  more.
- **A tool an update set aside comes back.** If Syphra stopped in the middle
  of updating a tool, the next start puts the old copy back, but not when a
  download started at once, as resumed ones do, so FFmpeg could stay missing
  until another start. It's now put back either way, and downloads use it
  right away. An old copy deleted only in part is never put back.
- **Stop and save is greyed out while a recording is being saved.** The
  right-click menu still offered it then, though the row's **Stop** button
  was greyed out.

### Security

- **D-Bus messages can't cut Syphra off on Linux.** Another program on the
  same computer could send one that cut Syphra off from D-Bus or used up its
  memory (RUSTSEC-2026-0740, RUSTSEC-2026-0741). zbus is updated to 5.19.2
  and 6.11.1, and zvariant to 5.15.2, which fix them.

## [1.3.0] - 2026-12-29

This version makes downloads and recordings harder to lose: a download that
can't be moved into its folder is kept, a recording cut off keeps what it had,
and recordings check their folder before they start. It also fixes a number of
problems. Coming from 1.1.0 or 1.2.0, press **Update** in Syphra. Coming from
1.0.0, or on a Linux system where 1.1.0 didn't start, install it from the
release page once.

### Added

- **Recordings check their folder first.** A recording is written to Syphra's
  own folder and moved into the download folder when it ends, maybe hours
  later. Before one starts, Syphra now makes sure it can write to the download
  folder, and **Record** waits if it can't. A note says when the folder is on a
  removable or network drive, which has to be there when the recording ends,
  or when less than 4 GB is free. Syphra looks again when you come back to
  its window, so a drive plugged in meanwhile counts.
- **Arrow keys for choices.** The choices in Settings › General, the cookie
  source and the queue's status tabs move with the arrow keys, Home and End,
  and Tab stops only at the chosen one.
- **More for screen readers.** Adding downloads, a list of links being queued
  and a recording that starts are read out, as finished and failed downloads
  already were, and each row in the queue says its state after its title, such
  as "Paused at 40%".

### Changed

- **Download waits for subtitle languages it can use.** A language code
  Syphra couldn't use left the subtitles out of the download, with only a note
  under the box. **Download** now waits, saying "Fix the subtitle languages
  first", and the note says what's wrong. With the options folded away, the
  line beside **More options** says so too, as it now does for a time range
  that can't be used.
- **Tool updates wait for a link being looked up.** Fetching a link's details
  runs the tools, so installing or updating one meanwhile failed with "the
  tools are in use". The buttons now wait, grayed out with the reason, as they
  do while downloads run.
- **Updating says what happens to recordings.** The question before an
  update, in Settings › About and in the status bar, says which downloads
  pause and which recordings are stopped and saved, even with only finished
  downloads listed.
- **Recordings are explained where the rest is.** Help covers live streams and
  premieres, and the hints for the proxy and for "Download right away" mention
  them. In a list of links, a stream that has just ended says its video will
  be ready soon instead of offering to record it.
- **Building Syphra needs Rust 1.94 and Node.js 22.12 or newer,** as its
  libraries already did. `Cargo.toml` and the development guide now say so.

### Fixed

- **A download that can't be moved into its folder is kept.** When the
  download folder's drive was full, unplugged or read-only, the finished
  download was deleted. It's now kept, and its row says it wasn't saved:
  **Save again** moves it without downloading it again, and **Show file**
  finds it to copy by hand. Closing Syphra while a download is copied to
  another drive no longer leaves half a file behind; the copy continues next
  time. If Syphra or the computer stops in the middle of a move, the next try
  takes back what was moved and saves the download under its own name, not
  with "(1)" added. Cancelling a **Save again** that waits in the queue keeps
  the download instead of deleting it.
- **"Resume unfinished downloads automatically" works after closing.**
  Closing Syphra stored running downloads as paused, so the next start never
  continued them. They now continue, or wait paused with the setting off. One
  you paused or cancelled just before closing doesn't start again by itself.
- **A download never runs twice at once.** When Syphra carried on because
  Windows' update installer couldn't start, a download that was still
  stopping could start again beside itself. It now waits, paused.
- **Pause all in the tray works every time.** After Syphra had gone to the
  background twice, it paused and resumed at once.
- **The cancel question stays with its download.** When a download went back
  to waiting while its question was open, the question came back out of
  nowhere once the download started again, and took the focus. It also took
  the focus back each time its row was drawn again, such as after switching
  the queue's tabs.
- **The right-click menu acts on the download as it is.** It acted on the
  download as it was when the menu opened: **Cancel** could skip its
  question, and **Pause** could act on a download that had finished meanwhile.
  If the download changed or left the list while the menu was open, the menu
  now says so and does nothing.
- **Nothing happens behind a dialog.** With Settings or another dialog open, a
  link dropped on the window went into the link box behind it, and
  right-clicking selected text opened a menu that couldn't be reached. Both
  now wait until the dialog closes.
- **Cmd+Q asks first with the window minimized.** On macOS it quit at once,
  without the question closing asks while downloads run.
- **Live streams sent over plain HTTP are recorded.** Internet radio and
  HTTP-FLV streams downloaded without **Stop**, and their pause couldn't
  continue. FFmpeg now records them as it does other streams, and a recording
  that's cut off is named for what it holds, not always `.ts`.
- **A recording cut off keeps what it had.** When a recording stopped
  without being saved, such as when the computer turned off, its next start
  saves what it had recorded and then records anew. If something ended that
  start early, such as a missing tool, what it had recorded was deleted. It's
  now saved before anything else, and if the download folder refuses it, it
  waits with **Save again**.
- **A recording saved as it was isn't lost.** When a recording couldn't be
  ended the usual way, Syphra saved what FFmpeg had written, but if renaming
  that file failed, the recording was deleted. It now takes its name as it's
  moved into the folder, and is kept for **Save again** if that fails.
- **No download is saved hidden.** A title can start with a dot: a stream at
  an address ending in `/.m3u8` is called `.m3u8`. Its file then started with
  one too, which hides it on macOS and Linux. Saved names now leave it out.
  A name Windows keeps for devices, such as `CON` or `NUL`, now gets an
  underscore, so Windows can save it.
- **A video with "socks" in its title isn't a proxy problem.** Any error that
  mentioned "socks" sent you to the network settings.
- **An interrupted tool update leaves nothing behind.** Closing Syphra while a
  tool installed left files in its folder for good. Each start now deletes
  them, and puts the old copy of a tool back if the new one never took its
  place.
- **An error in Settings shows where it can be seen.** An error from a button
  low in a tab showed at the top, out of sight. The tab now scrolls up to it.
- **The window opens where it was after a Windows update.** Windows' update
  installer closed Syphra before it saved the window's size and place.
- **The logo looks as drawn again on Windows.** Since 1.2.0, the flower in the
  logo, at the top of the window and in About, came out dimmer than drawn, a
  grid showing between its stitches. It's as bright as before, and the files
  stay small.
- The status bar no longer says "Removed 1 downloads".

### Security

- **The proxy password goes only to its own proxy.** The system's keychain held
  the password alone, and Syphra used it with whatever proxy the settings held,
  so if they changed without Syphra, it could go to another one. It's now kept
  with its proxy's address and used only for that proxy.
- **Pictures go through the proxy too.** Thumbnails and channel pictures were
  loaded by the window straight from the sites, around the proxy. Syphra now
  fetches them itself, through the proxy, and only `https` ones; the window
  can't load pictures from the web any other way.
- **Releases are built from their tag alone.** A version's build uses no
  cache other runs wrote, and checks that every file names the same version
  and that each installer carries it. Version tags can't be moved or deleted
  once pushed, and CodeQL now looks over the code on every change.
- **A D-Bus message can't cut Syphra off on Linux.** Another program on the
  same computer could send one that stopped Syphra's notifications, single
  window and keyring until it restarted (RUSTSEC-2026-0724). zbus, the library
  behind them, is updated to 5.19.1, which fixes it.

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

[Unreleased]: https://github.com/Meow-011/Syphra/compare/v1.4.0...HEAD
[1.4.0]: https://github.com/Meow-011/Syphra/compare/v1.3.1...v1.4.0
[1.3.1]: https://github.com/Meow-011/Syphra/compare/v1.3.0...v1.3.1
[1.3.0]: https://github.com/Meow-011/Syphra/compare/v1.2.0...v1.3.0
[1.2.0]: https://github.com/Meow-011/Syphra/compare/v1.1.0...v1.2.0
[1.1.0]: https://github.com/Meow-011/Syphra/compare/v1.0.0...v1.1.0
[1.0.0]: https://github.com/Meow-011/Syphra/releases/tag/v1.0.0
