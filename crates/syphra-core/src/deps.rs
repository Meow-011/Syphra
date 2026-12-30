//! Locating and versioning the external tools Syphra drives.
//!
//! Lookup order: Syphra's own `bin/` directory first (where the dependency manager
//! installs verified copies), then the system `PATH`, then the usual install
//! folders (apps started from the macOS Dock don't get the shell's `PATH`, so
//! Homebrew's folder has to be checked by name).

use std::{
    ffi::OsString,
    path::{Path, PathBuf},
    sync::Arc,
    time::Duration,
};

use serde::Serialize;
use tokio::sync::{Mutex, OwnedRwLockReadGuard, OwnedRwLockWriteGuard, RwLock};
use ts_rs::TS;

use crate::{
    error::{ErrorCode, SyphraError},
    process,
};

/// Oldest yt-dlp release Syphra supports: the first one using an external JS runtime
/// (Deno) for YouTube, which is also when `--js-runtimes` appeared.
pub const MIN_YTDLP: (u32, u32, u32) = (2025, 11, 12);

const VERSION_TIMEOUT: Duration = Duration::from_secs(30);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = crate::BINDINGS_DIR)]
pub enum ToolSource {
    /// Syphra's own `bin/` directory.
    App,
    /// Found on the system `PATH`.
    System,
}

#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = crate::BINDINGS_DIR)]
pub struct ToolStatus {
    pub name: String,
    pub found: bool,
    pub path: Option<String>,
    pub version: Option<String>,
    pub source: Option<ToolSource>,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = crate::BINDINGS_DIR)]
pub struct DependencyReport {
    pub yt_dlp: ToolStatus,
    pub ffmpeg: ToolStatus,
    pub ffprobe: ToolStatus,
    pub deno: ToolStatus,
    /// yt-dlp is older than [`MIN_YTDLP`].
    pub yt_dlp_outdated: bool,
    /// yt-dlp runs and ffmpeg/ffprobe are present: downloads can start.
    pub ready: bool,
    /// Where Syphra looks for its own copies of the tools.
    pub bin_dir: String,
}

/// Resolved tool locations used to build yt-dlp command lines.
#[derive(Debug, Clone)]
pub struct Toolchain {
    pub yt_dlp: PathBuf,
    /// Directory containing ffmpeg and ffprobe, passed as `--ffmpeg-location`.
    pub ffmpeg_dir: Option<PathBuf>,
    /// Deno binary, passed as `--js-runtimes deno:<path>`.
    pub deno: Option<PathBuf>,
}

/// The detected tools, cached, plus a lock that keeps them from being replaced
/// while a download or probe runs them (Windows can't overwrite a running exe).
pub struct ToolBox {
    bin_dir: PathBuf,
    cache: Mutex<Option<(DependencyReport, Option<Toolchain>)>>,
    in_use: Arc<RwLock<()>>,
}

impl ToolBox {
    pub fn new(bin_dir: PathBuf) -> Self {
        Self {
            bin_dir,
            cache: Mutex::new(None),
            in_use: Arc::new(RwLock::new(())),
        }
    }

    pub fn bin_dir(&self) -> &Path {
        &self.bin_dir
    }

    /// Detect the tools again (after installing or updating one).
    pub async fn refresh(&self) -> DependencyReport {
        let mut cache = self.cache.lock().await;
        let detected = inspect(&self.bin_dir).await;
        let report = detected.0.clone();
        *cache = Some(detected);
        report
    }

    /// The last detection result, detecting on first use.
    pub async fn report(&self) -> DependencyReport {
        let mut cache = self.cache.lock().await;
        match cache.as_ref() {
            Some((report, _)) => report.clone(),
            None => {
                let detected = inspect(&self.bin_dir).await;
                let report = detected.0.clone();
                *cache = Some(detected);
                report
            }
        }
    }

