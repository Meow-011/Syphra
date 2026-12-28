# Code signing policy

> **[← Back to the README](../README.md)** ·
> [Install](INSTALL.md) · [Development](DEVELOPMENT.md) · [Security](../SECURITY.md)

How Syphra's installers are made and who approves them, so you can tell that a
release was built from the source code in this repository.

## Signing

Syphra's installers aren't code-signed yet, so Windows and macOS warn the first
time you open one: [what to do about it](INSTALL.md#before-you-open-it). The
Windows installers are to be signed through the free program that
[SignPath Foundation](https://signpath.org/) runs for open-source projects, and
this page will say so once they are. The macOS installers aren't notarized.

## How installers are made

- Every installer is built by GitHub Actions from a version tag in this
  repository, with the [build workflow](../.github/workflows/build.yml), never
  on someone's own computer.
- A release starts as a draft. Its installers are tried first, then it's
  published by hand.
- The files Syphra's self-update installs are signed with its update key in a
  job of their own, which builds nothing and runs only for a version tag, once
  an approver allows it.
- Only Syphra's own program and its installers are signed. The tools Syphra
  installs (yt-dlp, FFmpeg and Deno) come from those projects' own releases, and
  Syphra checks each one with SHA-256 before using it.

## Team roles

| Role | Members |
|---|---|
| Committers and reviewers | [Meow-011](https://github.com/Meow-011) |
| Approvers | [Meow-011](https://github.com/Meow-011) |

Everyone in these roles signs in to GitHub, and to SignPath, with two-factor
authentication. Each release is approved for signing by hand.

## Privacy

Syphra has no analytics, telemetry or crash reports. It connects only where its
work takes it, as [What leaves the machine](../SECURITY.md#what-leaves-the-machine)
describes: the sites you download from, GitHub for updates and tools, and
SponsorBlock only if you choose to use it. Each of those has a privacy policy of
its own.
