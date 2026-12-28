// Checks that every file naming Syphra's version names the same one, and, given
// a tag, that the tag names it too and CHANGELOG.md has its notes, which become
// the update's notes (scripts/updater-manifest.mjs). The Build workflow runs it
// before building anything; run it before tagging a release:
//
//   node scripts/check-versions.mjs [<tag>]
//
// The files: package.json and package-lock.json, Cargo.toml's
// [workspace.package], and Syphra's two crates in Cargo.lock.
import { readFileSync } from "node:fs";

function read(path) {
  return readFileSync(path, "utf8").replaceAll("\r\n", "\n");
}

const escape = (text) => text.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");

const version = JSON.parse(read("package.json")).version;
const problems = [];

// Plain numbers only: the Windows .msi installer can't carry a label such as
// 1.0.0-beta.1, and the file names latest.json is written from hold the version.
if (!/^\d+\.\d+\.\d+$/.test(version ?? "")) {
  problems.push(`package.json's version ${version} isn't plain numbers like 1.2.0`);
}

const lock = JSON.parse(read("package-lock.json"));
const cargo = read("Cargo.toml");
const workspace = cargo.match(/^\[workspace\.package\]\n((?:[^[].*\n|\n)*)/m)?.[1] ?? "";
const cargoLock = read("Cargo.lock");
const crate = (name) =>
  cargoLock.match(new RegExp(`^\\[\\[package\\]\\]\\nname = "${escape(name)}"\\nversion = "([^"]+)"`, "m"))?.[1];

const found = [
  ["package-lock.json", lock.version],
  ['package-lock.json (packages[""])', lock.packages?.[""]?.version],
  ["Cargo.toml ([workspace.package])", workspace.match(/^version\s*=\s*"([^"]+)"/m)?.[1]],
  ["Cargo.lock (syphra)", crate("syphra")],
  ["Cargo.lock (syphra-core)", crate("syphra-core")],
];
for (const [where, named] of found) {
  if (named !== version) problems.push(`${where} names ${named ?? "no version"}, package.json ${version}`);
}

const tag = process.argv[2];
if (tag) {
  if (tag !== `v${version}`) problems.push(`the tag ${tag} doesn't name package.json's version ${version}`);
  const changelog = read("CHANGELOG.md");
  const heading = changelog.match(new RegExp(`^## \\[${escape(version)}\\] - \\d{4}-\\d{2}-\\d{2}\\n`, "m"));
  if (!heading) {
    problems.push(`CHANGELOG.md has no "## [${version}] - <date>" heading`);
  } else {
    const rest = changelog.slice(heading.index + heading[0].length);
    const end = rest.search(/^## |^\[[^\]]+\]: /m);
    if (!(end === -1 ? rest : rest.slice(0, end)).trim()) {
      problems.push(`CHANGELOG.md's section for ${version} is empty`);
    }
  }
  if (!new RegExp(`^\\[${escape(version)}\\]: `, "m").test(changelog)) {
    problems.push(`CHANGELOG.md has no link for [${version}] at the bottom`);
  }
}

if (problems.length) {
  for (const problem of problems) console.error(`check-versions: ${problem}`);
  process.exit(1);
}
console.log(
  tag
    ? `Version ${version} everywhere, in the tag, and in CHANGELOG.md.`
    : `Version ${version} everywhere.`,
);
