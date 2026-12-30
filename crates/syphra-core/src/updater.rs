//! The dependency manager: installs and updates yt-dlp, FFmpeg and Deno in Syphra's
//! own `bin/` folder from their official GitHub releases. FFmpeg comes from the
//! builds yt-dlp publishes, and on macOS, where yt-dlp publishes none, from
//! Jellyfin's.
//!
//! Every download is checked against the SHA-256 digest GitHub publishes for the
//! release asset (yt-dlp is also checked against its SHA2-256SUMS file) before
//! anything is unpacked. The new copy is unpacked in a staging folder inside `bin/`
//! and swapped in with renames, so a failed update leaves the old copy working.

use std::{
    collections::BTreeMap,
    io,
    path::{Path, PathBuf},
    sync::Once,
    time::{Duration, Instant},
};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use tokio::io::AsyncWriteExt;
use tokio_util::sync::CancellationToken;
use ts_rs::TS;

use crate::{
    PROGRESS_INTERVAL,
    deps::{DependencyReport, exe, ffmpeg_build_date, parse_semver, parse_ytdlp_version},
    error::{ErrorCode, SyphraError},
    fsutil::{self, random_id, rename_retry},
    process,
    time::{days_from_yyyymmdd, now_ms},
};

/// Largest download accepted (FFmpeg builds are ~100–200 MB).
const MAX_DOWNLOAD: f64 = 800.0 * 1024.0 * 1024.0;
const MANIFEST: &str = "syphra-tools.json";
/// FFmpeg snapshots appear daily; only builds this much newer count as an update.
const FFMPEG_UPDATE_DAYS: i64 = 60;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = crate::BINDINGS_DIR)]
pub enum Tool {
    YtDlp,
    Ffmpeg,
    Deno,
}

impl Tool {
    fn key(self) -> &'static str {
        match self {
            Self::YtDlp => "yt-dlp",
            Self::Ffmpeg => "ffmpeg",
            Self::Deno => "deno",
        }
    }

    fn release_url(self) -> &'static str {
        release_url_for(self, std::env::consts::OS)
    }

    /// Release assets for this OS and CPU, preferred first. A `*` in a name
    /// stands for the version number some projects put there.
    pub fn assets(self) -> &'static [&'static str] {
        assets_for(self, std::env::consts::OS, std::env::consts::ARCH)
    }
}

fn release_url_for(tool: Tool, os: &str) -> &'static str {
    match (tool, os) {
        (Tool::YtDlp, _) => "https://api.github.com/repos/yt-dlp/yt-dlp/releases/latest",
        // Jellyfin's portable builds: numbered releases, signed, and needing only the
        // libraries every Mac has.
        (Tool::Ffmpeg, "macos") => {
            "https://api.github.com/repos/jellyfin/jellyfin-ffmpeg/releases/latest"
        }
        // yt-dlp's FFmpeg builds (patched for yt-dlp), republished daily under "latest".
        (Tool::Ffmpeg, _) => {
            "https://api.github.com/repos/yt-dlp/FFmpeg-Builds/releases/tags/latest"
        }
        (Tool::Deno, _) => "https://api.github.com/repos/denoland/deno/releases/latest",
    }
}

fn assets_for(tool: Tool, os: &str, arch: &str) -> &'static [&'static str] {
    match (tool, os, arch) {
        // Unpacked ("onedir") builds start ~2 s faster per run than single-file ones.
        (Tool::YtDlp, "windows", "x86_64") => &["yt-dlp_win.zip", "yt-dlp.exe"],
        (Tool::YtDlp, "windows", "aarch64") => &["yt-dlp_win_arm64.zip", "yt-dlp_arm64.exe"],
        (Tool::YtDlp, "windows", "x86") => &["yt-dlp_win_x86.zip", "yt-dlp_x86.exe"],
        (Tool::YtDlp, "macos", _) => &["yt-dlp_macos.zip", "yt-dlp_macos"],
        (Tool::YtDlp, "linux", "x86_64") => &["yt-dlp_linux.zip", "yt-dlp_linux"],
        (Tool::YtDlp, "linux", "aarch64") => &["yt-dlp_linux_aarch64.zip", "yt-dlp_linux_aarch64"],
        (Tool::Ffmpeg, "windows", "x86_64") => &["ffmpeg-master-latest-win64-gpl-shared.zip"],
        (Tool::Ffmpeg, "windows", "aarch64") => &["ffmpeg-master-latest-winarm64-gpl-shared.zip"],
        (Tool::Ffmpeg, "linux", "x86_64") => &["ffmpeg-master-latest-linux64-gpl.tar.xz"],
        (Tool::Ffmpeg, "linux", "aarch64") => &["ffmpeg-master-latest-linuxarm64-gpl.tar.xz"],
        (Tool::Ffmpeg, "macos", "aarch64") => &["jellyfin-ffmpeg_*_portable_macarm64-gpl.tar.xz"],
        (Tool::Ffmpeg, "macos", "x86_64") => &["jellyfin-ffmpeg_*_portable_mac64-gpl.tar.xz"],
        (Tool::Deno, "windows", "x86_64") => &["deno-x86_64-pc-windows-msvc.zip"],
        (Tool::Deno, "windows", "aarch64") => &["deno-aarch64-pc-windows-msvc.zip"],
        (Tool::Deno, "macos", "x86_64") => &["deno-x86_64-apple-darwin.zip"],
        (Tool::Deno, "macos", "aarch64") => &["deno-aarch64-apple-darwin.zip"],
        (Tool::Deno, "linux", "x86_64") => &["deno-x86_64-unknown-linux-gnu.zip"],
        (Tool::Deno, "linux", "aarch64") => &["deno-aarch64-unknown-linux-gnu.zip"],
        _ => &[],
    }
}

