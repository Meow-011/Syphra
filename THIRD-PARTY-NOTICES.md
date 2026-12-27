# Third-party notices

> **[← Back to the README](README.md)** · [Security and privacy](SECURITY.md)

Syphra itself is free software under the
[GNU General Public License, version 3 or later](LICENSE) (see the
[README](README.md#license-and-use)). This file lists the software it runs and
the software it's built with, and the license of each. The same list is in the
app, under **Settings › Legal & privacy**.

## Tools Syphra runs

These aren't part of Syphra's installers. Syphra downloads them when you ask it
to, from each project's official releases, and runs them as separate programs.
You can also use copies already installed on your system.

| Tool | License | Where it comes from |
|---|---|---|
| [yt-dlp](https://github.com/yt-dlp/yt-dlp) | The Unlicense (public domain) | yt-dlp's GitHub releases |
| [FFmpeg](https://ffmpeg.org/) | LGPL and GPL. Syphra installs the GPL builds | [yt-dlp/FFmpeg-Builds](https://github.com/yt-dlp/FFmpeg-Builds) on Windows and Linux, [jellyfin-ffmpeg](https://github.com/jellyfin/jellyfin-ffmpeg) on macOS. The source code is available at [ffmpeg.org](https://ffmpeg.org/download.html) and from those projects |
| [Deno](https://deno.com/) | MIT License | Deno's GitHub releases |

## Built into Syphra

| Project | What it's used for | License |
|---|---|---|
| [Tauri](https://tauri.app/) | The desktop shell and the window | MIT License or Apache License 2.0 |
| [Svelte](https://svelte.dev/) | The interface | MIT License |
| [SQLite](https://sqlite.org/) | The database, compiled in through rusqlite | Public domain |
| [IBM Plex Sans Thai](https://github.com/IBM/plex) | The interface font, bundled through [Fontsource](https://fontsource.org/fonts/ibm-plex-sans-thai) | SIL Open Font License 1.1 |
| [Lucide](https://lucide.dev/) | Icon shapes | ISC License |

Syphra's other Rust and JavaScript libraries are used under the MIT License, the
Apache License 2.0 and similar permissive licenses. A few that come with Tauri
(cssparser, selectors, dtoa-short and option-ext) are under the Mozilla Public
License 2.0, and their source is on [crates.io](https://crates.io/). All of them
can be combined with Syphra's GPL.

Every library built into Syphra, with its exact version, its full license and
its copyright notices, is listed in
[`THIRD-PARTY-LICENSES.txt`](THIRD-PARTY-LICENSES.txt). The app shows the same
file under **Settings › Legal & privacy**.

## Names

YouTube, Vimeo, SoundCloud and the other names mentioned in Syphra and its
documentation are trademarks of their owners, used only to describe what
Syphra works with. Syphra isn't affiliated with, endorsed by or sponsored by any
of them.
