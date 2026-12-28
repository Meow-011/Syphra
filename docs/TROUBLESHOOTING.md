# Troubleshooting

> **[← Back to the README](../README.md)** ·
> [Features](FEATURES.md) · [Install](INSTALL.md) · [User guide](USER_GUIDE.md) · [Troubleshooting](TROUBLESHOOTING.md) ·
> [Architecture](ARCHITECTURE.md) · [Development](DEVELOPMENT.md) · [Security](../SECURITY.md)

Symptoms, what causes them, and what to do. Messages in quotes are the ones
Syphra shows. Press **Details** on a failed download to see the explanation and
yt-dlp's own message.

- [Bot checks and too many requests](#bot-checks-and-too-many-requests)
- [Signing in and cookies](#signing-in-and-cookies)
- [Links and videos](#links-and-videos)
- [Downloads](#downloads)
- [Files and folders](#files-and-folders)
- [Tools](#tools)
- [The app itself](#the-app-itself)
- [Asking for help](#asking-for-help)

## Bot checks and too many requests

| Symptom | Cause | What to do |
|---|---|---|
| **"YouTube wants to confirm you're not a bot"** | YouTube asks this now and then when a lot of requests come from one connection, or from an address many people share, such as a VPN. Nothing is wrong with the link | Syphra tries again by itself up to three times. If it still fails, give it a few minutes; it usually passes. For good, turn on cookies from a browser where you're signed in (**Only when needed** in Settings › Network & cookies): signed-in visits are rarely stopped |
| **"YouTube is getting too many requests from this connection"** (HTTP 429) | The site limits how many requests one connection can make, and this one has reached the limit for now | Wait a while before trying again. Fewer simultaneous downloads (Settings › General) and a short break between large batches help |
| **The same message, after "This content isn't available, try again later"** | YouTube has limited this session, for up to an hour. It isn't the video: it hasn't been removed | Wait, up to an hour. Syphra doesn't try again by itself here, since a few seconds can't help. Then download fewer videos at once |
| **The bot check comes back with cookies turned on** | The cookies were sent and still weren't accepted, so they're probably out of date | Sign in to the site again in that browser, or export a fresh `cookies.txt` |
| **Bot checks keep coming back day after day** | The connection or address is under suspicion | Use cookies, keep simultaneous downloads at 1 or 2, and avoid fetching hundreds of links in one go |

## Signing in and cookies

| Symptom | Cause | What to do |
|---|---|---|
| **"This video is age-restricted and needs a signed-in account"**, **"You need to sign in first"** | The site shows it only to signed-in viewers | Turn on browser cookies in Settings › Network & cookies, from a browser where you're signed in |
| **"This video is for channel members only"** | It needs a member's account | Use cookies from a browser signed in to an account that is a member |
| **"Couldn't read the browser's cookies"** | On Windows, recent Chrome, Edge and other Chromium browsers encrypt cookies in a way yt-dlp can't read, and some browsers lock them while they're open | Close the browser and try again. If that doesn't help, switch to **Firefox**, or export a `cookies.txt` file with a browser extension and choose **From a cookies.txt file** |
| **"Couldn't connect through the proxy"** | The proxy address is wrong, or the proxy is down | Check the address in Settings › Network & cookies, or clear it if you don't use a proxy |
| **"Clips need an http:// proxy"** | Clips are cut by FFmpeg, which can only use an http:// proxy. Through a SOCKS or https:// proxy it would connect to the site directly, so Syphra doesn't let it | Download the whole video, or use an http:// proxy in Settings › Network & cookies |
| **"This video isn't available in your country"** | The uploader has limited where the video can be watched | Nothing in Syphra can change that. If you normally reach the site through a proxy, check it in Network & cookies |

## Links and videos

| Symptom | Cause | What to do |
|---|---|---|
| **"That link isn't valid"** | Only part of the link was pasted, or it isn't a web link | Copy the whole link again. It must start with `http://` or `https://` |
| **"This link isn't supported"** | yt-dlp doesn't recognize the page, or doesn't know the site yet | Use the link of the video page itself rather than a search or home page. Updating yt-dlp in Settings › Tools may add support |
| **"This video isn't available"** | It was removed or made private, or the link is wrong | Check the link in your browser |
| **"This stream or premiere hasn't started yet"** | It was added in a list of links, or downloaded again, before it started | Open its link on its own and press **Record when it starts** |
| **"The stream just ended. Its video will be ready soon"** | The site is still making the video of a stream that ended | Open the link again in a while |
| **"Recording needs an http:// proxy"** | FFmpeg does the recording, and works only through `http://` proxies | Switch to an `http://` proxy in Settings › Network & cookies, or remove the proxy |
| **A recording was saved as a `.ts` file** | It was cut off before it could be finished: the connection dropped, or Syphra was closed in a way it couldn't wait for | The file holds what was recorded. VLC and most other players open it |
| **Some videos in a playlist are grayed out** | They're private, removed or blocked | They can't be selected. The rest of the playlist downloads normally |

## Downloads

| Symptom | Cause | What to do |
|---|---|---|
| **Downloads that used to work now fail** | Sites change often, and yt-dlp has to keep up | Update yt-dlp in Settings › Tools. That fixes most of these |
| **YouTube errors, or only low quality** | Deno is missing. yt-dlp needs it for YouTube | Install Deno in Settings › Tools |
| **"FFmpeg wasn't found"**, or video and audio aren't merged | FFmpeg is missing | Install it in Settings › Tools |
| **"The server refused the download (403)"** | The site turned down the request, often because a link expired | Press **Retry**. If it keeps failing, update yt-dlp |
| **"No file in the chosen format"** | The site doesn't offer that format or resolution for this video | Choose another format or resolution |
| **"Couldn't connect to the network"** | The connection dropped | Check your internet connection and press **Retry** |
| **"Timed out"** | The server stopped answering. When FFmpeg downloads a time range, Syphra gives up after 30 seconds of silence instead of waiting forever | Press **Retry** |
| **A download stays "Queued"** | All the download slots are busy | It starts when one is free. **Move to top** makes it next, and Settings › General allows up to three at once |
| **A trimmed clip starts a few seconds early or late** | By default, the cut falls on the nearest keyframe | Tick **Cut at the exact second** under Trim (slower, because it re-encodes) |
| **The file is MKV, not the format I expected** | You chose **Best quality**, or the thumbnail was embedded in a file type that can't carry one, so it was moved into MKV without re-encoding | Choose **MP4** for a file that plays everywhere |
| **"Some options aren't valid"** | A time range, resolution, language code or proxy address isn't valid | Check the field the message points at. Language codes look like `en`, `ja` or `zh-Hans`, separated by commas |

## Files and folders

| Symptom | Cause | What to do |
|---|---|---|
| **"Not enough disk space"**, or a warning above the Download button | The download drive, or the drive holding Syphra's data folder, is nearly full. Downloads are put together in the data folder first | Free up some space, or choose another download folder |
| **"Can't reach the download folder"** | The folder was deleted, or its drive was unplugged | Plug the drive back in, or press **Change…** to choose another folder |
| **"Couldn't read or write a file"** | The folder doesn't exist, or you aren't allowed to save there | Choose a folder in your own user folder |
| **A file is named `… (1).mp4`** | A file with that name was already there | That's on purpose: Syphra never overwrites a file. "Title [ID]" names (Settings › General) make clashes rare |
| **"The file was moved or deleted"** on a finished download | The file was moved or deleted outside Syphra | Use **Download again**, or remove the row |
| **"Couldn't save the download history"** | Syphra's database has a problem | Restart Syphra. If the database is damaged, Syphra keeps the old file as `syphra.db.broken-*` and starts a new one |
| **The status bar says "Couldn't open the download history"** | Another program is holding `syphra.db`, such as a backup or a database browser, or Syphra can't write to its data folder. The file is left as it is | Close the other program, then open Syphra again. Until then downloads work, but the list and changes to settings aren't kept after Syphra closes. Hover over the message for the reason |
| **The status bar says "The download history is from a newer Syphra"** | You went back to an older version, and the history was made by a newer one | Install the newer version again: the history is still there. Until then, the list and changes to settings aren't kept |

## Tools

| Symptom | Cause | What to do |
|---|---|---|
| **"Can't download yet"** with a list of missing tools | yt-dlp or FFmpeg isn't installed yet | Press the **Install** button on the notice, or use Settings › Tools |
| **"yt-dlp … is too old"** | Many YouTube videos won't download with an old yt-dlp | Press **Update yt-dlp** |
| **"The tool is in use"** | Tools can't be updated while a download uses them | Pause the running downloads or let them finish, then update |
| **"The downloaded file failed the SHA-256 check"** | The file that arrived isn't the one GitHub published | Syphra didn't install it. Try again later |
| **"No build for this system"** | The project publishes no ready-made build for your kind of computer | Install the tool with your system's package manager (on macOS, Homebrew), then press **Check again** |
| **Installing tools fails on a network that needs a proxy** | Tool downloads go through the proxy too | Set the proxy in Settings › Network & cookies, then try again |

## The app itself

| Symptom | Cause | What to do |
|---|---|---|
| **Windows says "Windows protected your PC", or macOS won't open Syphra** | The installers aren't code-signed yet | See [Before you open it](INSTALL.md#before-you-open-it) |
| **On Linux, Syphra doesn't open, and a terminal shows "``version `GLIBC_2.39' not found``"** | Syphra 1.0 and 1.1 were built for glibc 2.39, from Ubuntu 24.04 on, by mistake | Install a later version: they need glibc 2.35 or newer, from Ubuntu 22.04 and Debian 12 on |
| **"Couldn't update Syphra"** | The update couldn't be downloaded, or it didn't pass the signature check, so it wasn't installed | Press **Try again**. If it keeps failing, choose **Get it** and run the new installer from the release page over the old version |
| **The notice says Get it, not Update** | This copy was built from source, or the release has no update file for the way it was installed | Download the new installer from the release page and run it over the old version |
| **On Linux, Update asks for a password** | Installing a `.deb` or `.rpm` changes system files, which needs an administrator | Enter your password. If no prompt appears, install the package from the release page with your package manager |
| **On Linux, closing the window asks instead of finishing in the background** | The AppIndicator library isn't installed, so there's no tray icon to wait in | Install `libayatana-appindicator3` (Debian, Ubuntu) or your distribution's equivalent |
| **No notification when the queue is done** | Syphra notifies only while it isn't the active window, and only once per batch | Check **Notify me when the queue is done** in Settings › General, and that the system allows Syphra's notifications |
| **The computer still goes to sleep** | **Keep the computer awake** is off, or no download is running | Turn it on in Settings › General. On Windows, `powercfg /requests` lists Syphra while downloads run |
| **The window opens too small, or off screen** | It remembers where it was last | Delete `window-state.json` (see [where Syphra keeps its files](INSTALL.md#where-syphra-keeps-its-files)) |
| **Opening Syphra again doesn't open a second window** | One window at a time, on purpose: two would compete for the same queue | Use the window that comes forward |
| **Everything looks too small or too big** | The zoom changed | Press Ctrl+0 for 100% |

## Asking for help

When something still doesn't work:

1. **Update yt-dlp** first, in Settings › Tools. It fixes more problems than
   anything else.
2. **Note the versions**: the status bar shows Syphra's and yt-dlp's, and
   Settings › About shows your system.
3. **Copy the error.** Press **Details** on the failed download and select the
   text.
4. **Look at the logs.** Settings › Help › **Open logs folder**. A new file is
   started each day, and the last seven are kept. The logs never contain
   cookies, passwords or proxy credentials, but they do show the names and
   folders of your downloads, so look them over before you share them.
5. **Report it** with **Report a problem** in Settings › Help, which opens the
   [problem form](https://github.com/Meow-011/Syphra/issues/new?template=bug_report.yml)
   with the versions and your system filled in. The form asks for the rest.
   [Contributing](../CONTRIBUTING.md#reporting-a-problem) has more on what
   helps.

Please don't post cookies or a `cookies.txt` file anywhere, even to help with a
problem.