/// Result of checking one tool for a newer release.
#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = crate::BINDINGS_DIR)]
pub struct ToolUpdate {
    pub tool: Tool,
    /// Version of the copy in use, if any.
    pub installed: Option<String>,
    /// Newest release: a version, or the build date of an FFmpeg snapshot.
    pub latest: Option<String>,
    /// Missing, or a newer release exists.
    pub update_available: bool,
    /// Syphra can install this tool on this OS and CPU.
    pub supported: bool,
    pub size_bytes: Option<f64>,
    /// Why the check failed (offline, GitHub rate limit...).
    pub error: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[serde(tag = "stage", rename_all = "camelCase")]
#[ts(export, export_to = crate::BINDINGS_DIR)]
pub enum InstallProgress {
    Downloading { received: f64, total: Option<f64> },
    Verifying,
    Extracting,
    Installing,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = crate::BINDINGS_DIR)]
pub struct InstalledTool {
    pub tool: Tool,
    /// Release tag (yt-dlp's FFmpeg snapshots: "latest" plus the asset date).
    pub version: String,
    pub asset: String,
    pub sha256: String,
    /// Milliseconds since the Unix epoch.
    pub installed_at: f64,
}

#[derive(Debug, Deserialize)]
struct Release {
    tag_name: String,
    assets: Vec<Asset>,
}

#[derive(Debug, Clone, Deserialize)]
struct Asset {
    name: String,
    browser_download_url: String,
    size: f64,
    digest: Option<String>,
    updated_at: Option<String>,
}

/// The client [`http_client`] makes, named for callers without a reqwest dependency.
pub type HttpClient = reqwest::Client;

/// HTTPS client for GitHub, through the user's proxy if one is set.
pub fn http_client(proxy: Option<&str>) -> Result<HttpClient, SyphraError> {
    client_builder(proxy)?
        .build()
        .map_err(|e| SyphraError::new(ErrorCode::Network, format!("cannot set up HTTPS: {e}")))
}

/// What every HTTPS client of Syphra's has: its name, time limits, and the
/// user's proxy if one is set. The pictures' client (images.rs) starts here too.
pub(crate) fn client_builder(proxy: Option<&str>) -> Result<reqwest::ClientBuilder, SyphraError> {
    static PROVIDER: Once = Once::new();
    // ring rather than aws-lc-rs: no C/NASM toolchain needed on any OS. Its missing
    // post-quantum key exchange matters little here: only public release files
    // are fetched, and their contents are checked against SHA-256 digests.
    #[allow(deprecated)]
    PROVIDER.call_once(|| {
        let _ = rustls::crypto::ring::default_provider().install_default();
    });
    let mut builder = reqwest::Client::builder()
        .user_agent(concat!("Syphra/", env!("CARGO_PKG_VERSION")))
        .connect_timeout(Duration::from_secs(20))
        .read_timeout(Duration::from_secs(60));
    if let Some(proxy) = proxy {
        let proxy = reqwest::Proxy::all(proxy)
            .map_err(|e| SyphraError::invalid_options(format!("invalid proxy: {e}")))?;
        builder = builder.proxy(proxy);
    }
    Ok(builder)
}

pub(crate) fn network_error(context: &str, e: reqwest::Error) -> SyphraError {
    let code = if e.is_timeout() {
        ErrorCode::Timeout
    } else {
        ErrorCode::Network
    };
    SyphraError::new(code, format!("{context}: {e}"))
}

async fn fetch_release(client: &reqwest::Client, tool: Tool) -> Result<Release, SyphraError> {
    let response = client
        .get(tool.release_url())
        .header("Accept", "application/vnd.github+json")
        .header("X-GitHub-Api-Version", "2022-11-28")
        .send()
        .await
        .map_err(|e| network_error("cannot reach GitHub", e))?;
    let status = response.status();
    if status.as_u16() == 403 || status.as_u16() == 429 {
        return Err(SyphraError::new(
            ErrorCode::Network,
            "GitHub's hourly request limit was reached; try again later",
        ));
    }
    if !status.is_success() {
        return Err(SyphraError::new(
            ErrorCode::Network,
            format!("GitHub answered {status} for {}", tool.key()),
        ));
    }
    let body = response
        .bytes()
        .await
        .map_err(|e| network_error("reading GitHub's answer failed", e))?;
    serde_json::from_slice(&body).map_err(|e| {
        SyphraError::new(
            ErrorCode::Unknown,
            format!("unexpected answer from GitHub: {e}"),
        )
    })
}

fn pick_asset<'a>(release: &'a Release, candidates: &[&str]) -> Option<&'a Asset> {
    candidates.iter().find_map(|pattern| {
        release
            .assets
            .iter()
            .find(|a| name_matches(pattern, &a.name))
    })
}

/// An asset's name against a candidate in which one `*` stands for any text.
fn name_matches(pattern: &str, name: &str) -> bool {
    match pattern.split_once('*') {
        Some((prefix, suffix)) => {
            name.len() >= prefix.len() + suffix.len()
                && name.starts_with(prefix)
                && name.ends_with(suffix)
        }
        None => name == pattern,
    }
}