    /// The detected tools. While yt-dlp is missing, every call looks again, so a
    /// copy installed in the meantime (say, with a package manager) is picked up.
    async fn toolchain(&self) -> Result<Toolchain, SyphraError> {
        let mut cache = self.cache.lock().await;
        if cache.as_ref().is_none_or(|(_, tools)| tools.is_none()) {
            *cache = Some(inspect(&self.bin_dir).await);
        }
        cache
            .as_ref()
            .and_then(|(_, tools)| tools.clone())
            .ok_or_else(|| SyphraError::new(ErrorCode::DependencyMissing, "yt-dlp was not found"))
    }

    /// The tools plus a guard to hold while running them. Waits while an update
    /// is replacing them.
    pub async fn acquire(&self) -> Result<(Toolchain, OwnedRwLockReadGuard<()>), SyphraError> {
        let guard = self.in_use.clone().read_owned().await;
        Ok((self.toolchain().await?, guard))
    }

    /// Exclusive access for replacing the tools; `None` while any are in use.
    pub fn try_exclusive(&self) -> Option<OwnedRwLockWriteGuard<()>> {
        self.in_use.clone().try_write_owned().ok()
    }

    /// Delete what tool updates left behind, and put back a tool one set aside
    /// ([`crate::updater::sweep_leftovers`]). It waits for an install under way,
    /// and keeps one from starting meanwhile, but not downloads: they run the
    /// tools in their places, never what is swept. Returns how many leftovers
    /// went.
    pub async fn sweep_leftovers(&self) -> usize {
        let _no_install = self.in_use.clone().read_owned().await;
        let swept = crate::updater::sweep_leftovers(&self.bin_dir).await;
        if swept.restored > 0 {
            // Looked for without it, maybe.
            self.refresh().await;
        }
        swept.removed
    }
}

/// Find every tool, query versions concurrently, and build a [`Toolchain`] if usable.
pub async fn inspect(bin_dir: &Path) -> (DependencyReport, Option<Toolchain>) {
    // Prefer the unpacked "onedir" build (bin/yt-dlp/yt-dlp.exe): the single-file
    // build unpacks itself to a temp folder on every run, which costs ~2 s per call.
    let yt_dlp = locate(bin_dir, &["yt-dlp/yt-dlp", "yt-dlp"], "yt-dlp");
    let ffmpeg = locate(bin_dir, &["ffmpeg/ffmpeg", "ffmpeg"], "ffmpeg");
    let ffprobe = ffmpeg
        .as_ref()
        .and_then(|(path, source)| sibling(path, "ffprobe").map(|p| (p, *source)))
        .or_else(|| locate(bin_dir, &["ffmpeg/ffprobe", "ffprobe"], "ffprobe"));
    let deno = locate(bin_dir, &["deno"], "deno");

    let (yt_ver, ff_ver, deno_ver) = tokio::join!(
        version_of(yt_dlp.as_ref(), &["--version"], |out| first_token(out, 0)),
        version_of(ffmpeg.as_ref(), &["-hide_banner", "-version"], |out| {
            first_token(out, 2)
        }),
        version_of(deno.as_ref(), &["--version"], |out| first_token(out, 1)),
    );

    let yt_status = status("yt-dlp", yt_dlp.as_ref(), yt_ver);
    let ff_status = status("ffmpeg", ffmpeg.as_ref(), ff_ver);
    let probe_status = status("ffprobe", ffprobe.as_ref(), Ok(None));
    let deno_status = status("deno", deno.as_ref(), deno_ver);

    let yt_dlp_outdated = yt_status
        .version
        .as_deref()
        .and_then(parse_ytdlp_version)
        .is_some_and(|v| v < MIN_YTDLP);
    let yt_runs = yt_status.found && yt_status.error.is_none();
    let ready = yt_runs && ff_status.found && probe_status.found;

    let toolchain = yt_runs.then(|| Toolchain {
        yt_dlp: yt_dlp.clone().map(|(p, _)| p).unwrap_or_default(),
        ffmpeg_dir: ffmpeg
            .as_ref()
            .and_then(|(p, _)| p.parent().map(Path::to_path_buf)),
        // Older yt-dlp builds don't know --js-runtimes; passing it would fail every run.
        deno: deno
            .as_ref()
            .filter(|_| !yt_dlp_outdated && deno_status.error.is_none())
            .map(|(p, _)| p.clone()),
    });

    let report = DependencyReport {
        yt_dlp: yt_status,
        ffmpeg: ff_status,
        ffprobe: probe_status,
        deno: deno_status,
        yt_dlp_outdated,
        ready,
        bin_dir: bin_dir.display().to_string(),
    };
    (report, toolchain)
}

