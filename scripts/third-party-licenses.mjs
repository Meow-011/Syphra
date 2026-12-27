// Writes THIRD-PARTY-LICENSES.txt: the full license, with its copyright notices,
// of every library built into Syphra. Settings › Legal & privacy shows it.
//
//   npm run licenses              write the file again (after changing dependencies)
//   npm run licenses -- --check   fail if the file is out of date (CI)
//
// Rust: the crates compiled into the app for the release targets, from
// `cargo about` (settings in about.toml, which says which version to install).
// JavaScript and CSS: every npm package a production build of the interface
// puts into dist/, found with a Vite plugin.
// By hand: what isn't a package, kept in scripts/licenses/.

import { execFileSync } from "node:child_process";
import { mkdtempSync, readFileSync, readdirSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import { build } from "vite";

const root = resolve(dirname(fileURLToPath(import.meta.url)), "..");
const output = join(root, "THIRD-PARTY-LICENSES.txt");
const check = process.argv.includes("--check");
const rule = "-".repeat(79);

/** A text file, read as UTF-8, or as Latin-1 when it isn't (some older license files). */
function readText(path) {
  const bytes = readFileSync(path);
  try {
    return new TextDecoder("utf-8", { fatal: true }).decode(bytes);
  } catch {
    return new TextDecoder("latin1").decode(bytes);
  }
}

/** Line endings as git stores them, without trailing spaces or extra blank lines. */
function tidy(text) {
  return text
    .replace(/\r\n?/g, "\n")
    .split("\n")
    .map((line) => line.trimEnd())
    .join("\n")
    .replace(/\n{3,}/g, "\n\n")
    .trim();
}

/** License names for the SPDX identifiers npm packages give, as cargo-about writes them. */
const spdxNames = {
  "Apache-2.0": "Apache License 2.0",
  ISC: "ISC License",
  MIT: "MIT License",
  "OFL-1.1": "SIL Open Font License 1.1",
};

/** An npm package's license expression, in words. */
function licenseName(expression) {
  return expression
    .split(/\s+(OR|AND)\s+/)
    .map((part) => (part === "OR" ? "or" : part === "AND" ? "and" : (spdxNames[part.replace(/[()]/g, "")] ?? part)))
    .join(" ");
}

/** Wraps a list of names to 79 columns, indented by two spaces. */
function wrap(names) {
  const lines = [];
  let line = "";
  for (const name of names) {
    const next = line ? `${line}, ${name}` : name;
    if (line && next.length > 75) {
      lines.push(`  ${line},`);
      line = name;
    } else {
      line = next;
    }
  }
  if (line) lines.push(`  ${line}`);
  return lines.join("\n");
}

/** Words that tell each license's text apart, for the files cargo-about passes over. */
const markers = {
  MIT: /Permission is hereby granted, free of charge/i,
  "Apache-2.0": /Apache License,?\s+Version 2\.0/i,
  "BSD-3-Clause": /Redistribution and use in source and binary forms[\s\S]*Neither the name/i,
  "BSL-1.0": /Boost Software License/i,
  ISC: /Permission to use, copy, modify, and\/or distribute/i,
};

/**
 * The crate's own file for `id`. cargo-about reads only files named like LICENSE,
 * LICENSE-MIT or COPYING, so it misses license-mit (the windows crates) and
 * LICENSE_MIT (Tauri's plugins) and falls back on the license's standard text,
 * which has no copyright line.
 */
function ownLicenseFile(crate, id) {
  const marker = markers[id];
  if (!marker) return null;
  const dir = dirname(crate.manifest_path);
  for (const name of readdirSync(dir).sort()) {
    if (!/^(licen[cs]e|copying)/i.test(name)) continue;
    const text = readText(join(dir, name));
    if (marker.test(text)) return text;
  }
  return null;
}

/** The crates in the app, grouped by license text, from `cargo about`. */
function rustLicenses() {
  // Through a file: on Windows, cargo-about won't write to a pipe.
  const scratch = mkdtempSync(join(tmpdir(), "syphra-licenses-"));
  let about;
  try {
    const file = join(scratch, "about.json");
    execFileSync("cargo", ["about", "generate", "--format", "json", "--workspace", "--locked", "--fail", "-o", file], {
      cwd: root,
      stdio: ["ignore", "inherit", "inherit"],
    });
    about = JSON.parse(readFileSync(file, "utf8"));
  } finally {
    rmSync(scratch, { recursive: true, force: true });
  }
  const sections = [];
  for (const license of about.licenses) {
    const crates = license.used_by.map(({ crate }) => crate);
    if (license.source_path) {
      sections.push({ names: crates.map((c) => `${c.name} ${c.version}`), title: license.name, text: license.text });
      continue;
    }
    const standard = [];
    for (const crate of crates) {
      const text = ownLicenseFile(crate, license.id);
      if (text) sections.push({ names: [`${crate.name} ${crate.version}`], title: license.name, text });
      else standard.push(`${crate.name} ${crate.version}`);
    }
    if (standard.length) {
      sections.push({ names: standard, title: `${license.name} (standard text)`, text: license.text });
    }
  }
  return sections;
}

/** The npm packages a production build puts into dist/, with their license files. */
async function npmLicenses() {
  const ids = new Set();
  // No TAURI_ENV_PLATFORM, so the build targets Safari 15, the older of the two
  // engines: it carries every helper either build needs.
  await build({
    root,
    logLevel: "silent",
    build: { write: false },
    plugins: [
      {
        name: "syphra-third-party-licenses",
        transform(_code, id) {
          // CSS ends up in an asset of its own, so the chunks' modules don't show it.
          if (/\.css($|\?)/.test(id)) ids.add(id);
          return null;
        },
        generateBundle(_options, bundle) {
          for (const file of Object.values(bundle)) {
            if (file.type === "chunk") {
              for (const [id, module] of Object.entries(file.modules)) {
                if (module.renderedLength > 0) ids.add(id);
              }
            } else {
              for (const name of file.originalFileNames ?? []) ids.add(resolve(root, name));
            }
          }
        },
      },
    ],
  });

  const dirs = new Set();
  const helpers = new Set();
  for (const id of ids) {
    const path = id.replace(/^\0/, "").split("?")[0].replaceAll("\\", "/");
    const at = path.lastIndexOf("/node_modules/");
    if (at >= 0) {
      const parts = path.slice(at + "/node_modules/".length).split("/");
      const name = parts.slice(0, parts[0].startsWith("@") ? 2 : 1).join("/");
      dirs.add(`${path.slice(0, at)}/node_modules/${name}`);
    } else if (/^(vite|rolldown)\//.test(path)) {
      // Code the bundler adds itself, such as Vite's module preload polyfill.
      dirs.add(`${root.replaceAll("\\", "/")}/node_modules/${path.split("/")[0]}`);
    } else {
      // Helpers the compiler adds for older engines, from inside Rolldown.
      const helper = /^@oxc-project\+runtime@([^/]+)\//.exec(path);
      if (helper) helpers.add(helper[1]);
    }
  }

  const sections = [];
  for (const dir of [...dirs].sort()) {
    const pkg = JSON.parse(readFileSync(join(dir, "package.json"), "utf8"));
    let license = pkg.license ?? "";
    let files = readdirSync(dir)
      .filter((name) => /^(licen[cs]e|copying|notice)([-_.].*)?$/i.test(name))
      .sort();
    if (files.length === 0) throw new Error(`${pkg.name} has no license file in ${dir}`);
    // Offered under a choice that includes MIT: MIT, as for the crates (about.toml).
    const mit = files.filter((name) => /mit/i.test(name));
    if (/\bOR\b/.test(license) && /\bMIT\b/.test(license) && mit.length) {
      license = "MIT";
      files = mit;
    }
    const text = files
      // Vite lists the licenses of its own dependencies too; none of them is in dist/.
      .map((name) => tidy(readText(join(dir, name)).split(/^# Licenses of bundled dependencies/m)[0]))
      .join("\n\n");
    sections.push({ names: [`${pkg.name} ${pkg.version}`], title: licenseName(license), text });
  }
  for (const version of helpers) {
    sections.push({
      names: [`@oxc-project/runtime ${version} (helpers added by the bundler)`],
      title: "MIT License",
      text: readFileSync(join(root, "scripts/licenses/oxc-runtime.txt"), "utf8"),
    });
  }
  return sections;
}

/** Licenses that aren't in a package. */
function byHand() {
  return [
    {
      names: ["Lucide icons (shapes copied into Icon.svelte)"],
      title: "ISC License, with the MIT License for the shapes from Feather",
      text: readFileSync(join(root, "scripts/licenses/lucide.txt"), "utf8"),
    },
  ];
}

function render(sections) {
  // Sections with the same text become one, then they're sorted by license and name.
  const merged = new Map();
  for (const section of sections) {
    const text = tidy(section.text);
    const known = merged.get(text);
    if (known) known.names.push(...section.names);
    else merged.set(text, { title: section.title, text, names: [...section.names] });
  }
  const sorted = [...merged.values()]
    .map((section) => ({ ...section, names: [...new Set(section.names)].sort((a, b) => a.localeCompare(b, "en")) }))
    .sort((a, b) => a.title.localeCompare(b.title, "en") || a.names[0].localeCompare(b.names[0], "en"));

  const count = new Set(sorted.flatMap((section) => section.names)).size;
  const head = [
    "Third-party licenses",
    "====================",
    "",
    "Syphra is free software under the GNU General Public License, version 3 or",
    `later: see LICENSE. It's built with the ${count} libraries below, each under its`,
    "own license. Each license is given in full, with its copyright notices and",
    "the libraries that use it. Where a library's package includes no license",
    "file, the license's standard text is given, marked as such.",
    "",
    "The tools Syphra runs (yt-dlp, FFmpeg and Deno) aren't part of the app: see",
    "THIRD-PARTY-NOTICES.md.",
    "",
    "Written by scripts/third-party-licenses.mjs: run `npm run licenses` rather",
    "than editing it.",
  ].join("\n");
  const body = sorted.map((section) =>
    [rule, section.title, "", "Used by:", wrap(section.names), "", section.text].join("\n"),
  );
  return `${[head, ...body].join("\n\n")}\n`;
}

const text = render([...rustLicenses(), ...(await npmLicenses()), ...byHand()]);

if (check) {
  let current = "";
  try {
    current = readFileSync(output, "utf8").replace(/\r\n/g, "\n");
  } catch {
    // A missing file is out of date too.
  }
  if (current !== text) {
    const was = current.split("\n");
    const now = text.split("\n");
    let line = 0;
    while (line < now.length && was[line] === now[line]) line++;
    console.error("THIRD-PARTY-LICENSES.txt is out of date: run `npm run licenses` and commit it.");
    console.error(`First difference, line ${line + 1}:\n  committed: ${was[line] ?? "(end)"}\n  expected:  ${now[line] ?? "(end)"}`);
    process.exit(1);
  }
  console.log("THIRD-PARTY-LICENSES.txt is up to date.");
} else {
  writeFileSync(output, text);
  console.log(`Wrote THIRD-PARTY-LICENSES.txt: ${Math.round(Buffer.byteLength(text) / 1024)} KB.`);
}