/// `sha256:<64 hex digits>` → the hex digits, lower-case.
fn parse_digest(digest: Option<&str>, asset: &str) -> Result<String, SyphraError> {
    let hex = digest
        .and_then(|d| d.strip_prefix("sha256:"))
        .map(str::to_ascii_lowercase)
        .filter(|h| h.len() == 64 && h.chars().all(|c| c.is_ascii_hexdigit()));
    hex.ok_or_else(|| {
        SyphraError::new(
            ErrorCode::ChecksumMismatch,
            format!(
                "GitHub lists no SHA-256 digest for {asset}; refusing to install it unverified"
            ),
        )
    })
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// Check every tool against its latest release.
pub async fn check_updates(client: &reqwest::Client, report: &DependencyReport) -> Vec<ToolUpdate> {
    let installed = |tool: Tool| {
        let status = match tool {
            Tool::YtDlp => &report.yt_dlp,
            Tool::Ffmpeg => &report.ffmpeg,
            Tool::Deno => &report.deno,
        };
        status.version.clone().filter(|_| status.found)
    };
    let (a, b, c) = tokio::join!(
        check_one(client, Tool::YtDlp, installed(Tool::YtDlp)),
        check_one(client, Tool::Ffmpeg, installed(Tool::Ffmpeg)),
        check_one(client, Tool::Deno, installed(Tool::Deno)),
    );
    vec![a, b, c]
}

async fn check_one(client: &reqwest::Client, tool: Tool, installed: Option<String>) -> ToolUpdate {
    let mut out = ToolUpdate {
        tool,
        update_available: installed.is_none(),
        installed,
        latest: None,
        supported: !tool.assets().is_empty(),
        size_bytes: None,
        error: None,
    };
    if !out.supported {
        out.update_available = false;
        return out;
    }
    match fetch_release(client, tool).await {
        Ok(release) => {
            let asset = pick_asset(&release, tool.assets());
            out.size_bytes = asset.map(|a| a.size);
            out.latest = Some(latest_label(tool, &release, asset));
            if let Some(installed) = &out.installed {
                out.update_available = is_newer(tool, installed, &release, asset);
            }
        }
        Err(e) => out.error = Some(e.message),
    }
    out
}

fn asset_date(asset: Option<&Asset>) -> Option<&str> {
    asset?.updated_at.as_deref().and_then(|d| d.get(..10))
}

fn latest_label(tool: Tool, release: &Release, asset: Option<&Asset>) -> String {
    match tool {
        // Jellyfin's releases (macOS) are numbered: "v8.1.3-2" → "8.1.3-2".
        Tool::Ffmpeg if parse_semver(&release.tag_name).is_some() => {
            release.tag_name.trim_start_matches('v').to_owned()
        }
        // yt-dlp's snapshots all share the tag "latest": the date tells them apart.
        Tool::Ffmpeg => asset_date(asset).unwrap_or(&release.tag_name).to_owned(),
        Tool::Deno => release.tag_name.trim_start_matches('v').to_owned(),
        Tool::YtDlp => release.tag_name.clone(),
    }
}

fn is_newer(tool: Tool, installed: &str, release: &Release, asset: Option<&Asset>) -> bool {
    match tool {
        Tool::YtDlp => match (
            parse_ytdlp_version(installed),
            parse_ytdlp_version(&release.tag_name),
        ) {
            (Some(have), Some(latest)) => have < latest,
            _ => false,
        },
        Tool::Deno => match (parse_semver(installed), parse_semver(&release.tag_name)) {
            (Some(have), Some(latest)) => have < latest,
            _ => false,
        },
        // Jellyfin's builds (macOS) call themselves "8.1.3-Jellyfin": compare the
        // version with the release's ("v8.1.4-1").
        Tool::Ffmpeg if installed.to_ascii_lowercase().contains("jellyfin") => {
            match (parse_semver(installed), parse_semver(&release.tag_name)) {
                (Some(have), Some(latest)) => have < latest,
                _ => false,
            }
        }
        // Snapshots carry a build date. Release builds from a package manager carry
        // none: leave those alone.
        Tool::Ffmpeg => {
            let have = ffmpeg_build_date(installed).and_then(days_from_yyyymmdd);
            let latest = asset_date(asset)
                .and_then(|d| d.replace('-', "").parse::<u32>().ok())
                .and_then(days_from_yyyymmdd);
            matches!((have, latest), (Some(h), Some(l)) if l - h > FFMPEG_UPDATE_DAYS)
        }
    }
}

/// What [`sweep_leftovers`] did.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Swept {
    /// Leftovers deleted.
    pub removed: usize,
    /// Tools put back.
    pub restored: usize,
}

/// Delete what tool updates left in `bin_dir`: the staging folder of an install
/// Syphra was closed during, old copies that couldn't be deleted (a scanner
/// held them, say), and what was being deleted. An old copy whose tool is
/// missing (Syphra stopped between the two renames of [`swap_into`]) is the
/// only one left, and is put back instead: of two, the one set aside last. The
/// caller must keep installs from starting meanwhile (see
/// `ToolBox::sweep_leftovers`).
pub async fn sweep_leftovers(bin_dir: &Path) -> Swept {
    let mut swept = Swept::default();
    let Ok(mut entries) = tokio::fs::read_dir(bin_dir).await else {
        return swept;
    };
    let mut leftovers = Vec::new();
    while let Ok(Some(entry)) = entries.next_entry().await {
        let name = entry.file_name().to_string_lossy().into_owned();
        if [".staging-", ".old-", ".trash-"]
            .iter()
            .any(|prefix| name.starts_with(prefix))
        {
            let modified = entry.metadata().await.and_then(|m| m.modified()).ok();
            leftovers.push((name, entry.path(), modified));
        }
    }
    // The newest first.
    leftovers.sort_by_key(|(_, _, modified)| std::cmp::Reverse(*modified));
    for (name, path, _) in leftovers {
        let gone = match name.strip_prefix(".old-") {
            Some(rest) => {
                if let Some(tool) = set_aside_from(rest) {
                    let target = bin_dir.join(tool);
                    if tokio::fs::symlink_metadata(&target).await.is_err() {
                        match rename_retry(&path, &target).await {
                            Ok(()) => {
                                tracing::info!(tool, "put back a tool an update had set aside");
                                swept.restored += 1;
                            }
                            Err(e) => {
                                tracing::warn!(error = %e, path = %path.display(), "could not put back a tool an update had set aside");
                            }
                        }
                        continue;
                    }
                }
                discard_old(&path).await
            }
            None => remove_any(&path).await,
        };
        match gone {
            Ok(()) => swept.removed += 1,
            Err(e) => {
                tracing::warn!(error = %e, path = %path.display(), "could not delete what a tool update left")
            }
        }
    }
    swept
}