/// A program's file name on this system (`yt-dlp.exe` on Windows).
pub(crate) fn exe(name: &str) -> String {
    format!("{name}{}", std::env::consts::EXE_SUFFIX)
}

fn locate(bin_dir: &Path, relative: &[&str], name: &str) -> Option<(PathBuf, ToolSource)> {
    relative
        .iter()
        .map(|rel| {
            // Join component by component so separators are native ("ffmpeg/ffmpeg").
            let mut path = bin_dir.to_path_buf();
            let mut parts = rel.split('/').peekable();
            while let Some(part) = parts.next() {
                path.push(if parts.peek().is_none() {
                    exe(part)
                } else {
                    part.to_owned()
                });
            }
            path
        })
        .find(|p| p.is_file())
        .map(|p| (p, ToolSource::App))
        .or_else(|| which::which(name).ok().map(|p| (p, ToolSource::System)))
        .or_else(|| {
            well_known_dirs()
                .into_iter()
                .map(|dir| dir.join(exe(name)))
                .find(|p| p.is_file())
                .map(|p| (p, ToolSource::System))
        })
}

/// Install folders of package managers that a GUI app's `PATH` may not include.
fn well_known_dirs() -> Vec<PathBuf> {
    let mut dirs: Vec<PathBuf> = Vec::new();
    if cfg!(target_os = "macos") {
        dirs.extend(["/opt/homebrew/bin", "/usr/local/bin", "/opt/local/bin"].map(PathBuf::from));
    } else if cfg!(unix) {
        dirs.extend(["/usr/local/bin", "/usr/bin", "/snap/bin"].map(PathBuf::from));
    }
    if cfg!(unix)
        && let Some(home) = std::env::var_os("HOME").map(PathBuf::from)
    {
        dirs.push(home.join(".local/bin"));
        dirs.push(home.join(".deno/bin"));
    }
    dirs
}

fn sibling(path: &Path, name: &str) -> Option<PathBuf> {
    let candidate = path.with_file_name(exe(name));
    candidate.is_file().then_some(candidate)
}

async fn version_of(
    tool: Option<&(PathBuf, ToolSource)>,
    args: &[&str],
    parse: fn(&str) -> Option<String>,
) -> Result<Option<String>, String> {
    let Some((path, _)) = tool else {
        return Ok(None);
    };
    let args: Vec<OsString> = args.iter().map(OsString::from).collect();
    match process::run_capture(path, &args, &process::ChildEnv::default(), VERSION_TIMEOUT).await {
        Ok(out) if out.status.success() => Ok(parse(&out.stdout)),
        Ok(out) => Err(format!(
            "exited with {:?}: {}",
            out.status.code(),
            out.stderr.last().cloned().unwrap_or_default()
        )),
        Err(e) => Err(e.to_string()),
    }
}

fn status(
    name: &str,
    tool: Option<&(PathBuf, ToolSource)>,
    version: Result<Option<String>, String>,
) -> ToolStatus {
    let (version, error) = match version {
        Ok(v) => (v, None),
        Err(e) => (None, Some(e)),
    };
    ToolStatus {
        name: name.to_owned(),
        found: tool.is_some(),
        path: tool.map(|(p, _)| p.display().to_string()),
        version,
        source: tool.map(|(_, s)| *s),
        error,
    }
}

/// Token `index` (whitespace-separated) of the first non-empty output line.
fn first_token(out: &str, index: usize) -> Option<String> {
    out.lines()
        .find(|l| !l.trim().is_empty())?
        .split_whitespace()
        .nth(index)
        .map(str::to_owned)
}

