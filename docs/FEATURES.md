# Features in detail

> **[← Back to the README](../README.md)** ·
> [Features](FEATURES.md) · [Install](INSTALL.md) · [User guide](USER_GUIDE.md) · [Troubleshooting](TROUBLESHOOTING.md) ·
> [Architecture](ARCHITECTURE.md) · [Development](DEVELOPMENT.md) · [Security](../SECURITY.md)

Everything Syphra does, and why each part works the way it does. The
[README](../README.md) is the short version, and the [user guide](USER_GUIDE.md)
says where to click.

- [Adding links](#adding-links)
- [Before you download](#before-you-download)
- [Formats](#formats)
- [More options](#more-options)
- [Playlists](#playlists)
- [Live streams and premieres](#live-streams-and-premieres)
- [The queue](#the-queue)
- [Finished downloads and history](#finished-downloads-and-history)
- [Files and folders](#files-and-folders)
- [Tools](#tools)
- [Updates](#updates)
- [Cookies, proxy and bot checks](#cookies-proxy-and-bot-checks)
- [Fits into your desktop](#fits-into-your-desktop)
- [Look and accessibility](#look-and-accessibility)
- [What it doesn't do yet](#what-it-doesnt-do-yet)

## Adding links

- **Five ways in.** Type or paste into the link box, press **Paste**, press
  Ctrl+V anywhere in the window (⌘V on a Mac), drag a link in from the
  browser's address bar or straight off a page, or send it from the browser
  (below). There's no need to click the box first.
- **Several at once.** Paste or drop a list of links, and Syphra fetches them one
  after another and queues them in the format you choose. Links are picked out of
  whatever text you paste, so a list copied from a chat or a document works.
- **Download right away** (off by default, in Settings › General). A pasted or
  dropped video, or a list of links, goes straight to the queue in the format you
  used last. Syphra still stops and shows the details when it should ask you
  first: for a playlist, so you can choose its videos, for a video you've
  downloaded before or that's already waiting, for a live stream, and for a link
  it couldn't read. **Fetch** always shows the details first.
- **Copied links** (on by default). When you come back to Syphra with a link on
  the clipboard, a bar offers to use it. Nothing is fetched until you choose to,
  only links are read from the clipboard, and nothing is stored or logged.
- **From your browser.** The **Send to Syphra** add-on for Firefox puts a
  button on the toolbar that sends the page you're on, and **Send page to
  Syphra** and **Send link to Syphra** in the right-click menu. In Chrome, Edge
  and other browsers, a bookmarklet from Settings › General sends the page.
  The link goes into the link box, starting Syphra if it isn't running, and
  nothing is fetched or downloaded until you choose to, even with Download
  right away on: any web page can send Syphra a link, so Syphra never acts on
  one by itself. See [Sending links from your
  browser](USER_GUIDE.md#sending-links-from-your-browser).

## Before you download

Fetching runs in the background, so the window stays usable while it works.

- **The video.** The title, the thumbnail across the full width, the length, the
  resolutions on offer, the subtitle languages and the license. Creative Commons
  and other licenses that allow reuse are marked as such.
- **The channel.** Its picture, a verified badge, the @handle and the subscriber
  count. On YouTube the picture and badge come from the channel's own page,
  fetched one channel at a time and without cookies.
- **The numbers.** Views, likes, comments and the upload date. Dislikes too, on
  the sites that still show them. YouTube has hidden them since 2021, so Syphra
  says "Hidden" rather than showing a zero.
- **About this video.** The description, the chapters, the most replayed moments
  (YouTube), song details (track, artist, album, year, genre), categories, tags,
  subtitle languages, and every video and audio format the site offers.
- **What you'll get.** Before you press Download, a line spells out the file, for
  example `1920×1080 · 60 fps · H.264 4.0 Mbit/s · AAC 130 kbit/s stereo · MP4 file`.
  The resolution menu shows the estimated size of each choice.
- **Downloaded before?** If the link is already in your history or the queue, a
  line above the Download button says so ("You downloaded this video 3 days ago"),
  with **Show** to jump to it. You can still download it again.
- **Room on the drive.** "Saves to" shows the free space on the download drive.
  If the estimated size is more than what's left there, or on the drive Syphra
  works in, a warning appears above the Download button. If the folder can't be
  reached at all, for example because the drive was unplugged, the button says
  "Can't reach the download folder".
- **One request instead of two.** The details Syphra fetched are reused for the
  download itself (yt-dlp's `--load-info-json`). That halves the requests to the
  site, starts the download sooner, and makes YouTube's "confirm you're not a
  bot" check less likely.

## Formats

| Format | What you get | Good for |
|---|---|---|
| **MP4** | H.264 video with AAC audio, up to 1080p | Playing almost anywhere: phones, TVs, editors and older players |
| **Best quality** | The highest resolution available, up to 4K or 8K, usually AV1 or VP9, in an MKV file | Watching on a computer, or keeping the best copy there is |
| **Original audio** | The site's own audio track as M4A or Opus, not converted | Music and talks, with no quality lost |
| **MP3** | Audio converted to MP3 at the highest VBR quality | Players and car stereos that only take MP3 |

- **The resolution is the largest size you want.** When a video has nothing that
  small, the closest larger size is downloaded instead of failing.
- **The audio language, on dubbed videos.** A video with dubbed audio tracks
  (YouTube's videos in several languages) gets an **Audio** menu beside the
  resolution. **Original** keeps the video's own language. Pick another to get
  that dub instead. For video, the menu ends with **All** and the number of
  languages: every track in one file, with the language you prefer (or else the
  original) as the one players start with. The language you pick is
  remembered: later videos that have it come in it, and those that don't come
  in their original. A playlist's videos are downloaded
  in it wherever they have it too. The size and the line saying what you'll get
  follow the choice. With **Embed video info** on (the default), each track is
  labelled with its language, so players can name it.
- **Sizes are estimates** worked out from the site's own information.
- **The thumbnail can always be embedded.** Files that can't carry a cover image
  (WebM, Ogg, MPEG and others) are moved into MKV first, without re-encoding, so
  "Embed thumbnail" never quietly does nothing.

## More options

- **Trim to a time range.** Download only the part you need. By default the cut
  falls on the nearest keyframe, which is fast but can be a few seconds off. Tick
  "Cut at the exact second" to cut precisely; that re-encodes, so it takes
  longer. Available when downloading one video at a time.
- **One file per chapter.** For a video with chapters: one numbered file per
  chapter, in a folder named after the video. Not for playlists, and off while
  trimming, since a trimmed clip keeps its part of the video in one file.
- **Video codec (Best quality).** **Any** (the default) takes whichever codec
  yt-dlp ranks first. **AV1** makes the smallest files, but older devices can't
  play it. **VP9** sits between the two, and **H.264** plays almost anywhere
  (YouTube has it up to 1080p). The codec counts before the resolution: asking
  for H.264 gets the largest H.264 there is under your resolution, even when a
  larger AV1 exists. A video without the codec chosen comes in the next best
  one, and the line saying what you'll get names the codec you'll really get.
  Under the choice, Syphra lists the codecs the video has and the highest
  resolution of each.
- **Sponsored segments (YouTube).** Sponsor reads, self-promotion and reminders to
  subscribe, as marked by SponsorBlock's viewers. **Keep** them (the default),
  **Mark as chapters** so you can skip them, or **Remove** them. SponsorBlock is
  asked only when you choose Mark or Remove, and it's sent only the first four
  characters of a hash of the video's ID. See
  [what leaves the machine](../SECURITY.md#what-leaves-the-machine).
- **Subtitles.** Embed them in the languages you list (codes such as `en`, `ja`
  or `zh-Hans`, up to ten), fall back to automatic captions when there are no
  regular ones, and also save them as `.srt` files next to the video for players
  and editors that read subtitle files. The languages a video has are listed, so
  you can pick them with a click.
- **Video info and thumbnail.** Embed the title, channel, date, description and
  chapters, embed the thumbnail as cover art, and save the thumbnail as a `.jpg`
  next to the video. Files saved next to a video share its name, so they stay
  together when you move them.

## Playlists

- **Choose the videos you want.** Shift-click selects a range. Unavailable
  videos are marked and left out. The total length of your choice is shown, and
  the Download button says how many videos it will queue.
- **A folder named after the playlist** (on by default). Files are numbered in
  playlist order, like `01 - Sunset timelapse over the bay.mp4`.
- **Folder names are made safe.** Characters Windows doesn't allow are replaced,
  dots and spaces at the ends are trimmed, reserved names such as `CON` and `NUL`
  are avoided, and the name is kept to 60 characters. However a playlist is
  named, its folder can't end up outside the one you chose.

## Live streams and premieres

- **Record a stream that's live.** Its details say **Live now**, and the button
  says **Record**. The recording starts at once, beside the other downloads
  rather than waiting for a turn, and its row shows how long it has recorded
  and how big it is so far.
- **Record one that hasn't started.** A premiere or a scheduled stream says when
  it starts, and **Record when it starts** waits for it, looking again every
  minute or so, then records it.
- **Stop when you like.** **Stop** ends the recording and saves what it holds,
  as a normal file in the format you chose. A recording also ends by itself
  when the stream does. If a recording is cut off, by a dropped connection or
  the computer turning off, what it had is saved as it is, named for what it
  holds: most often a `.ts` file, which most players open.
- **The folder is tried first.** A recording is written to Syphra's own folder
  as it goes and moved into the download folder when it ends, maybe hours
  later. So before it starts, Syphra makes a file in the download folder and
  deletes it again: if that fails, **Record** waits for another folder. A note
  also says when the folder is on a removable or network drive, or when there's
  less than 4 GB free where the recording goes. Coming back to the window tries
  the folder again.
- **Whole streams only.** A recording can't be trimmed, and has no subtitles,
  chapters or SponsorBlock segments, since none exist for a stream yet. It
  can't pause either: a stream can't be picked up where it was.
- **Closing Syphra** stops recordings and saves them, while downloads pause as
  usual. **Pause all** leaves recordings going.
- **A stream that just ended** can't be saved until the site has its video
  ready, which can take a while. Syphra says so; open the link again later.
- Recording needs an `http://` proxy if you use a proxy, as clips do: FFmpeg
  does the recording and works only through those.

## The queue

- **In the order things will happen.** Running downloads first, then the waiting
  ones in the order they'll start ("Starts next", "2nd in line" and so on), then
  paused ones, then finished downloads, most recent first.
- **One to three at a time** (two by default). The rest wait their turn. More at
  once isn't always better: it makes YouTube more likely to ask you to prove
  you're not a bot.
- **Move to the top** with the arrow on a waiting download.
- **Pause and resume.** A paused download keeps what it already has and carries
  on from there.
- **Cancel.** For a download that's partly done, Syphra asks first, in the row
  itself rather than in a pop-up window.
- **Retry** a failed download, or choose **Retry failed** from the ⋯ menu to
  retry them all. The same menu pauses or resumes everything, clears finished
  downloads and opens the download folder.
- **Nothing lost when the folder can't take it.** If a finished download can't
  be moved into its folder (the drive is full, unplugged or read-only), Syphra
  keeps the file. **Save again** moves it once the folder is ready, without
  downloading it again, and **Show file** finds it, to copy it yourself.
- **Live progress.** Percent, speed and time left, with video and audio counted
  together as one download.
- **Speed limit** (optional). A cap in MB/s for each download, to leave room for
  other things on your connection.
- **Pieces fetched at once.** Many sites send a video as a stream of small pieces
  (HLS or DASH). Fetching 2, 4 or 8 at a time can make those downloads faster.
  Most YouTube videos come in one piece, so it seldom changes them.
- **Nothing lost when you close Syphra.** Running downloads are paused and keep
  what they've downloaded. They carry on the next time you open Syphra if
  "Resume unfinished downloads automatically" is on, and otherwise wait for you.
  Closing the window while downloads run asks you first.
- **Finish in the background** (optional). Closing the window while downloads run
  hides Syphra in the notification area (the menu bar on macOS, the system tray
  on Linux) instead of asking. Click the icon to bring the window back, or open
  its menu for **Show Syphra**, **Pause all** or **Resume all**, and
  **Quit Syphra**. Syphra quits by itself once the queue is done. On Linux this
  needs the AppIndicator library; without it, Syphra asks before closing as
  usual.

## Finished downloads and history

- **Grouped by day**: Today, Yesterday and Earlier.
- **Each row says what you got**, such as `MP4 · 1080p · 34.8 MB`. The file name
  appears only when it differs from the title because the name was taken. Point
  at the format to see the full path and any files saved with it.
- **Search** by title or link, and filter by All, Active, Completed or Failed.
- **Open** the file or **Show in folder**. If the file has been moved or deleted
  since, the row says so.
- **Drag** a finished download out of the queue into a folder, the desktop or
  another app to copy the file there. The original stays where it is.
- **Download with other options…** (right-click) brings the link back to the left
  column with the options it was downloaded with, so you can change the format
  and download it again.
- **Remove** a download from the list, or **Clear finished**. Downloaded files are
  never deleted. Removed something by mistake? **Undo** in the status bar, or
  Ctrl+Z, puts it back within 8 seconds.

## Files and folders

- **File names**: "Title [ID]" (the default, which keeps names unique), "Title",
  or "Channel - Title".
- **A name that's taken gets a number**, as in `Sunset timelapse (1).mp4`. An
  existing file is never overwritten.
- **Nothing is saved hidden.** macOS and Linux hide a name that starts with a
  dot, and a title can start with one (a stream at an address ending in
  `/.m3u8` is called `.m3u8`), so such a dot is left out of the saved name.
- **Working files stay out of your folder.** yt-dlp writes only to a working
  folder of its own for each download, inside Syphra's data folder. Once the
  download is complete, Syphra moves the finished files into your download
  folder. Finished and cancelled downloads leave nothing behind, and a paused one
  keeps its working folder so it can carry on. If Syphra was closed unexpectedly,
  working folders nobody uses are removed the next time it starts.
- **Nothing left running.** All the yt-dlp and FFmpeg processes of a download run
  as one group (a Job Object on Windows, a process group on macOS and Linux), so
  cancelling, or closing Syphra, ends every one of them.
- **No endless waiting.** When FFmpeg does the downloading itself, as it does for
  a time range, and the server stops answering for 30 seconds, the download ends
  with an error you can read instead of hanging forever.

## Tools

Syphra runs three free tools:

| Tool | What it's for |
|---|---|
| **yt-dlp** | Reads the site and downloads the video and audio |
| **FFmpeg** | Merges video with audio, converts audio, trims, and embeds subtitles, chapters and cover art |
| **Deno** | Runs the JavaScript yt-dlp needs for YouTube. Without it, some YouTube videos fail or come only in low quality |

- **Installed for you** from official GitHub releases over HTTPS: yt-dlp's,
  Deno's, and for FFmpeg the builds yt-dlp makes (yt-dlp/FFmpeg-Builds), or on
  macOS, where those don't exist, Jellyfin's (jellyfin-ffmpeg). Each file's
  SHA-256 is checked against the digest GitHub publishes while it downloads, and
  yt-dlp is checked once more against its own `SHA2-256SUMS` list.
- **All or nothing.** A new version goes into place as a whole folder. If
  anything fails halfway, the old one is put back. Tools are never updated while
  a download is using them.
- **Copies Syphra installed come first**, then copies found on your system.
- **Updates** are checked when Syphra starts (you can turn that off) and whenever
  you press **Check for updates** in Settings › Tools.
- **The hearts.** Six pixel hearts in the top corner show the state of the
  tools: full when everything is ready, half when something needs attention, such
  as an old yt-dlp, and empty when a tool is missing, with a line saying which.
  While Syphra checks or installs, they pulse in a wave. Point at them and they
  ripple.

## Updates

- **A new Syphra.** When Syphra starts, it asks GitHub for its newest published
  release. If that's newer than yours, the status bar says so, for example
  "Syphra 2.0.0 is available", with **Update**. The × beside it hides the notice
  until Syphra starts again. Settings › About shows the same, with
  **What's new**, which opens the release notes in your browser, and
  **Check again**.
- **Update installs it for you.** Syphra downloads the new version made for the
  way you installed it (the `.exe` or `.msi` installer on Windows, the app on
  macOS, the AppImage, `.deb` or `.rpm` on Linux), checks its signature, installs
  it and opens the new version. On Windows the installer shows its progress for a
  moment; a `.deb` or `.rpm` asks for your password, as installing any package
  does. You can cancel while it downloads. Your settings, history and tools are
  kept.
- **Signed by Syphra.** Every update file is signed with Syphra's own key, and
  the app has the matching public key built in. A file that doesn't match, or
  that was signed for a different version, is never installed, so nobody can
  slip in a changed file or an older release.
- **Nothing installs by itself.** Syphra updates only when you choose
  **Update**. If downloads are running, it asks first: they pause, keeping what
  they've downloaded, and continue once the new version is open if "Resume
  unfinished downloads automatically" is on, or wait for you. A live recording
  is stopped and saved.
- **Builds from source** don't update themselves. Their notice says **Get it**
  and opens the release page instead.
- **Only real releases count.** Drafts and test builds are never announced.
- **The tools** are checked at the same time: see [Tools](#tools).
- **Turning it off.** Uncheck **Check for new versions of Syphra and its tools**
  in Settings › General. Syphra then asks GitHub only when you press a button to
  check.

## Cookies, proxy and bot checks

- **Cookies only when needed.** Some videos need you to be signed in:
  age-restricted ones, members-only ones, and sometimes YouTube when it wants to
  confirm you're not a bot. Choose **Don't use cookies** (the default),
  **Only when needed** (tries without cookies first, and uses them only when the
  site asks you to sign in), or **Always**.
- **From a browser or a file.** Firefox, Chrome, Edge, Brave, Chromium, Opera,
  Vivaldi, Safari or Naver Whale, with an optional profile, or a Netscape-format
  `cookies.txt` exported with a browser extension. A cookies.txt file is copied
  for each download and the copy is deleted afterwards; your own file isn't
  changed. On Windows, recent Chromium browsers encrypt cookies in a way yt-dlp
  can't read, so Firefox or a cookies.txt file works best.
- **Never kept, never logged.** Syphra doesn't store a copy of your cookies or
  write them to its logs.
- **Proxy.** http, https, socks4 or socks5, used for yt-dlp, the pictures in
  the window and tool downloads. A password written into the address
  (`http://name:password@host:port`) is kept in the system's keychain (Windows
  Credential Manager, the macOS Keychain or the Secret Service on Linux), not in
  Syphra's settings, and Settings shows where it is, with **Forget the
  password**. Changing the address forgets it. Nothing goes around the proxy,
  not even the thumbnails and channel pictures, which Syphra fetches for the
  window. FFmpeg, which yt-dlp hands some downloads to, can only use an
  http:// proxy, so with any other kind, streams go through yt-dlp's own
  downloader, and clips (a time range, which only FFmpeg cuts) and live
  recordings (which only FFmpeg makes) wait for an http:// proxy.
- **Bot checks.** When YouTube, or another site, asks you to confirm you're not a
  bot, or says it's had too many requests from your connection, Syphra waits and
  tries again by itself up to three times, after 5, 10 and 20 seconds (not when
  YouTube has limited the session for up to an hour, which seconds can't fix). A
  countdown shows when, with **Try now** and **Cancel**. If it still doesn't
  work, the message explains why it happens and what helps: a little time,
  cookies from a browser where you're signed in, or fresh cookies if yours were
  already sent.
- **Errors that point at the fix.** A failed download says what happened in plain
  words. When signing in would help, it offers **Cookie settings**; for a
  country or proxy problem, **Network settings**; and when a tool looks like the
  cause, **Tools**. yt-dlp's own message is a click away, and can be copied.

## Fits into your desktop

- **Taskbar progress** on the app's button, and **one notification** when the
  whole queue is done, sent only while Syphra isn't the active window (you can
  turn it off).
- **Keeps the computer awake** while downloads run, in each system's standard
  way: a power request on Windows (listed by `powercfg /requests`),
  `caffeinate -i` on macOS and `systemd-inhibit` on Linux. The screen can still
  turn off, and it ends by itself when the downloads stop or Syphra closes. You
  can turn it off.
- **Remembers the window**: its size, position and whether it was maximized. The
  first time, it opens wide enough for both columns, within your screen.
- **One window at a time.** Opening Syphra again brings back the window that's
  already open, since two would compete for the same queue and working folders.
- **Zoom** with Ctrl+= and Ctrl+-, back to 100% with Ctrl+0, with Ctrl and the
  mouse wheel, or in Settings › General. Syphra remembers it.
- **Right-click menus where they help.** On a download: Open, Show in folder,
  Copy link, Open web page, Move to top, Download again, Download with other
  options… and more, also from the keyboard with Shift+F10. Elsewhere the
  browser's own menu is gone, except in text fields and on selected text, which
  you can copy.
- **Report a problem** in Settings › Help opens GitHub's bug report form in your
  browser, with the versions of Syphra and yt-dlp and the system ("Windows 11
  24H2 (build 26100), x86_64") filled in. Nothing about your downloads goes in.

## Look and accessibility

- A flat black and red theme, with no glow, shadows or gradients. The interface
  is in English.
- From 1200 pixels wide, the window splits into two columns, links on the left and
  the queue on the right, each scrolling on its own, up to 1920 pixels wide. The
  download bar, with the folder, a short summary of the format and the Download
  button, stays at the bottom of the left column.
- Sections sit on the page, divided by thin lines, rather than in boxes.
- IBM Plex Sans Thai is built in, so titles in Thai look right as well as those
  in Latin script.
- Buttons and labels aren't selected like web page text, but paths, errors,
  descriptions and the help pages can be selected and copied.
- Screen readers announce when a download finishes or fails, and the queue can be
  used entirely from the keyboard.

## What it doesn't do yet

- **DRM.** Protected videos can't be downloaded, and Syphra doesn't try to get
  around protection. That won't change.
- **Signed installers.** The installers aren't code-signed yet, so Windows and
  macOS warn the first time one is opened. [Install](INSTALL.md#before-you-open-it)
  says what to do. Updates of Syphra itself are signed and checked, though: see
  [Updates](#updates).
- **A paused download's size after a restart.** It isn't shown again until the
  download carries on.