/// Delete an old copy of a tool, renamed `.trash-…` first: one deleted in part
/// is then never put back for its tool. One that can't be renamed is left
/// whole, for [`sweep_leftovers`] to try again.
async fn discard_old(old: &Path) -> io::Result<()> {
    let trash = old.with_file_name(format!(".trash-{}", random_id(8)));
    rename_retry(old, &trash).await?;
    remove_any(&trash).await
}

/// Delete a file, or a folder with all it holds.
async fn remove_any(path: &Path) -> io::Result<()> {
    match tokio::fs::symlink_metadata(path).await {
        Ok(meta) if meta.is_dir() => fsutil::remove_dir_all_retry(path).await,
        _ => tokio::fs::remove_file(path).await,
    }
}

/// Download, verify and install the latest release of `tool` into `bin_dir`.
/// The caller must hold exclusive use of the tools (see `ToolBox::try_exclusive`).
pub async fn install(
    client: &reqwest::Client,
    bin_dir: &Path,
    tool: Tool,
    on_progress: &(dyn Fn(InstallProgress) + Send + Sync),
    cancel: &CancellationToken,
) -> Result<InstalledTool, SyphraError> {
    let candidates = tool.assets();
    if candidates.is_empty() {
        return Err(SyphraError::new(
            ErrorCode::UnsupportedPlatform,
            format!(
                "no {} build for {}/{}",
                tool.key(),
                std::env::consts::OS,
                std::env::consts::ARCH
            ),
        ));
    }
    let release = fetch_release(client, tool).await?;
    let asset = pick_asset(&release, candidates).ok_or_else(|| {
        SyphraError::new(
            ErrorCode::UnsupportedPlatform,
            format!(
                "the latest {} release has no build for this system",
                tool.key()
            ),
        )
    })?;
    let sha256 = parse_digest(asset.digest.as_deref(), &asset.name)?;

    tokio::fs::create_dir_all(bin_dir)
        .await
        .map_err(|e| SyphraError::io("cannot create the tools folder", e))?;
    let staging = bin_dir.join(format!(".staging-{}", random_id(8)));
    let result: Result<InstalledTool, SyphraError> = async {
        tokio::fs::create_dir_all(&staging)
            .await
            .map_err(|e| SyphraError::io("cannot create a staging folder", e))?;
        let archive = staging.join(&asset.name);
        download_verified(client, asset, &archive, &sha256, on_progress, cancel).await?;
        if tool == Tool::YtDlp {
            cross_check_sums(client, &release, &asset.name, &sha256).await?;
        }
        on_progress(InstallProgress::Extracting);
        let unpacked = staging.join("unpacked");
        unpack(&archive, &unpacked).await?;
        on_progress(InstallProgress::Installing);
        place(tool, &unpacked, bin_dir)
            .await
            .map_err(|e| SyphraError::io("cannot put the new version in place", e))?;
        let installed = InstalledTool {
            tool,
            version: match tool {
                Tool::Ffmpeg if release.tag_name == "latest" => {
                    format!("latest ({})", asset_date(Some(asset)).unwrap_or("?"))
                }
                _ => release.tag_name.clone(),
            },
            asset: asset.name.clone(),
            sha256: sha256.clone(),
            installed_at: now_ms(),
        };
        if let Err(e) = record(bin_dir, &installed).await {
            tracing::warn!(error = %e, "could not update the tools manifest");
        }
        Ok(installed)
    }
    .await;
    let _ = fsutil::remove_dir_all_retry(&staging).await;
    match &result {
        Ok(t) => {
            tracing::info!(tool = tool.key(), version = %t.version, sha256 = %t.sha256, "tool installed")
        }
        Err(e) => {
            tracing::warn!(tool = tool.key(), code = ?e.code, message = %e.message, "tool install failed")
        }
    }
    result
}

async fn download_verified(
    client: &reqwest::Client,
    asset: &Asset,
    dest: &Path,
    sha256: &str,
    on_progress: &(dyn Fn(InstallProgress) + Send + Sync),
    cancel: &CancellationToken,
) -> Result<(), SyphraError> {
    let mut response = client
        .get(&asset.browser_download_url)
        .send()
        .await
        .map_err(|e| network_error("download failed", e))?;
    if !response.status().is_success() {
        return Err(SyphraError::new(
            ErrorCode::Network,
            format!("download failed: HTTP {}", response.status()),
        ));
    }
    let total = response
        .content_length()
        .map(|n| n as f64)
        .or(Some(asset.size).filter(|s| *s > 0.0));
    let mut file = tokio::fs::File::create(dest)
        .await
        .map_err(|e| SyphraError::io("cannot write the download", e))?;
    let mut hasher = Sha256::new();
    let mut received = 0.0;
    let mut last = Instant::now();
    on_progress(InstallProgress::Downloading { received, total });
    loop {
        let chunk = tokio::select! {
            chunk = response.chunk() => chunk.map_err(|e| network_error("download interrupted", e))?,
            () = cancel.cancelled() => {
                return Err(SyphraError::new(ErrorCode::Cancelled, "cancelled"));
            }
        };
        let Some(chunk) = chunk else { break };
        received += chunk.len() as f64;
        if received > MAX_DOWNLOAD {
            return Err(SyphraError::new(
                ErrorCode::Unknown,
                "the download is unexpectedly large",
            ));
        }
        hasher.update(&chunk);
        file.write_all(&chunk)
            .await
            .map_err(|e| SyphraError::io("cannot write the download", e))?;
        if last.elapsed() >= PROGRESS_INTERVAL {
            last = Instant::now();
            on_progress(InstallProgress::Downloading { received, total });
        }
    }
    file.flush()
        .await
        .map_err(|e| SyphraError::io("cannot write the download", e))?;
    drop(file);
    on_progress(InstallProgress::Verifying);
    let got = hex(&hasher.finalize());
    if got != sha256 {
        return Err(SyphraError::new(
            ErrorCode::ChecksumMismatch,
            format!("{}: expected SHA-256 {sha256}, got {got}", asset.name),
        ));
    }
    Ok(())
}

