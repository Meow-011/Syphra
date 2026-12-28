// Writes latest.json, the file Syphra's updater reads from the latest GitHub
// release (see src-tauri/src/update.rs). It names the signed update file for
// each kind of install, with its signature.
//
//   node scripts/updater-manifest.mjs <folder> <tag> > latest.json
//
// <folder> holds the release's files and the .sig files `tauri build` wrote next
// to them (bundle.createUpdaterArtifacts). <tag> is the release tag, such as
// v1.1.0; it must match the version in package.json. The notes are the tag's
// section of CHANGELOG.md. The repository comes from GITHUB_REPOSITORY.
//
// Keys are "{os}-{arch}-{installer}", the first name the updater looks for, so
// each kind of install gets its own kind of file. There are no "{os}-{arch}"
// keys: a copy installed some other way finds nothing and is sent to the
// release page instead of getting a file meant for a different install.
import { readdirSync, readFileSync, statSync } from "node:fs";
import { basename, join } from "node:path";

/** Which update file each kind of install takes, by the file's name, which
 *  holds the version (the first group) and the architecture (the second). */
const KINDS = [
  { pattern: /^Syphra_(.+)_(x64|arm64|x86)-setup\.exe$/, os: "windows", installer: "nsis", required: true },
  { pattern: /^Syphra_(.+)_(x64|arm64|x86)_[a-z]{2}-[A-Z]{2}\.msi$/, os: "windows", installer: "msi", required: true },
  { pattern: /^Syphra_(.+)_(universal|aarch64|x64)\.app\.tar\.gz$/, os: "darwin", installer: "app", required: true },
  { pattern: /^Syphra_(.+)_(amd64|aarch64|i386)\.AppImage$/, os: "linux", installer: "appimage", required: true },
  { pattern: /^Syphra_(.+)_(amd64|arm64|i386)\.deb$/, os: "linux", installer: "deb", required: false },
  { pattern: /^Syphra-(.+)-\d+\.(x86_64|aarch64|i686)\.rpm$/, os: "linux", installer: "rpm", required: false },
];

/** The updater's architecture names for the ones in file names. A universal
 *  macOS app serves both. */
const ARCHES = {
  x64: ["x86_64"],
  amd64: ["x86_64"],
  x86_64: ["x86_64"],
  arm64: ["aarch64"],
  aarch64: ["aarch64"],
  x86: ["i686"],
  i386: ["i686"],
  i686: ["i686"],
  universal: ["aarch64", "x86_64"],
};

function fail(message) {
  console.error(`updater-manifest: ${message}`);
  process.exit(1);
}

function filesIn(folder) {
  return readdirSync(folder).flatMap((name) => {
    const path = join(folder, name);
    return statSync(path).isDirectory() ? filesIn(path) : [path];
  });
}

/** The tag's section of CHANGELOG.md, without its heading. */
function changelogSection(version) {
  let text;
  try {
    text = readFileSync("CHANGELOG.md", "utf8").replaceAll("\r\n", "\n");
  } catch {
    return null;
  }
  const start = text.match(new RegExp(`^## \\[${version.replaceAll(".", "\\.")}\\][^\\n]*\\n`, "m"));
  if (!start) return null;
  const rest = text.slice(start.index + start[0].length);
  const end = rest.search(/^## |^\[[^\]]+\]: /m);
  return (end === -1 ? rest : rest.slice(0, end)).trim() || null;
}

const [folder, tag] = process.argv.slice(2);
if (!folder || !tag) fail("usage: node scripts/updater-manifest.mjs <folder> <tag>");

const version = JSON.parse(readFileSync("package.json", "utf8")).version;
if (tag !== `v${version}`) fail(`the tag ${tag} doesn't match package.json's version ${version}`);

const repo = process.env.GITHUB_REPOSITORY || "Meow-011/Syphra";
const platforms = {};
const found = new Set();

for (const sig of filesIn(folder).filter((f) => f.endsWith(".sig"))) {
  const file = basename(sig.slice(0, -".sig".length));
  const kind = KINDS.find((k) => k.pattern.test(file));
  if (!kind) {
    console.error(`updater-manifest: skipping ${basename(sig)}: not an update file it knows`);
    continue;
  }
  const [, named, arch] = file.match(kind.pattern);
  if (named !== version) fail(`${file} is named for version ${named}, not ${version}`);
  const signature = readFileSync(sig, "utf8").trim();
  if (!signature) fail(`${basename(sig)} is empty`);
  const url = `https://github.com/${repo}/releases/download/${tag}/${encodeURIComponent(file)}`;
  for (const name of ARCHES[arch]) {
    const key = `${kind.os}-${name}-${kind.installer}`;
    if (platforms[key]) fail(`two files for ${key}: ${platforms[key].url} and ${url}`);
    platforms[key] = { signature, url };
  }
  found.add(kind);
}

for (const kind of KINDS) {
  if (found.has(kind)) continue;
  if (kind.required) fail(`no signed ${kind.installer} file for ${kind.os}`);
  console.error(`updater-manifest: no signed ${kind.installer} file; those installs will use the release page`);
}

const manifest = {
  version,
  notes: changelogSection(version) ?? `See https://github.com/${repo}/releases/tag/${tag}`,
  pub_date: new Date().toISOString().replace(/\.\d{3}Z$/, "Z"),
  platforms: Object.fromEntries(Object.entries(platforms).sort(([a], [b]) => a.localeCompare(b))),
};
process.stdout.write(`${JSON.stringify(manifest, null, 2)}\n`);
