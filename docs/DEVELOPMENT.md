# Development

> **[← Back to the README](../README.md)** ·
> [Features](FEATURES.md) · [Install](INSTALL.md) · [User guide](USER_GUIDE.md) · [Troubleshooting](TROUBLESHOOTING.md) ·
> [Architecture](ARCHITECTURE.md) · [Development](DEVELOPMENT.md) · [Security](../SECURITY.md)

Building Syphra from source, the commands you'll use, CI and releases. How the
code is organized is in [Architecture](ARCHITECTURE.md).

- [Requirements](#requirements)
- [Building from source](#building-from-source)
- [Commands](#commands)
- [Trying the engine without the window](#trying-the-engine-without-the-window)
- [Interface tests](#interface-tests)
- [Keeping test data apart](#keeping-test-data-apart)
- [Working from a OneDrive folder](#working-from-a-onedrive-folder)
- [CI](#ci)
- [Releases](#releases)
- [Signing Windows builds](#signing-windows-builds)
- [Writing and design rules](#writing-and-design-rules)
- [Contributing](#contributing)
- [What's next](#whats-next)

## Requirements

- **Rust** stable, 1.94 or newer
- **Node.js** 22.12 or newer
- The platform tools Tauri needs: on Windows, the Microsoft C++ Build Tools and
  WebView2; on macOS, the Xcode Command Line Tools. See
  [Tauri's prerequisites](https://tauri.app/start/prerequisites/).
- On Linux, Tauri's libraries. On Ubuntu:

  ```sh
  sudo apt install build-essential libwebkit2gtk-4.1-dev libxdo-dev libssl-dev librsvg2-dev libayatana-appindicator3-dev
  ```

- Only to write the license file again after changing dependencies:
  [cargo-about](https://github.com/EmbarkStudios/cargo-about) 0.9.3, the
  version CI uses:

  ```sh
  cargo install cargo-about@0.9.3 --locked --features cli
  ```

## Building from source

```sh
git clone https://github.com/Meow-011/Syphra.git
cd Syphra
npm install
npm run tauri dev
```

The app opens in development mode and reloads when you change the interface. On
the first run it offers to install yt-dlp, FFmpeg and Deno, as a released build
does (or use Settings › Tools).

To build an installer for the system you're on:

```sh
npx tauri build
```

The installers end up under `target/release/bundle/`. They aren't signed; see
[Releases](#releases).

## Commands

| Command | What it does |
|---|---|
| `npm run tauri dev` | Runs the app in development mode, reloading the interface as you edit |
| `npm run check` | Type-checks the interface (svelte-check) |
| `npm test` | Tests the interface (see [Interface tests](#interface-tests)) |
| `npm run build` | Builds the interface into `dist/` |
| `cargo test -p syphra-core` | Tests the engine, and writes the TypeScript bindings again |
| `npm run bindings` | Writes only the TypeScript bindings again |
| `cargo clippy --workspace --all-targets -- -D warnings` | Lints the Rust code (run `npm run build` once first, since the shell embeds `dist/`) |
| `cargo fmt --all` | Formats the Rust code |
| `npx tauri build` | Builds the installers for the system you're on |
| `npm run licenses` | Writes `THIRD-PARTY-LICENSES.txt` again (see [Third-party licenses](#third-party-licenses)) |

## Trying the engine without the window

`crates/syphra-core/examples/cli.rs` drives the engine from the command line. It
uses the tools in the app's `bin/` folder, and a job folder in the system's temp
folder.

| Command | What it does |
|---|---|
| `cargo run -p syphra-core --example cli -- deps` | Shows which tools were found, and their versions |
| `cargo run -p syphra-core --example cli -- updates` | Checks GitHub for new versions of the tools |
| `cargo run -p syphra-core --example cli -- install yt-dlp --bin <folder>` | Installs a tool (`yt-dlp`, `ffmpeg` or `deno`) |
| `cargo run -p syphra-core --example cli -- info <url>` | Fetches a link's details |
| `cargo run -p syphra-core --example cli -- parse <file>` | Reads saved `yt-dlp -J` output the way the app shows it |
| `cargo run -p syphra-core --example cli -- channel <YouTube channel link>` | Fetches a channel's picture and verified badge |
| `cargo run -p syphra-core --example cli -- download <url> --preset mp3` | Downloads, with the options listed at the top of `cli.rs` |

Set `RUST_LOG=syphra_core=debug` to see every line yt-dlp prints. The same
variable sets the level of the app's log files.

## Interface tests

`npm test` runs [Vitest](https://vitest.dev/) twice over:

- **`*.test.ts`**: plain TypeScript (formatting, options, error texts) in Node.
- **`*.browser.test.ts`**: components rendered in a real browser and driven
  through [Playwright](https://playwright.dev/). Its clicks and key presses are
  input events like a person's, not `element.click()` calls from a script, so
  they catch what scripted clicks miss. A checkbox whose click handler called
  `preventDefault()` looked right to a scripted click and wrong to a real one;
  `PlaylistPicker.browser.test.ts` keeps it fixed.

Install the browser once before the first run:

```sh
npx playwright install --only-shell chromium
```

CI runs the browser tests in WebKit as well, since Syphra's window is WebKit on
macOS and Linux. To do the same locally, run `npx playwright install webkit`
and set `SYPHRA_TEST_WEBKIT=1`.

## Keeping test data apart

Debug builds read `SYPHRA_DATA_DIR`. Point it at a folder, and the database,
tools, logs and window state all go there instead of into your real app data.
Release builds ignore it.

```powershell
$env:SYPHRA_DATA_DIR = "$env:TEMP\syphra-test"; npm run tauri dev   # PowerShell
```

```sh
SYPHRA_DATA_DIR=/tmp/syphra-test npm run tauri dev                  # macOS and Linux
```

## Working from a OneDrive folder

A Rust build writes several gigabytes, and OneDrive syncing that folder slows
builds down and locks files in the middle of them. Keep the build folder outside
OneDrive with a `.cargo/config.toml` that stays on your machine (it isn't
committed):

```toml
[build]
target-dir = "C:/Users/<your user name>/AppData/Local/syphra-dev/target"
```

## CI

`.github/workflows/ci.yml` runs on every push to `main` and on every pull
request that changes more than the documentation, on Linux, Windows and macOS:

1. Type-checks the interface and builds it.
2. Runs the interface tests, in Chromium and WebKit (Linux only).
3. Checks Rust formatting (`cargo fmt --check`).
4. Runs Clippy with warnings as errors.
5. Runs every Rust test.
6. Checks that the TypeScript bindings match the Rust code.
7. Checks that `THIRD-PARTY-LICENSES.txt` covers the libraries in the lock files.

Changes to Markdown files, `docs/` and `img/` alone don't start it. The Build
workflow runs the same checks before it builds anything (see
[Releases](#releases)).

`.github/workflows/audit.yml` runs `cargo audit` against the RustSec advisory
database when the Rust dependencies change and every Monday, since advisories
about crates already in use come out at any time. A vulnerability fails it;
warnings about unmaintained or yanked crates don't. `.cargo/audit.toml` lists
the advisories ignored on purpose, each with its reason and when to take it out.

CodeQL, in GitHub's default setup, looks over the Rust, the TypeScript and the
workflows for security problems on every push to `main`, on pull requests and
once a week. What it finds is under **Security › Code scanning**.

### Actions

Every action the workflows use is pinned to a commit, with its version in a
comment (`actions/checkout@<commit> # <version>`): a tag can be moved to other
code, a commit can't. The repository's settings hold every workflow to it: one
that names an action by a tag or a branch fails. Dependabot
(`.github/dependabot.yml`) proposes newer versions once a month, all in one
pull request; look at what changed before merging it. Checkouts don't keep the
token (`persist-credentials: false`), since nothing in the workflows pushes.

### Third-party licenses

`THIRD-PARTY-LICENSES.txt` holds the full license, with its copyright notices,
of every library built into Syphra, and Settings › Legal & privacy shows it.
`npm run licenses` writes it from three sources:

- **Rust crates,** from `cargo about`, for the four systems releases are built
  for, without build scripts, tests or Syphra's own crates. `about.toml` lists
  the licenses a crate may have, in order of preference: a crate offered under a
  choice of licenses is listed under MIT where it can be, which keeps the file
  short. A crate under any other license stops the script, so a new dependency's
  license gets a look before it ships.
- **npm packages,** found by a production build of the interface with a Vite
  plugin that notes every package whose code or files end up in `dist/`.
- **By hand,** in `scripts/licenses/`: the Lucide icon shapes copied into
  `Icon.svelte`, and the helpers Rolldown adds from oxc's runtime.

Run it whenever a dependency is added, removed or updated, and commit the file.
CI fails when it's out of date.

That includes Dependabot's pull requests for Rust crates and npm packages: it
proposes newer versions once a month, minor and patch ones together and a new
major version on its own, each once it has been out a week (two for a major
one). Look at what changed, check out the branch, run `npm run licenses`, and
add the file to the pull request before merging it.

## Releases

`.github/workflows/build.yml` builds the installers. Run it by hand from the
**Actions** tab to try a build, or push a version tag to make a release. It goes
in four steps:

1. **CI:** the same checks as on every push (`ci.yml`, called from here), so
   nothing is built from code that fails them. Beside them,
   `scripts/check-versions.mjs` checks that `package.json`,
   `package-lock.json`, `Cargo.toml` and `Cargo.lock` name one version, and on
   a tag that the tag names it too and `CHANGELOG.md` has a section for it.
2. **Build,** on each runner below, with no secrets:
   `tauri build --no-bundle -- --locked` builds the program from exactly the
   crates in `Cargo.lock`, and `tauri bundle` makes the installers. A tag's
   build uses no npm or Rust cache, since other runs write those: what's
   released is built from the tag alone.
3. **Sign,** for a tag only, once the maintainer approves it: signs the update
   files (see [Updates](#updates)).
4. **Draft release,** for a tag only: writes `latest.json` and makes a draft
   release with every file.


| Runner | Installers | Update files |
|---|---|---|
| Windows (x64) | `.msi` and `.exe` | The same two |
| macOS (Apple silicon and Intel, one universal app) | `.dmg` | `.app.tar.gz` |
| Linux (x64) | `.deb`, `.rpm` and `.AppImage` | The same three |

The Linux build runs on Ubuntu 22.04 on purpose. A Linux program needs at least
the glibc it was built against, so building on 22.04 keeps the promise in
[Install](INSTALL.md#download): glibc 2.35 and newer. A step after the build
reads the newest glibc symbol the program uses and stops the release if it's
newer than 2.35. GitHub retires its Ubuntu 22.04 runners by 17 April 2027.
Before then, move the Linux job into an `ubuntu:22.04` container on a newer
runner (AppImage tools need `APPIMAGE_EXTRACT_AND_RUN=1` there, having no FUSE),
or raise the floor in Install, in the check and in the troubleshooting page.

To make a release:

1. Move the notes under **Unreleased** in [`CHANGELOG.md`](../CHANGELOG.md) to a
   new heading with the version and the date.
2. Set the version in `Cargo.toml` (`[workspace.package]`) and `package.json`.
3. Bring both lock files up to date: `cargo update --workspace` and
   `npm install --package-lock-only`. CI and Build use `--locked`, so a stale
   `Cargo.lock` fails them. If any other dependency changed since the last
   release, run `npm run licenses` too.
4. Commit, check the version numbers, then tag and push:

   ```sh
   node scripts/check-versions.mjs vX.Y.Z
   git tag vX.Y.Z
   git push origin main vX.Y.Z
   ```

   Build runs the same check first, and builds nothing from a tag that fails it.

5. **Approve the signing.** The run waits before **Sign** until a reviewer of
   the `release` environment approves it, so nothing is signed with the update
   key without the maintainer seeing it. Open the run in the **Actions** tab
   (GitHub also sends an email), choose **Review deployments**, tick `release`
   and choose **Approve and deploy**. A run left waiting fails after 30 days.
6. The tag makes a **draft** release with every installer, the macOS update
   file and `latest.json` attached. Paste the version's notes from the
   changelog, try the installers, and publish it. If you change the draft
   through GitHub's API, always send its `tag_name` too: without it, GitHub may
   move the release to an `untagged-…` tag when it's published.

Once pushed, a version tag can't be moved or deleted, and `main` can't be
force-pushed or deleted: two rulesets in the repository's settings (**Rules ›
Rulesets**) refuse it, with no one exempt, so what a version names can't be
swapped after its release. If a tag's build fails, fix the cause and release
the next version. To redo a tag no published release uses, set **Protect
release tags** to **Disabled** for the moment, and back to **Active** straight
after.

Use plain numbers for versions, like `1.1.1` or `1.2.0`. The Windows `.msi`
installer can't carry a pre-release label such as `1.0.0-beta.1`, and the build
fails.

Syphra looks for its newest published release when it starts (see
[Features](FEATURES.md#updates)), so a release is announced in the app as soon as
it's published, and **Update** installs it from that release's `latest.json`.
Drafts and pre-releases aren't announced.

The installers aren't code-signed yet, so Windows SmartScreen and macOS
Gatekeeper warn the first time they're opened.
[Install](INSTALL.md#before-you-open-it) tells users what to do about it. The
macOS ones stay that way, since notarizing needs a paid Apple Developer Program
membership; the Windows ones are to be signed as below.

### Updates

Syphra updates itself with
[Tauri's updater](https://tauri.app/plugin/updater/), which installs only files
signed with Syphra's update key:

- **The keys.** The public key is in `src-tauri/tauri.conf.json`
  (`plugins.updater.pubkey`). The private key, which has no password, is the
  secret `TAURI_SIGNING_PRIVATE_KEY` of the repository's `release` environment
  (Settings › Environments), which only `v*` tags can use, and only once its
  required reviewer, the maintainer, approves the run; the maintainer keeps
  the only other copy, offline. Keep it out of the repository's own secrets,
  which every workflow on every branch can read. Guard it: if it's lost, installed copies can no longer
  update themselves, and everyone has to install a release with a new public key
  by hand once. If it leaks, make a new pair the same way and say so in the
  release notes.
- **How a release is signed.** Building runs the build and install scripts of
  hundreds of crates and npm packages, so the build jobs get no secrets. The
  bundler makes the update files (`createUpdaterArtifacts`) only with a key, so
  each build job makes a throwaway one for it and deletes the signatures it
  wrote; the bundler's warning that this key doesn't match the public key is
  expected. On a tag, the **Sign** job, which builds nothing and installs the
  Tauri CLI without running any package's scripts, signs each update file with
  `tauri signer sign --app-version <version>`. That binds the signature to the
  version (`requireSignedVersion` in the app refuses one signed for another
  version). The release job then runs `scripts/updater-manifest.mjs`, which
  writes `latest.json` with one entry per kind of install
  (`windows-x86_64-nsis`, `darwin-aarch64-app`, `linux-x86_64-deb` and so on),
  and attaches it to the draft. The `.sig` files go into `latest.json` and aren't
  attached themselves.
- **Where the app looks.**
  `https://github.com/Meow-011/Syphra/releases/latest/download/latest.json`, so
  a release reaches the app only once it's published.
- **Builds without the key,** such as your own `npx tauri build`, a fork's, or
  Build run by hand, sign nothing and need no key. Every release from now on must carry
  `latest.json`, or **Update** sends people to the release page instead.
- **Trying an update without publishing.** Build two versions with a `--config`
  file that sets a lower `version`, points `plugins.updater.endpoints` at a local
  web server and turns on `dangerousInsecureTransportProtocol`, with the key in
  `TAURI_SIGNING_PRIVATE_KEY`. Give the test build its own `productName` and
  `identifier`, so it installs beside the real Syphra and keeps its own data.
  Serve the newer installer with a `latest.json` written by the script, and
  install the older one. The window offers **Update** only when GitHub's latest
  release is newer than the version in `Cargo.toml`, which a `--config` file
  doesn't change, so start the update from the window's developer tools
  instead: `window.__TAURI_INTERNALS__.invoke("install_app_update", ...)` with a
  channel for the progress. To reach them in a release build on Windows, start
  it with `WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS=--remote-debugging-port=9222`.

## Signing Windows builds

The Windows installers are to be signed for free by
[SignPath Foundation](https://signpath.org/), which signs open-source projects
with its own certificate. Its [conditions](https://signpath.org/terms) set the
order:

1. **Release first.** SignPath signs only projects already released in the form
   to be signed, and wants some reputation for programs people download and run.
   Publish unsigned releases until Syphra has users.
2. **Turn on two-factor authentication** on GitHub, and later on SignPath, for
   everyone with write access.
3. **Apply** at [signpath.org/apply](https://signpath.org/apply). The README says
   what Syphra does, [`LICENSE`](../LICENSE) is the GPL, and the
   [code signing policy](CODE_SIGNING.md) names the team and links the privacy
   policy.
4. **Once accepted,** set up the project in SignPath: an artifact configuration
   for `syphra.exe`, the `.msi` and the `.exe` installer, with the product name
   and version enforced. Add the SignPath API token as a repository secret, and
   the organization ID and slugs as repository variables.
5. **Sign in the build workflow.** The `build` job in
   [`build.yml`](../.github/workflows/build.yml) already makes the program and
   the installers in two steps, so that the app inside the `.exe` installer can
   be signed too: `tauri build --no-bundle` makes `syphra.exe`, then
   `tauri bundle` makes the installers. Between the two, send the program to
   SignPath with its GitHub action
   (`signpath/github-action-submit-signing-request`) and put the signed copy
   back; after `tauri bundle`, send the installers as well. SignPath signs only
   what this repository's workflow built, and each release waits for an approval
   by hand. The update signatures already come last, in the separate `sign` job
   (`tauri signer sign --app-version <version>` on each installer as the `build`
   job left it), since they must match the files as published.
6. **Say so.** In the code signing policy, replace the status with the line
   SignPath asks for, and link the policy from each release's notes.

## Writing and design rules

Rules the interface keeps, so new parts fit in:

- **Words.** The interface is in English, in plain words, without jargon where
  a plain word will do. No em dashes. Errors say what happened and what to try.
- **Look.** A flat black and red theme: no glow, shadows or gradients. Sections
  sit on the page, separated by thin lines, rather than in framed boxes. Hover
  shows itself through color and motion.
- **Settings.** Explanations under each setting are justified.
- **Motion.** Animations that play by themselves respect the system's reduced
  motion setting. Small animations that answer the pointer, such as the hearts
  and the logo, still play.
- **Selection.** Buttons, labels and headings can't be selected like page text.
  Anything worth copying (paths, errors, descriptions, the help pages) can.

## Contributing

Pull requests are welcome. [`CONTRIBUTING.md`](../CONTRIBUTING.md) says how to
report a problem, suggest an idea or send a change. Contributions are accepted
under the same license as Syphra, the GNU General Public License, version 3 or
later. Before you send one, run the checks in [Commands](#commands), and keep to
the rules above.

## What's next

- Signed Windows installers ([Signing Windows builds](#signing-windows-builds)).
- Showing how much of a paused download is already done after a restart.
- File names from a pattern of your own, beyond the three ready-made styles.