/// yt-dlp also publishes SHA2-256SUMS; its entry must agree with GitHub's digest.
async fn cross_check_sums(
    client: &reqwest::Client,
    release: &Release,
    name: &str,
    sha256: &str,
) -> Result<(), SyphraError> {
    let Some(sums) = release.assets.iter().find(|a| a.name == "SHA2-256SUMS") else {
        return Ok(());
    };
    let text = client
        .get(&sums.browser_download_url)
        .send()
        .await
        .map_err(|e| network_error("cannot download SHA2-256SUMS", e))?
        .text()
        .await
        .map_err(|e| network_error("cannot read SHA2-256SUMS", e))?;
    match sums_entry(&text, name) {
        Some(listed) if listed == sha256 => Ok(()),
        _ => Err(SyphraError::new(
            ErrorCode::ChecksumMismatch,
            format!("{name} does not match yt-dlp's SHA2-256SUMS"),
        )),
    }
}

/// `<hex>  <name>` (or `<hex> *<name>`) → the hex for `name`.
fn sums_entry(text: &str, name: &str) -> Option<String> {
    text.lines().find_map(|line| {
        let (hash, file) = line.trim().split_once(char::is_whitespace)?;
        (file.trim().trim_start_matches('*') == name).then(|| hash.to_ascii_lowercase())
    })
}

async fn unpack(archive: &Path, dest: &Path) -> Result<(), SyphraError> {
    tokio::fs::create_dir_all(dest)
        .await
        .map_err(|e| SyphraError::io("cannot create a staging folder", e))?;
    let name = archive
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    if name.ends_with(".zip") {
        let (archive, dest) = (archive.to_path_buf(), dest.to_path_buf());
        tokio::task::spawn_blocking(move || -> Result<(), String> {
            let file = std::fs::File::open(&archive).map_err(|e| e.to_string())?;
            let mut zip = zip::ZipArchive::new(file).map_err(|e| e.to_string())?;
            // `extract` skips entries whose paths would leave `dest`.
            zip.extract(&dest).map_err(|e| e.to_string())
        })
        .await
        .map_err(|e| SyphraError::new(ErrorCode::Unknown, e.to_string()))?
        .map_err(|e| SyphraError::new(ErrorCode::FileSystem, format!("cannot unpack {name}: {e}")))
    } else if name.ends_with(".tar.xz") {
        // FFmpeg for Linux and macOS: both systems' tar unpack xz.
        let args = ["-xJf".into(), archive.into(), "-C".into(), dest.into()];
        let none = process::ChildEnv::default();
        let out = process::run_capture(Path::new(TAR), &args, &none, Duration::from_secs(600))
            .await
            .map_err(|e| {
                SyphraError::new(ErrorCode::DependencyMissing, format!("cannot run tar: {e}"))
            })?;
        if out.status.success() {
            Ok(())
        } else {
            Err(SyphraError::new(
                ErrorCode::FileSystem,
                format!("cannot unpack {name}: {}", out.stderr.join(" ")),
            ))
        }
    } else {
        // A single executable.
        tokio::fs::copy(archive, dest.join(&name))
            .await
            .map(drop)
            .map_err(|e| SyphraError::io("cannot copy the download", e))
    }
}

/// The system's tar. macOS's own copy is named in full, so nothing earlier on
/// `PATH` stands in for it.
const TAR: &str = if cfg!(target_os = "macos") {
    "/usr/bin/tar"
} else {
    "tar"
};

/// First file under `dir` (breadth-first) whose name satisfies `matches`.
fn find_file(dir: &Path, matches: &dyn Fn(&str) -> bool) -> Option<PathBuf> {
    let mut queue = vec![dir.to_path_buf()];
    while !queue.is_empty() {
        let mut next = Vec::new();
        for d in queue {
            let Ok(entries) = std::fs::read_dir(&d) else {
                continue;
            };
            let mut entries: Vec<_> = entries.filter_map(Result::ok).collect();
            entries.sort_by_key(|e| e.file_name());
            for entry in entries {
                let path = entry.path();
                if path.is_dir() {
                    next.push(path);
                } else if matches(&entry.file_name().to_string_lossy()) {
                    return Some(path);
                }
            }
        }
        queue = next;
    }
    None
}

fn is_ytdlp_binary(name: &str) -> bool {
    if cfg!(windows) {
        name.starts_with("yt-dlp") && name.ends_with(".exe")
    } else {
        name.starts_with("yt-dlp") && !name.contains('.')
    }
}

#[cfg(unix)]
fn make_executable(path: &Path) -> io::Result<()> {
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755))
}

#[cfg(not(unix))]
fn make_executable(_path: &Path) -> io::Result<()> {
    Ok(())
}

