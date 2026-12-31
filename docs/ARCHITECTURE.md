# Architecture

> **[← Back to the README](../README.md)** ·
> [Features](FEATURES.md) · [Install](INSTALL.md) · [User guide](USER_GUIDE.md) · [Troubleshooting](TROUBLESHOOTING.md) ·
> [Architecture](ARCHITECTURE.md) · [Development](DEVELOPMENT.md) · [Security](../SECURITY.md)

How Syphra is put together, and the rules each part keeps. For building and
testing, see [Development](DEVELOPMENT.md).

- [The three parts](#the-three-parts)
- [How a download runs](#how-a-download-runs)
- [Design rules](#design-rules)
- [Project layout](#project-layout)
- [Types shared by Rust and TypeScript](#types-shared-by-rust-and-typescript)

## The three parts

```mermaid
flowchart LR
  UI["Svelte 5 UI<br/>src/"] -- "commands" --> Shell["Tauri shell<br/>src-tauri/"]
  Shell -- "job updates, one channel" --> UI
  Shell --> Core["syphra-core<br/>crates/syphra-core/"]
  Core --> DB[("SQLite<br/>syphra.db")]
  Core --> YT["yt-dlp"]
  YT --> FF["FFmpeg"]
  YT --> DN["Deno"]
  Core -. "tool installs" .-> GH["GitHub releases"]
  BR["Browser<br/>add-on, bookmarklet"] -. "syphra:// links" .-> Shell
```

- **`crates/syphra-core`** is the engine, and knows nothing about the window:
  the queue, the database, running yt-dlp and FFmpeg, reading their output,
  installing tools, and turning errors into codes. It has its own command-line
  example (`examples/cli.rs`), so it can be tried without the app.
- **`src-tauri`** is the desktop shell: the commands the window calls, the shared
  state, logging, and everything that touches the operating system, such as the
  taskbar, notifications, the tray icon, keeping the computer awake, the
  clipboard, file dialogs, dragging files out of the window, and links sent
  from the browser (`syphra://`, by the Firefox add-on in `extension/firefox`
  or a bookmarklet).
- **`src`** is the interface, in Svelte 5 with TypeScript. It holds no
  privileges of its own: it asks the shell for everything through typed
  commands, and receives job updates through a single channel (links from the
  browser through another).

## How a download runs

1. **Fetching details.** The link goes to the shell, which runs yt-dlp with
   `-J` to get the video or playlist as JSON. `ytdlp/metadata.rs` reads it into
   what the window shows: formats, chapters, the most replayed graph, song
   details and so on. `ytdlp/estimate.rs` works out which formats yt-dlp will
   pick for each choice, ranking them as yt-dlp does (in the order the site
   gives first), and so each download's size and what the file will contain.
   For a dubbed video it also works out each audio language's track, which the
   window adds to the video-only format a language comes with.
   On YouTube, the channel's picture and badge are read
   from the channel's own page, without cookies (`ytdlp/channel.rs`).
2. **Queuing.** Pressing Download sends the request and the chosen options. The
   job is written to the database as queued **before** the window hears about
   it.
3. **Starting.** The scheduler (`queue/scheduler.rs`) starts jobs as download
   slots free up, one to three at a time. Live recordings start at once and take
   no slot.
4. **Running.** `job/` runs one download from start to finish. yt-dlp works in
   the job's own folder (`jobs/<id>/` in the app data folder), reusing the JSON
   from step 1 with `--load-info-json` instead of asking the site again. Its
   progress lines are read in a background task and combined into one figure for
   video and audio together (`ytdlp/progress.rs`).
5. **Updates.** Every change of state is saved to the database first, then sent
   to the window through one channel. The window never has a state the database
   doesn't.
6. **Finishing.** FFmpeg merges, converts and embeds as needed. `fsutil/` moves
   the finished files into the download folder, giving a new name such as
   `Title (1).mp4` if one is taken, and deletes the job folder. No saved name
   starts with a dot, which would hide it on macOS and Linux, and a name
   Windows keeps for devices (`CON`, `NUL` and the like) gets an underscore.
   Each step of the move is written to `moving.log` in the job folder before
   it's taken, so a move cut short, by Syphra or the computer stopping, is
   taken back before the next try. A download that can't be moved in (the
   drive full, unplugged or read-only) stays in the job folder, its files
   listed in `kept.json`, for **Save again**. The job is recorded as
   completed, along with what was saved: the resolution, chapter files,
   subtitle files and so on.

Pausing ends the processes and keeps the job folder, so resuming carries on from
the partial files. A live recording can't go on where it stopped: one cut off
(the computer turned off, say) first saves what it has into the download folder
when it starts again, then records anew. Cancelling ends the processes and
deletes the folder, unless it holds a finished download that wasn't moved in
yet.

## Design rules

- **Never block the window.** Every command is async. Downloads, and reading
  yt-dlp's output, always run in background tasks.
- **The database is the single source of truth.** A job's state is saved before
  the window is told about it, and the window receives changes through one
  channel, in order.
- **Working files stay out of the download folder.** yt-dlp writes only inside
  `jobs/<id>/`. Syphra moves the result over when it's complete, and never
  overwrites an existing file.
- **Nothing is left running.** All of a download's yt-dlp and FFmpeg processes
  run in one group: a Job Object on Windows and a process group on macOS and
  Linux. Cancelling, or closing the app halfway, ends all of them. No console
  windows appear on Windows.
- **Nothing waits forever.** When FFmpeg does the downloading (a time range),
  `-rw_timeout` ends a download whose server has been silent for 30 seconds,
  with an error the window can explain.
- **Input can't become a command.** yt-dlp is always started with an argument
  list, never through a shell. `--ignore-config` is always passed, so no config
  file on the computer can change what runs, the link always comes after `--`,
  and links that start with `-` are refused, so a link can't smuggle in an option
  such as `--exec`.
- **A web page can't start anything.** Any page can open a `syphra://` link, so
  one only puts a web link, checked like a typed one, in the link box. Nothing
  is looked up or downloaded until the person asks, whatever the settings say.
- **Ask the site as little as possible.** The details fetched for the window are
  reused for the download, which halves the requests to YouTube, helps with its
  bot checks and starts the download sooner.
- **The thumbnail can always be embedded.** A file type that can't carry a cover
  (WebM, Ogg, MPEG and others) is moved into MKV without re-encoding before the
  thumbnail is embedded.
- **Tools are installed safely.** Downloads go over HTTPS (rustls). The SHA-256
  is checked while downloading, against the digest GitHub publishes, and yt-dlp
  is checked again against its `SHA2-256SUMS`. A tool is installed by swapping
  its whole folder, and the old one is put back if anything fails. No tool is
  updated while a download is using it.
- **Syphra updates itself only with a signed file.** GitHub's latest release
  says whether a newer Syphra is out. When the user chooses Update, Tauri's
  updater plugin reads that release's `latest.json`, which names an update file
  for each kind of install (`windows-x86_64-nsis`, `linux-x86_64-deb` and so on;
  the bundle type is written into the binary when it's packaged). The file is
  downloaded and checked against the public key in `tauri.conf.json`, and with
  `requireSignedVersion` it must also be signed for the version `latest.json`
  announces, so an old release can't be served as a new one. Running downloads
  are paused first, as on any exit. On Windows the installer then takes over
  (passive mode, reopening Syphra); elsewhere the files are replaced and Syphra
  restarts. The plugin runs on the Rust side only: the window gets no updater
  permissions, and the proxy, with its password, is handed to its HTTP client
  without being logged.
- **The web page gets the least it needs.** The window has only Tauri's
  `core:default` permissions and a strict content security policy. File and
  folder dialogs, opening files and folders, the clipboard, notifications, the
  taskbar, the tray icon and dragging files out are all done in Rust:
  - the clipboard gives the page only the links found in it;
  - only the video or audio file of a completed download (or the folder of its
    chapter files) can be opened;
  - dragging out uses only the path recorded for that download, never a path from
    the page;
  - "Copy link" and "Open web page" use only the link recorded for that
    download, and only `http` and `https` links are opened.
- **Folder names are safe.** A playlist name used as a folder has characters
  Windows forbids replaced, dots and spaces trimmed from its ends, device names
  such as `CON` and `NUL` avoided, and a limit of 60 characters, so it can't lead
  outside the folder you chose.
- **Keeping awake the standard way.** A power request on Windows (visible in
  `powercfg /requests`), `caffeinate -i` on macOS and `systemd-inhibit` on Linux.
  Each ends by itself when downloads stop or the app closes.
- **One instance.** Opening the app again focuses the window that's already open,
  since two would compete for the queue and the job folders.
- **Logs never hold secrets.** Command lines are logged through a redaction step,
  so cookies, passwords and proxy credentials never reach the log files.

## Project layout

```
crates/syphra-core/       The engine, not tied to the window
  src/queue/                The queue: download slots, pause, resume, cancel and retry, live updates
    scheduler.rs              Starts jobs when a slot is free, and records how each one ended
    trash.rs                  Recently removed jobs, kept so Undo can bring them back
    types.rs                  Download requests, and what the window is sent
    runner.rs                 The job runner the queue calls (yt-dlp)
  src/store/                SQLite: history, queue and settings (record.rs: a job row, its states and filters)
  src/job/                  Runs one download from start to finish, and removes its folder when it ends
    attempt.rs                Runs yt-dlp: each attempt, from starting it to the files it made
    kept.rs                   A finished download kept in its job folder (kept.json) until it's moved into place
    recording.rs              What a live recording cut off left behind, and the name to save it under
    stop.rs                   Asking a running job to stop: pause, end a recording, stop at exit, or cancel
  src/updater.rs            Installs and updates tools from GitHub, checking SHA-256
  src/app_update.rs         Whether GitHub has a newer Syphra (only read; installing is src-tauri's update.rs)
  src/report.rs             The bug report form's address, filled in with versions and the system only
  src/deps.rs               Finds yt-dlp, FFmpeg and Deno, checks versions, and keeps updates away from running jobs
  src/network.rs            Cookies as yt-dlp arguments, the proxy as its environment
  src/proxy_auth.rs         The proxy's password: out of the settings, into the keychain
  src/options.rs            Download options: resolution, time range, subtitles, embedding
  src/preset.rs             The four formats
  src/settings.rs           The app's settings and their defaults
  src/error.rs              Error codes the window explains in plain words
  src/ytdlp/args.rs         Builds yt-dlp's command line
  src/ytdlp/progress.rs     Reads progress lines and combines video and audio into one percentage, and FFmpeg's time and size for a live recording
  src/ytdlp/errors.rs       Turns yt-dlp's messages into error codes
  src/ytdlp/metadata.rs     Reads `yt-dlp -J` output: videos, playlists, numbers, chapters, songs, replay graph
  src/ytdlp/estimate.rs     Estimates file sizes, and what each format will contain
  src/ytdlp/channel.rs      Channel pictures and verified badges from YouTube channel pages (no cookies)
  src/ytdlp/json.rs         Runs yt-dlp for JSON, and reads fields flexibly, since every site fills them differently
  src/url.rs                Checks links, and finds them in pasted or dropped text
  src/fsutil/place.rs       Moves a finished download into its folder, never overwriting: "Title (1).mp4" on a clash
  src/fsutil/copy.rs        Moves a file onto another drive: a copy under a scratch name, then a rename
  src/fsutil/journal.rs     Writes down each step of a move (moving.log), and takes back a move cut short
  src/fsutil/names.rs       Saved names: numbered when taken, no leading dot, no name Windows keeps for a device
  src/fsutil/scan.rs        Finds a download's files: the subtitles and picture beside it, the chapter files
  src/fsutil/retry.rs       Renames and deletes that wait out brief locks, and removing job folders
  src/fsutil/space.rs       Free space, and the kind of drive a download folder is on
  src/process.rs            Runs child processes without console windows, can end the whole process tree, and sends Ctrl+C to end a live recording
  src/sync.rs, time.rs      Lock helpers, and date arithmetic in UTC without a date library
  examples/cli.rs           A command-line tool for trying the engine without the window
src-tauri/                The Tauri shell
  src/main.rs               Starts the app, or, given a process id, only sends that process Ctrl+C (how a live recording ends on Windows)
  src/commands/             The commands the window calls: settings, tools, looking up links, jobs, system windows
  src/state.rs              State shared by all commands
  src/secrets.rs            The system's keychain, for the proxy's password
  src/logging.rs            Daily log files, seven kept, with secrets redacted
  src/desktop.rs            Window size, position and zoom, taskbar progress, the queue-done notification, asking before closing
  src/tray.rs               The tray icon while finishing in the background, and quitting when the queue is done
  src/awake.rs              Keeping the computer awake while downloads run
  src/update.rs             Syphra updating itself: finding, downloading and checking the signed update file, then installing it
  src/links.rs              syphra:// links from the browser: checked, then put in the link box (never fetched or downloaded by themselves)
  src/report.rs             The system's name and version, for Report a problem
  capabilities/             The window's permissions (core:default only)
src/                      The interface (Svelte 5)
  App.svelte                The layout: top bar, link column, queue and status bar
  app.css                   Colors, sizes, scrollbars, the theme's basic parts, and the Settings forms
  assets/brand/             Logos, the empty-queue picture, and the hearts of the tools status button
  lib/*.svelte.ts           Stores: the link column (compose), app info, settings, tools, the queue, link lists (batch), menus, free space (disk), window state (ui), the clock for relative times
  lib/api.ts                Typed wrappers for every Rust command
  lib/channels.ts           Channel pictures, fetched once per channel
  lib/options.ts            Size estimates, option summaries, playlist number widths
  lib/requests.ts           What Download queues: a video, a playlist's chosen videos, each link of a list
  lib/messages.ts           Text on screen: format names, states, error explanations
  lib/format.ts             Numbers, sizes, times and dates
  lib/platform.ts           The shortcut key (⌘ or Ctrl), tray names, copying text
  lib/bookmarklet.ts        The bookmarklet that sends a page from any browser (Settings › General)
  lib/window-input.ts       Shortcuts, wheel zoom, right-click menus, pasting anywhere in the window
  lib/menu.ts, jobmenu.ts   Parts shared by all menus, and the menu of a queue row
  lib/components/           The parts of the interface (one file per Settings tab)
  lib/bindings/             TypeScript types generated from Rust (never edit by hand)
  scenarios/                Tests of the whole window, with test/fake-backend.ts playing the Rust side
extension/                Send to Syphra, the Firefox add-on (README.md there)
  firefox/                  The add-on: a toolbar button and right-click items that send syphra:// links
  test/                     Its tests, run by npm test with the window's unit tests
scripts/fetch-deps.ps1    Installs the tools from the command line (an option for development on Windows)
.github/workflows/        CI, and installers built for each system
```

## Types shared by Rust and TypeScript

Every type that crosses between Rust and the window, such as a job, its
progress, the settings, a video's details or an error, is defined once in Rust
and exported to `src/lib/bindings/` with [ts-rs](https://github.com/Aleph-Alpha/ts-rs).
The generated files are committed, and must never be edited by hand. They're
written again by `npm run bindings` (or any `cargo test -p syphra-core`), and CI
fails if they don't match the Rust code.

The commands are listed once too, in `window_commands!` in
`src-tauri/src/lib.rs`. That list makes the window's handler, and a test writes
it into `src/lib/bindings/Commands.ts` with the names of the arguments each
command reads. `src/lib/api.ts` calls commands only through that list, so a
command Rust doesn't have, or an argument it doesn't read, doesn't type-check.
The interface tests' fake backend has to answer every command on it. To add a
command:

1. Write it in `src-tauri/src/commands/`, and add it to `window_commands!`.
2. Run `npm run bindings` to write it into `Commands.ts`.
3. Call it from `src/lib/api.ts`, and answer it in `src/test/fake-backend.ts`
   the way Rust would.

Errors cross as a code plus the technical message. The window turns the code into
plain words and a suggestion (`src/lib/messages.ts`); the technical message stays
available under **Details** and in the logs.
