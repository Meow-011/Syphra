# Contributing to Syphra

> **[← Back to the README](README.md)** ·
> [Development](docs/DEVELOPMENT.md) · [Troubleshooting](docs/TROUBLESHOOTING.md) ·
> [Code of conduct](CODE_OF_CONDUCT.md) · [Security](SECURITY.md)

Thanks for helping. Reports of what doesn't work, ideas and changes to the code
are all welcome. Everyone taking part follows the
[code of conduct](CODE_OF_CONDUCT.md).

- [Reporting a problem](#reporting-a-problem)
- [Suggesting an idea](#suggesting-an-idea)
- [Security problems](#security-problems)
- [Sending a change](#sending-a-change)
- [What Syphra won't take on](#what-syphra-wont-take-on)
- [The license of contributions](#the-license-of-contributions)

## Reporting a problem

1. **Update yt-dlp first**, with **Check for updates** in Settings › Tools, and
   try again. Sites change often, and a newer yt-dlp fixes most failed
   downloads.
2. **Look for it** in [Troubleshooting](docs/TROUBLESHOOTING.md) and the
   [open issues](https://github.com/Meow-011/Syphra/issues).
3. **Report it** with the
   [problem form](https://github.com/Meow-011/Syphra/issues/new?template=bug_report.yml),
   or with **Report a problem** in Settings › Help, which opens the form with
   the versions and your system filled in. It asks for:
   - the versions of Syphra and yt-dlp, both in the status bar at the bottom of
     the window;
   - your system, and how you installed Syphra;
   - what you did, what you expected and what happened instead;
   - the error, with yt-dlp's own message from **Details** on the failed
     download.

Leave out cookies, passwords, private links and anything else personal: they're
never needed to show a problem. Syphra's logs never contain cookies or
passwords, but they do name your downloads and their folders, so read the lines
before you paste them.

## Suggesting an idea

Use the [idea form](https://github.com/Meow-011/Syphra/issues/new?template=feature_request.yml).
Say what you're trying to do, not only the feature you'd like, since there may
be a simpler way to get there. [What's next](docs/DEVELOPMENT.md#whats-next)
lists what's already planned.

## Security problems

Never in a public issue. [Reporting a vulnerability](SECURITY.md#reporting-a-vulnerability)
says how to report one privately.

## Sending a change

1. **Talk first about anything bigger than a small fix.** Open an issue, so the
   approach is agreed before you spend time on it.
2. **Build it.** [Development](docs/DEVELOPMENT.md) covers building Syphra from
   source, the commands and the tests, and [Architecture](docs/ARCHITECTURE.md)
   shows how the parts fit together.
3. **Keep to the [writing and design rules](docs/DEVELOPMENT.md#writing-and-design-rules).**
   Interface text is English, in plain words, without em dashes. The look is
   flat black and red, without glow, shadows or gradients, and sections sit on
   the page rather than in boxes.
4. **Run the checks CI runs**, listed in [Commands](docs/DEVELOPMENT.md#commands):
   `npm run check`, `npm test`, `cargo fmt --all --check`,
   `cargo clippy --workspace --all-targets -- -D warnings` and
   `cargo test --workspace`. If you change a Rust type the interface uses,
   commit the TypeScript bindings the tests write again. If you add, remove or
   update a dependency, run `npm run licenses` and commit
   `THIRD-PARTY-LICENSES.txt`; a new dependency must be under a license listed
   in `about.toml`.
5. **One change per pull request**, with a few lines on what it does and why.
   If users will notice it, update the docs, and add a line under
   **Unreleased** in the [changelog](CHANGELOG.md).

## What Syphra won't take on

Syphra is for content you have the right to download. Changes that get around
DRM, paywalls or other protection won't be accepted. Neither will changes that
hide from you what Syphra does, send data somewhere new without saying so, or
add accounts, analytics or ads.

## The license of contributions

Syphra is under the
[GNU General Public License, version 3 or later](LICENSE). By sending a
contribution, you agree that it's shared under the same license. You keep the
copyright to what you wrote, and there's nothing to sign. The Syphra name and
logo aren't covered by the license: see
[License and use](README.md#license-and-use).