async fn place(tool: Tool, unpacked: &Path, bin_dir: &Path) -> io::Result<()> {
    let not_found = |what: &str| {
        io::Error::new(
            io::ErrorKind::NotFound,
            format!("{what} not found in the download"),
        )
    };
    match tool {
        Tool::YtDlp => {
            let binary =
                find_file(unpacked, &is_ytdlp_binary).ok_or_else(|| not_found("yt-dlp"))?;
            let payload = binary.parent().unwrap_or(unpacked).to_path_buf();
            let target_binary = payload.join(exe("yt-dlp"));
            if binary != target_binary {
                std::fs::rename(&binary, &target_binary)?;
            }
            make_executable(&target_binary)?;
            swap_into(&payload, &bin_dir.join("yt-dlp")).await?;
            // An older single-file copy would shadow nothing but waste space.
            let _ = tokio::fs::remove_file(bin_dir.join(exe("yt-dlp"))).await;
        }
        Tool::Ffmpeg => {
            let ffmpeg =
                find_file(unpacked, &|n| n == exe("ffmpeg")).ok_or_else(|| not_found("ffmpeg"))?;
            let payload = ffmpeg.parent().unwrap_or(unpacked).to_path_buf();
            if !payload.join(exe("ffprobe")).is_file() {
                return Err(not_found("ffprobe"));
            }
            let _ = std::fs::remove_file(payload.join(exe("ffplay")));
            for name in ["ffmpeg", "ffprobe"] {
                make_executable(&payload.join(exe(name)))?;
            }
            swap_into(&payload, &bin_dir.join("ffmpeg")).await?;
        }
        Tool::Deno => {
            let deno =
                find_file(unpacked, &|n| n == exe("deno")).ok_or_else(|| not_found("deno"))?;
            make_executable(&deno)?;
            swap_into(&deno, &bin_dir.join(exe("deno"))).await?;
        }
    }
    Ok(())
}

/// The tool an old copy was set aside from by [`swap_into`]: `yt-dlp.exe` for
/// `yt-dlp.exe-1a2b3c4d` (its name after `.old-`).
fn set_aside_from(rest: &str) -> Option<&str> {
    let (tool, id) = rest.rsplit_once('-')?;
    (!tool.is_empty() && id.len() == 8 && id.bytes().all(|b| b.is_ascii_hexdigit())).then_some(tool)
}

/// Replace `target` (file or folder) with `new` using renames; the old copy is
/// restored if the swap fails.
async fn swap_into(new: &Path, target: &Path) -> io::Result<()> {
    let name = target
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let backup = target.with_file_name(format!(".old-{name}-{}", random_id(8)));
    let had_old = tokio::fs::symlink_metadata(target).await.is_ok();
    if had_old {
        rename_retry(target, &backup).await?;
    }
    if let Err(e) = rename_retry(new, target).await {
        if had_old {
            let _ = rename_retry(&backup, target).await;
        }
        return Err(e);
    }
    if had_old && let Err(e) = discard_old(&backup).await {
        tracing::warn!(error = %e, path = %backup.display(), "could not delete the old copy");
    }
    Ok(())
}

/// Keep a record of what was installed and its checksum (`bin/syphra-tools.json`).
async fn record(bin_dir: &Path, installed: &InstalledTool) -> io::Result<()> {
    let path = bin_dir.join(MANIFEST);
    let mut manifest: BTreeMap<String, InstalledTool> = match tokio::fs::read(&path).await {
        Ok(bytes) => serde_json::from_slice(&bytes).unwrap_or_default(),
        Err(_) => BTreeMap::new(),
    };
    manifest.insert(installed.tool.key().to_owned(), installed.clone());
    let json = serde_json::to_vec_pretty(&manifest).map_err(io::Error::other)?;
    let tmp = path.with_extension("json.tmp");
    tokio::fs::write(&tmp, json).await?;
    tokio::fs::rename(&tmp, &path).await
}

#[cfg(test)]
mod tests {
    use super::*;

    fn release(tag: &str, assets: &[(&str, Option<&str>)]) -> Release {
        Release {
            tag_name: tag.into(),
            assets: assets
                .iter()
                .map(|(name, date)| Asset {
                    name: (*name).into(),
                    browser_download_url: format!("https://example.com/{name}"),
                    size: 10.0,
                    digest: Some(format!("sha256:{}", "ab".repeat(32))),
                    updated_at: date.map(str::to_owned),
                })
                .collect(),
        }
    }

    #[test]
    fn every_desktop_platform_gets_every_tool() {
        for (os, arch) in [
            ("windows", "x86_64"),
            ("windows", "aarch64"),
            ("macos", "aarch64"),
            ("macos", "x86_64"),
            ("linux", "x86_64"),
            ("linux", "aarch64"),
        ] {
            for tool in [Tool::YtDlp, Tool::Ffmpeg, Tool::Deno] {
                assert!(
                    !assets_for(tool, os, arch).is_empty(),
                    "{tool:?} {os}/{arch}"
                );
            }
        }
        assert!(release_url_for(Tool::Ffmpeg, "macos").contains("/jellyfin/jellyfin-ffmpeg/"));
        for os in ["windows", "linux"] {
            assert!(release_url_for(Tool::Ffmpeg, os).contains("/yt-dlp/FFmpeg-Builds/"));
        }
    }

    #[test]
    fn matches_names_with_a_version_in_them() {
        let r = release(
            "v8.1.3-2",
            &[
                ("jellyfin-ffmpeg_8.1.3-2_portable_linux64-gpl.tar.xz", None),
                ("jellyfin-ffmpeg_8.1.3-2_portable_macarm64-gpl.tar.xz", None),
                ("jellyfin-ffmpeg_8.1.3-2_portable_mac64-gpl.tar.xz", None),
                ("jellyfin-ffmpeg_8.1.3-2_portable_win64-clang-gpl.zip", None),
            ],
        );
        let arm = pick_asset(&r, assets_for(Tool::Ffmpeg, "macos", "aarch64")).unwrap();
        assert_eq!(
            arm.name,
            "jellyfin-ffmpeg_8.1.3-2_portable_macarm64-gpl.tar.xz"
        );
        let intel = pick_asset(&r, assets_for(Tool::Ffmpeg, "macos", "x86_64")).unwrap();
        assert_eq!(
            intel.name,
            "jellyfin-ffmpeg_8.1.3-2_portable_mac64-gpl.tar.xz"
        );

        assert!(name_matches("a_*_b.zip", "a_1.0_b.zip"));
        assert!(
            !name_matches("a_*_b.zip", "a_b.zip"),
            "prefix and suffix may not overlap"
        );
        assert!(!name_matches("a_*_b.zip", "a_1.0_b.zip.sig"));
        assert!(name_matches("exact.zip", "exact.zip"));
        assert!(!name_matches("exact.zip", "exact.zip2"));
    }

