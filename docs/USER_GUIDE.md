# User guide

> **[← Back to the README](../README.md)** ·
> [Features](FEATURES.md) · [Install](INSTALL.md) · [User guide](USER_GUIDE.md) · [Troubleshooting](TROUBLESHOOTING.md) ·
> [Architecture](ARCHITECTURE.md) · [Development](DEVELOPMENT.md) · [Security](../SECURITY.md)

How to use Syphra, step by step. If the tools aren't installed yet, start with
[the first run](INSTALL.md#the-first-run). Shortcuts are written with Ctrl; on a
Mac, use ⌘ instead.

- [1. Add a link](#1-add-a-link)
- [2. Choose what you'll get](#2-choose-what-youll-get)
- [3. Download](#3-download)
- [Sending links from your browser](#sending-links-from-your-browser)
- [Playlists](#playlists)
- [Live streams and premieres](#live-streams-and-premieres)
- [Following the queue](#following-the-queue)
- [Finished downloads](#finished-downloads)
- [When a download fails](#when-a-download-fails)
- [Closing Syphra](#closing-syphra)
- [Updating Syphra](#updating-syphra)
- [Settings](#settings)
- [Keyboard and mouse](#keyboard-and-mouse)

## 1. Add a link

Copy the link of a video or playlist page, then do any one of these:

- Press **Ctrl+V** anywhere in the window. You don't have to click the link box
  first.
- Press **Paste** in the link box.
- Drag the link from your browser's address bar, or straight off a page, onto
  the window.
- Type or paste it into the link box and press **Enter** or **Fetch**.

Syphra fetches the details. They appear in the left column: the thumbnail, the
title, the channel and the numbers, then the formats and, further down,
**About this video**.

**Several links at once.** Paste or drop a list of links. Syphra lists them,
fetches them one after another, and queues them in the format you choose.

**A link you copied.** When you come back to Syphra with a link on the
clipboard, a bar asks whether to use it. Nothing is fetched until you choose to.
This can be turned off in Settings › General.

**From your browser.** The Firefox add-on or the bookmarklet sends the page
you're on to the link box, with no copying. See
[Sending links from your browser](#sending-links-from-your-browser).

**Skip the details.** With **Download right away** chosen in Settings › General,
a pasted or dropped video goes straight to the queue in the format you used
last. Playlists, videos you've downloaded before, live streams and links that
can't be read still stop and show their details.

## 2. Choose what you'll get

<p align="center">
  <img src="../img/for-readme/options.png" alt="The format buttons, the resolution menu, the line saying what the file will contain, and the extra options" width="100%" />
</p>

1. **Pick a format**: **MP4** (plays almost anywhere), **Best quality** (the
   highest resolution, in MKV), **Original audio** or **MP3**. The
   [formats table](FEATURES.md#formats) explains the difference.
2. **Pick a resolution** for video. It's the largest size you want, and each
   choice shows its estimated size. The line under it says exactly what the file
   will contain: resolution, frame rate, codecs, bitrates and file type. On a
   video dubbed into other languages, the **Audio** menu beside it picks the
   language: the original, another one, or all of them in one file.
3. **Open More options** if you need them. The summary next to the title says
   what's turned on, or what needs fixing before you can download.
   - **Trim to a time range**: enter a start and an end. Tick
     **Cut at the exact second** for a precise cut (slower).
   - **One file per chapter**: for videos with chapters.
   - **Video codec** (Best quality): Any, AV1, VP9 or H.264. Choose H.264 for a
     player that can't handle the others.
   - **Embed subtitles**: list language codes such as `en, th`, or click the
     languages the video has. Languages marked with `*` are automatic captions.
   - **Sponsored segments** (YouTube): Keep, Mark as chapters or Remove.
   - **Embed video info**, **Embed thumbnail** and
     **Save the thumbnail as an image file**.

Your choices are remembered for next time.

## 3. Download

The download bar at the bottom of the left column shows where the file will be
saved and a short summary of the format, such as `MP4 · 1080p · ~296 MB`.

1. To save somewhere else, press **Change…** next to the folder.
2. Press **Download**, or Ctrl+Enter.

The download joins the queue on the right, and the file is moved into your
download folder once it's complete. The first time, Syphra asks you to confirm
that you'll download only what you have the right to.

## Sending links from your browser

Instead of copying a link, send the page you're on, or a link on it, straight
to Syphra's link box. Syphra starts if it isn't running. Nothing is fetched or
downloaded until you press **Fetch**, even with **Download right away** on: any
web page could send Syphra a link, so Syphra never acts on one by itself.

**Firefox.** Install
[Send to Syphra](https://addons.mozilla.org/firefox/addon/send-to-syphra/) from
Firefox Add-ons. Its button on the toolbar sends the page you're on, and it
adds **Send page to Syphra** and **Send link to Syphra** to the menu when you
right-click a page or a link. On a page with a video player from another site,
right-click inside the player to send that video's page.

**Chrome, Edge and other browsers.** Use the bookmarklet. In Settings ›
General, under **From your browser**, press **Copy** next to it. Then make a
new bookmark (Ctrl+Shift+B shows the bookmarks bar), paste the copied text in
as its address (URL), and name it Send to Syphra. Click it on a video's page
to send that page. It works in Firefox too.

The first time, the browser asks whether to open Syphra. For the add-on,
Firefox asks whether it may open the link with Syphra, and you can always
allow it. For the bookmarklet, browsers ask for each site, and can remember
your answer for that site.

Both need Syphra 1.4.0 or later, which registers itself for these links when
it's installed. If nothing happens when you send one, install the latest
Syphra again.

## Playlists

Fetching a playlist link lists its videos instead.

1. Untick the videos you don't want, or use **Select all** and **Select none**.
   Shift-click selects a range.
2. Leave **Save in a folder named after the playlist** ticked to keep them
   together, numbered in playlist order.
3. Choose the format below the list and press **Download N videos**.

Unavailable videos are grayed out and can't be selected.

## Live streams and premieres

A link to a stream that's live says **Live now**, and one to a premiere or a
scheduled stream says when it starts.

1. Choose the format as for any video. Trimming, subtitles and SponsorBlock
   aren't offered for a recording.
2. Press **Record**, or **Record when it starts**. The recording starts at once
   in the queue, beside the other downloads. One that hasn't started waits in
   its row until it does.
3. Press **Stop** in its row to end the recording, or let it run until the
   stream ends. Either way, what was recorded is saved in your download folder.

A recording can't pause. Closing Syphra stops it and saves it.

A recording is moved into your download folder only when it ends, so Syphra tries
the folder first. If a file can't be made there, **Record** waits for you to
choose another folder, and a note says when the folder is on a removable or
network drive, or when space is low. Syphra tries again when you come back to
its window, so you can plug the drive in and carry on.

## Following the queue

The queue on the right lists running downloads first, then waiting ones in the
order they'll start, then paused ones, then finished downloads grouped by day.

| In a row | What it does |
|---|---|
| **Pause**, **Resume** | Pause a download, or carry on from where it stopped |
| **Stop** | End a live recording and save it |
| **Move to top** (the up arrow) | Move a waiting download to the top, so it starts next |
| **Cancel** (×) | Cancel a download. If that deletes what's downloaded so far, the row asks you to confirm |
| **Retry** | Try a failed download again |
| **Save again**, **Show file** | For a download that couldn't be moved into its folder (the drive was full or unplugged): move it there now, or show where Syphra keeps it. Nothing is downloaded again. Cancelling keeps the file too: only removing the download from the list deletes it |
| **Open**, **Show in folder** (the folder) | Open the finished file, or show it in its folder |
| **Remove** (the trash can) | Remove the download from the list. The file itself is kept |

Above the list:

- The tabs show **All**, **Active**, **Completed** or **Failed** downloads, with
  a count for each.
- **Search titles or links** finds any download in the queue and history (Ctrl+F).
- The **⋯** menu has **Pause all**, **Resume all**, **Retry failed**,
  **Clear finished** and **Open download folder**.

The status bar at the bottom shows how many downloads are running, their total
speed, how many are waiting or paused, and the versions of Syphra and yt-dlp.

## Finished downloads

- **Open** a file with Enter or a double-click, or **show it in its folder**.
- **Drag** a finished download into a folder, the desktop or another app to copy
  the file there.
- **Right-click** for everything else: Copy link, Open web page, Download again,
  **Download with other options…** (brings the link back with the options it was
  downloaded with, to change them and download again) and Remove from list.
- **Removed one by mistake?** Press **Undo** in the status bar, or Ctrl+Z, within
  8 seconds.

Removing downloads from the list, one at a time or with **Clear finished**,
never deletes the files.

## When a download fails

A failed row says what went wrong in a few words. Press **Details** for the
explanation, what to try, and yt-dlp's own message, which you can select and
copy.

Next to it there's often a button that leads to the fix:

- **Cookie settings**, when signing in would help, as for age-restricted and
  members-only videos, or YouTube's bot checks.
- **Network settings**, for a video blocked in your country or a proxy problem.
- **Tools**, when yt-dlp or FFmpeg looks like the cause.

When a site asks Syphra to prove it's not a bot while fetching details, Syphra
waits and tries again by itself up to three times. Press **Try now** to skip the
wait, or **Cancel** to stop. [Troubleshooting](TROUBLESHOOTING.md) has the
longer list.

## Closing Syphra

- **Nothing is lost.** Closing Syphra pauses running downloads and keeps what
  they've downloaded. They carry on the next time you open Syphra if
  **Resume unfinished downloads automatically** is on, and otherwise wait for
  you to press Resume. Live recordings stop and are saved.
- **While downloads run**, closing the window asks first.
- **To let them finish**, turn on **Finish downloads in the background** in
  Settings › General. Closing the window then hides Syphra in the notification
  area (the menu bar on macOS, the system tray on Linux). Click its icon to bring
  the window back, or use its menu to pause, resume or quit. Syphra quits by
  itself when the queue is done.

## Updating Syphra

When a new version is out, the status bar says so, for example "Syphra 2.0.0 is
available". Choose **Update**: Syphra downloads the new version, checks its
signature and installs it, then opens again. While it downloads you can press
**Cancel**. If downloads are running, Syphra asks first, since they pause while
it updates and a recording is stopped and saved. The downloads continue once the
new version is open if **Resume unfinished downloads automatically** is on;
otherwise resume them yourself. On Windows the installer
shows its progress for a moment, and on Linux a `.deb` or `.rpm` asks for your
password. If you built Syphra yourself, the notice says **Get it** and opens the
release page instead.

## Settings

Open Settings with the button in the top right corner, or Ctrl+, (comma).

<p align="center">
  <img src="../img/for-readme/settings.png" alt="Settings open on the General tab: the download folder, file names, what happens when you paste a link, and simultaneous downloads" width="100%" />
</p>

### General

| Setting | What it does | Default |
|---|---|---|
| **Download folder** | Where finished files are saved | Your Downloads folder |
| **File names** | "Title [ID]", "Title" or "Channel - Title" | Title [ID] |
| **When you paste or drop a link** | Show details first, or Download right away | Show details first |
| **From your browser** | The Firefox add-on's page, and the bookmarklet to copy for other browsers. See [Sending links from your browser](#sending-links-from-your-browser) | |
| **Simultaneous downloads** | 1, 2 or 3 at a time. Too many at once can bring on YouTube's bot checks | 2 |
| **Pieces fetched at once** | 1, 2, 4 or 8 pieces of a streamed video at a time | 1 |
| **Limit the speed of each download** | A cap in MB/s for each download | Off |
| **Keep the computer awake** | Stops the computer from sleeping while downloads run. The screen can still turn off | On |
| **Finish downloads in the background** | Closing the window hides Syphra until the queue is done, instead of asking | Off |
| **Notify me when the queue is done** | One notification at the end, only while Syphra isn't the active window | On |
| **Suggest copied links** | Offers a copied link when you come back to Syphra | On |
| **Resume unfinished downloads automatically** | Carries on paused downloads when Syphra starts | Off |
| **Check for new versions of Syphra and its tools** | Asks GitHub when Syphra starts, and tells you when a newer Syphra, yt-dlp, FFmpeg or Deno is out. Nothing installs by itself: a new Syphra installs when you choose **Update** | On |
| **Zoom** | The size of everything in the window | 100% |

### Tools

Each tool shows its version and where it was found, with **Install** or
**Update** when that's possible. **Check for updates** asks GitHub for new
versions, and **Check again** looks for the tools once more. Tools can be
updated only while no download is running, so pause downloads first if you need
to.

### Network & cookies

- **Browser cookies.** **Don't use cookies**, **Only when needed** or
  **Always**, taken **From a browser** (choose the browser, and a profile if you
  use more than one) or **From a cookies.txt file**. On Windows, Firefox or a
  cookies.txt file works best. Use cookies only with your own accounts and
  content.
- **Proxy.** An http, https, socks4 or socks5 address, used for downloads, the
  pictures in the window and installing tools. Leave it empty if you don't use
  one. If it needs a password, write it in once, as in
  `http://name:password@host:port`: Syphra moves the password to your system's
  keychain and shows the address without it, with
  **Forget the password** beside it. On macOS, the Keychain may ask once after an
  update whether Syphra may use it: choose **Always Allow**. Clips (a time range)
  and live recordings need an http:// proxy: FFmpeg, which cuts clips and
  records streams, can't use the other kinds, and Syphra won't let it connect
  around the proxy.

### Help, Legal & privacy, About

- **Help** has the short version of this guide, the formats, every shortcut, and
  troubleshooting, with buttons that open the logs folder and **Report a
  problem**. That one opens GitHub's form in your browser with the versions of
  Syphra and yt-dlp and your system filled in.
- **Legal & privacy** has the terms of use, a note on copyright, the privacy
  policy, Syphra's own license (the GNU GPL, in full), and the licenses of the
  software Syphra uses, with the full license of every library built into it.
- **About** shows the version and whether a newer one is out, with **Update**
  and **What's new**, the copyright and license, where the name comes from, links
  to the developer's GitHub, the source code and the Sponsors page, and the
  folders where Syphra keeps its data and logs.

## Keyboard and mouse

| Keys | What they do |
|---|---|
| **Ctrl+V** | Paste links, from anywhere in the window |
| **Ctrl+L** | Go to the link box |
| **Enter** | Fetch the link in the link box |
| **Ctrl+Enter** | Download, with the format you chose |
| **Ctrl+F** | Search the queue and history |
| **Ctrl+,** | Open Settings |
| **Ctrl+Z** | Put back what you just removed from the list |
| **Ctrl+=**, **Ctrl+-**, **Ctrl+0** | Zoom in, zoom out, back to 100%. The mouse wheel with Ctrl held zooms too |
| **Esc** | Close a dialog, menu or list, or clear the search |
| **Shift+click** | Select a range of videos in a playlist |
| **Arrow keys** | Move between formats, resolutions and menu items |
| **Drag and drop** | Drop links from your browser anywhere on the window |

In the queue:

| Keys | What they do |
|---|---|
| **↑**, **↓** | Move between downloads (Tab reaches the list) |
| **Space** | Pause or resume |
| **Enter**, or double-click | Open a finished download |
| **Drag** | Take a finished download's file into a folder, the desktop or another app |
| **Delete** | Remove from the list, or cancel a download that's still going (it asks first) |
| **Right-click**, **Shift+F10** | Everything else: show in folder, copy the link, open the web page, move to top… |