/// `2026.12.12` or nightly `2026.12.12.232813` → `(2026, 12, 12)`.
pub fn parse_ytdlp_version(v: &str) -> Option<(u32, u32, u32)> {
    version_triple(v.trim())
}

/// `v2.9.10`, `2.9.10` or `2.9.10-rc.1` → `(2, 9, 10)`.
pub fn parse_semver(v: &str) -> Option<(u32, u32, u32)> {
    let core = v.trim().trim_start_matches('v');
    version_triple(core.split(['-', '+']).next()?)
}

/// The first three dot-separated numbers; anything after them is ignored.
fn version_triple(v: &str) -> Option<(u32, u32, u32)> {
    let mut parts = v.split('.').map(|p| p.parse::<u32>().ok());
    Some((parts.next()??, parts.next()??, parts.next()??))
}

/// Build date of an FFmpeg snapshot build: `N-130744-g271954a4f8-20261224` →
/// `20261224`. Release builds (`7.1.1`) carry no date.
pub fn ffmpeg_build_date(version: &str) -> Option<u32> {
    let last = version.trim().rsplit('-').next()?;
    let date: u32 = (last.len() == 8).then(|| last.parse().ok())??;
    (20_000_101..=21_001_231).contains(&date).then_some(date)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_versions() {
        assert_eq!(parse_ytdlp_version("2026.12.12"), Some((2026, 12, 12)));
        assert_eq!(
            parse_ytdlp_version("2025.11.12.232813"),
            Some((2025, 11, 12))
        );
        assert_eq!(parse_ytdlp_version("garbage"), None);
        assert!(parse_ytdlp_version("2025.10.22").unwrap() < MIN_YTDLP);

        let ffmpeg = "ffmpeg version N-130744-g271954a4f8-20261224 Copyright (c) 2000-2026";
        assert_eq!(
            first_token(ffmpeg, 2).as_deref(),
            Some("N-130744-g271954a4f8-20261224")
        );
        let deno = "deno 2.9.10 (stable, release, x86_64-pc-windows-msvc)\nv8 14.0";
        assert_eq!(first_token(deno, 1).as_deref(), Some("2.9.10"));

        assert_eq!(parse_semver("v2.9.10"), Some((2, 9, 10)));
        assert_eq!(parse_semver("2.10.0-rc.1"), Some((2, 10, 0)));
        assert_eq!(parse_semver("latest"), None);
        assert_eq!(
            ffmpeg_build_date("N-130744-g271954a4f8-20261224"),
            Some(20_261_224)
        );
        assert_eq!(ffmpeg_build_date("7.1.1"), None);
        assert_eq!(ffmpeg_build_date("n7.1-12345678"), None);
    }

    #[tokio::test]
    async fn leftovers_are_swept_while_downloads_run_but_not_during_an_install() {
        let tmp = tempfile::tempdir().unwrap();
        let bin = tmp.path().join("bin");
        std::fs::create_dir_all(bin.join(".staging-1a2b3c4d")).unwrap();
        std::fs::write(bin.join(".old-deno.exe-12345678"), b"old").unwrap();
        std::fs::write(bin.join("deno.exe"), b"new").unwrap();
        let tools = std::sync::Arc::new(ToolBox::new(bin.clone()));

        // An install under way: the sweep waits for it.
        let install = tools.try_exclusive().unwrap();
        let sweep = tokio::spawn({
            let tools = tools.clone();
            async move { tools.sweep_leftovers().await }
        });
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
        assert!(!sweep.is_finished());
        assert!(bin.join(".old-deno.exe-12345678").exists());
        drop(install);
        assert_eq!(sweep.await.unwrap(), 2);

        // A download running the tools doesn't hold it up.
        std::fs::write(bin.join(".old-deno.exe-9abcdef0"), b"old").unwrap();
        let _download = tools.in_use.clone().read_owned().await;
        assert_eq!(tools.sweep_leftovers().await, 1);
        assert_eq!(std::fs::read(bin.join("deno.exe")).unwrap(), b"new");
    }
}