    #[test]
    fn picks_the_preferred_asset_and_parses_digests() {
        let r = release(
            "2026.12.12",
            &[("yt-dlp.exe", None), ("yt-dlp_win.zip", None)],
        );
        let picked = pick_asset(&r, &["yt-dlp_win.zip", "yt-dlp.exe"]).unwrap();
        assert_eq!(picked.name, "yt-dlp_win.zip");
        assert!(pick_asset(&r, &["yt-dlp_macos"]).is_none());

        assert_eq!(
            parse_digest(Some(&format!("sha256:{}", "AB".repeat(32))), "x").unwrap(),
            "ab".repeat(32)
        );
        for bad in [None, Some("md5:abc"), Some("sha256:xyz")] {
            let err = parse_digest(bad, "x").unwrap_err();
            assert_eq!(err.code, ErrorCode::ChecksumMismatch);
        }
        let sums = format!(
            "{}  yt-dlp.exe\n{} *yt-dlp_win.zip\n",
            "11".repeat(32),
            "22".repeat(32)
        );
        assert_eq!(sums_entry(&sums, "yt-dlp_win.zip"), Some("22".repeat(32)));
        assert_eq!(sums_entry(&sums, "nope"), None);
    }

    #[test]
    fn decides_what_counts_as_newer() {
        let r = release("2026.12.12", &[]);
        assert!(is_newer(Tool::YtDlp, "2026.11.30", &r, None));
        assert!(!is_newer(Tool::YtDlp, "2026.12.12", &r, None));
        assert!(!is_newer(Tool::YtDlp, "2026.12.12.232813", &r, None));

        let r = release("v2.10.0", &[]);
        assert!(is_newer(Tool::Deno, "2.9.10", &r, None));
        assert!(!is_newer(Tool::Deno, "2.10.0", &r, None));

        let r = release("latest", &[("ff.zip", Some("2027-03-01T05:00:00Z"))]);
        let asset = r.assets.first();
        assert!(is_newer(Tool::Ffmpeg, "N-1-gabc-20261224", &r, asset));
        assert!(!is_newer(Tool::Ffmpeg, "N-1-gabc-20270201", &r, asset));
        assert!(!is_newer(Tool::Ffmpeg, "7.1.1", &r, asset));
        assert_eq!(latest_label(Tool::Ffmpeg, &r, asset), "2027-03-01");

        // Jellyfin's numbered releases (macOS).
        let r = release("v8.1.4-1", &[("ff.tar.xz", Some("2027-03-01T05:00:00Z"))]);
        let asset = r.assets.first();
        assert!(is_newer(Tool::Ffmpeg, "8.1.3-Jellyfin", &r, asset));
        assert!(!is_newer(Tool::Ffmpeg, "8.1.4-Jellyfin", &r, asset));
        assert!(!is_newer(Tool::Ffmpeg, "9.0.0-Jellyfin", &r, asset));
        // A copy from Homebrew is left alone.
        assert!(!is_newer(Tool::Ffmpeg, "7.1.1", &r, asset));
        assert_eq!(latest_label(Tool::Ffmpeg, &r, asset), "8.1.4-1");
    }

    #[tokio::test]
    async fn leftovers_of_updates_are_swept() {
        let tmp = tempfile::tempdir().unwrap();
        let bin = tmp.path().join("bin");
        std::fs::create_dir_all(bin.join(".staging-1a2b3c4d").join("unpacked")).unwrap();
        std::fs::write(bin.join(".staging-1a2b3c4d").join("yt-dlp.zip"), b"zip").unwrap();
        std::fs::create_dir_all(bin.join(".old-yt-dlp-0f0f0f0f")).unwrap();
        std::fs::write(bin.join(".old-deno.exe-12345678"), b"old").unwrap();
        std::fs::create_dir_all(bin.join("yt-dlp")).unwrap();
        std::fs::write(bin.join("deno.exe"), b"new").unwrap();
        // Stopped between an update's two renames: the old copy is all there is.
        std::fs::create_dir_all(bin.join(".old-ffmpeg-9abcdef0").join("bin")).unwrap();
        std::fs::write(bin.join(MANIFEST), b"{}").unwrap();
        let swept = Swept {
            removed: 3,
            restored: 1,
        };
        assert_eq!(sweep_leftovers(&bin).await, swept);
        let left = || {
            let mut left: Vec<String> = std::fs::read_dir(&bin)
                .unwrap()
                .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
                .collect();
            left.sort();
            left
        };
        assert_eq!(left(), ["deno.exe", "ffmpeg", MANIFEST, "yt-dlp"]);
        assert_eq!(std::fs::read(bin.join("deno.exe")).unwrap(), b"new");
        assert!(bin.join("ffmpeg").join("bin").is_dir());
        assert_eq!(
            sweep_leftovers(&tmp.path().join("none")).await,
            Swept::default()
        );

        // Two old copies of a missing tool: the one set aside last goes back.
        // What was being deleted never does.
        std::fs::remove_file(bin.join("deno.exe")).unwrap();
        let day = |d: u64| std::time::UNIX_EPOCH + Duration::from_secs(1_790_000_000 + d * 86_400);
        for (id, body, d) in [("11111111", "older", 1), ("22222222", "newer", 2)] {
            let old = bin.join(format!(".old-deno.exe-{id}"));
            std::fs::write(&old, body).unwrap();
            let file = std::fs::File::options().write(true).open(&old).unwrap();
            file.set_modified(day(d)).unwrap();
        }
        std::fs::write(bin.join(".trash-33333333"), b"half").unwrap();
        let swept = Swept {
            removed: 2,
            restored: 1,
        };
        assert_eq!(sweep_leftovers(&bin).await, swept);
        assert_eq!(std::fs::read(bin.join("deno.exe")).unwrap(), b"newer");
        assert_eq!(left(), ["deno.exe", "ffmpeg", MANIFEST, "yt-dlp"]);
        assert_eq!(set_aside_from("yt-dlp.exe-1a2b3c4d"), Some("yt-dlp.exe"));
        assert_eq!(set_aside_from("yt-dlp"), None);
        assert_eq!(set_aside_from("-1a2b3c4d"), None);
    }

    #[tokio::test]
    async fn places_onedir_builds_and_swaps_atomically() {
        let tmp = tempfile::tempdir().unwrap();
        let bin = tmp.path().join("bin");
        std::fs::create_dir_all(bin.join("yt-dlp")).unwrap();
        std::fs::write(bin.join("yt-dlp").join("old.txt"), b"old").unwrap();

        // A onedir build named like the macOS one, inside a top-level folder.
        let unpacked = tmp.path().join("unpacked");
        let dir = unpacked.join("yt-dlp_build");
        std::fs::create_dir_all(dir.join("_internal")).unwrap();
        let built = if cfg!(windows) {
            "yt-dlp_macos.exe"
        } else {
            "yt-dlp_macos"
        };
        std::fs::write(dir.join(built), b"binary").unwrap();
        std::fs::write(dir.join("_internal").join("lib.dat"), b"lib").unwrap();

        place(Tool::YtDlp, &unpacked, &bin).await.unwrap();
        let installed = bin.join("yt-dlp");
        assert_eq!(
            std::fs::read(installed.join(exe("yt-dlp"))).unwrap(),
            b"binary"
        );
        assert!(installed.join("_internal").join("lib.dat").is_file());
        assert!(
            !installed.join("old.txt").exists(),
            "the old copy is replaced"
        );
        let leftovers: Vec<_> = std::fs::read_dir(&bin)
            .unwrap()
            .filter_map(Result::ok)
            .filter(|e| e.file_name().to_string_lossy().starts_with(".old-"))
            .collect();
        assert!(leftovers.is_empty());

        // FFmpeg needs ffprobe next to ffmpeg; ffplay is dropped.
        let unpacked = tmp.path().join("ff");
        let dir = unpacked.join("ffmpeg-master").join("bin");
        std::fs::create_dir_all(&dir).unwrap();
        for name in ["ffmpeg", "ffprobe", "ffplay"] {
            std::fs::write(dir.join(exe(name)), name).unwrap();
        }
        place(Tool::Ffmpeg, &unpacked, &bin).await.unwrap();
        assert!(bin.join("ffmpeg").join(exe("ffprobe")).is_file());
        assert!(!bin.join("ffmpeg").join(exe("ffplay")).exists());
    }

    /// FFmpeg for Linux and macOS comes as .tar.xz, unpacked by the system's tar.
    #[cfg(unix)]
    #[tokio::test]
    async fn unpacks_tar_xz_archives() {
        let tmp = tempfile::tempdir().unwrap();
        let src = tmp.path().join("src");
        std::fs::create_dir_all(&src).unwrap();
        for name in ["ffmpeg", "ffprobe"] {
            std::fs::write(src.join(name), name).unwrap();
        }
        let archive = tmp.path().join("ff.tar.xz");
        let made = std::process::Command::new(TAR)
            .arg("-cJf")
            .arg(&archive)
            .arg("-C")
            .arg(&src)
            .args(["ffmpeg", "ffprobe"])
            .status()
            .unwrap();
        assert!(made.success());

        let dest = tmp.path().join("out");
        unpack(&archive, &dest).await.unwrap();
        assert_eq!(std::fs::read(dest.join("ffmpeg")).unwrap(), b"ffmpeg");
        assert!(dest.join("ffprobe").is_file());

        // Jellyfin's archives hold the two programs at the top: they become bin/ffmpeg/.
        // install() makes the tools folder before it places anything; so does this.
        let bin = tmp.path().join("bin");
        std::fs::create_dir_all(&bin).unwrap();
        place(Tool::Ffmpeg, &dest, &bin).await.unwrap();
        assert!(bin.join("ffmpeg").join("ffmpeg").is_file());
        assert!(bin.join("ffmpeg").join("ffprobe").is_file());
    }

    #[tokio::test]
    async fn unpacks_zip_archives_safely() {
        let tmp = tempfile::tempdir().unwrap();
        let archive = tmp.path().join("t.zip");
        {
            let file = std::fs::File::create(&archive).unwrap();
            let mut zip = zip::ZipWriter::new(file);
            let opts = zip::write::SimpleFileOptions::default();
            zip.start_file("deno.exe", opts).unwrap();
            std::io::Write::write_all(&mut zip, b"x").unwrap();
            zip.start_file("../escape.txt", opts).unwrap();
            std::io::Write::write_all(&mut zip, b"x").unwrap();
            zip.finish().unwrap();
        }
        let dest = tmp.path().join("out");
        // Either the bad entry is skipped or the whole archive is refused; nothing
        // may land outside `dest`.
        let _ = unpack(&archive, &dest).await;
        assert!(!tmp.path().join("escape.txt").exists());
    }
}
