//! Dev CLI that drives syphra-core end to end, without the GUI.
//!
//! ```text
//! cargo run -p syphra-core --example cli -- deps
//! cargo run -p syphra-core --example cli -- updates
//! cargo run -p syphra-core --example cli -- install yt-dlp|ffmpeg|deno [--bin DIR]
//! cargo run -p syphra-core --example cli -- info <url> [--proxy URL]
//! cargo run -p syphra-core --example cli -- parse <file>   (saved `yt-dlp -J` output)
//! cargo run -p syphra-core --example cli -- channel <YouTube channel url> [--proxy URL]
//! cargo run -p syphra-core --example cli -- download <url> [--preset compatible|best|audio|mp3]
//!     [--height N] [--audio-language th] [--audio-tracks th,en,ja]
//!     [--trim START-END] [--subs th,en] [--sub-files] [--thumb-file]
//!     [--split-chapters] [--sponsorblock mark|remove] [--dest DIR] [--proxy URL]
//!     [--reuse-info | --info-json FILE] [--job ID] [--pause-after SECS]
//!     [--cancel-after SECS] [--item N] [--limit-kib N] [--fragments N]
//! ```
//! Uses the app's `bin/` folder (`%LOCALAPPDATA%\com.syphra.desktop\bin`) and a job
//! folder under the system temp directory. `--pause-after` keeps the partial files;
//! run again with `--job <id>` to continue. `--info-json` downloads from a saved
//! `yt-dlp -J` output instead of the link (edit it to try chapters, for example).
//! The result, with what was saved, is printed as JSON.
//! Set `RUST_LOG=syphra_core=debug` to see every yt-dlp line.

use std::{
    path::{Path, PathBuf},
    process::ExitCode,
    time::{Duration, Instant},
};

use syphra_core::{
    APP_IDENTIFIER, DownloadOptions, InstallProgress, JobOutcome, JobSpec, NetworkOptions, Preset,
    ProbeResult, ProgressSnapshot, SponsorBlock, StopReason, StopSignal, Tool, TrimRange, deps,
    job, updater, url, ytdlp,
};
use tokio_util::sync::CancellationToken;

#[tokio::main]
async fn main() -> ExitCode {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "syphra_core=info".into()),
        )
        .with_writer(std::io::stderr)
        .init();

    let args: Vec<String> = std::env::args().skip(1).collect();
    let flags = Flags(&args);
    let data = dirs::data_local_dir()
        .expect("no local data directory")
        .join(APP_IDENTIFIER);
    let bin_dir = flags
        .value("--bin")
        .map(PathBuf::from)
        .unwrap_or_else(|| data.join("bin"));
    // Not the app's jobs folder: the app sweeps that one at startup.
    let jobs_dir = std::env::temp_dir().join("syphra-cli-jobs");
    let network = NetworkOptions {
        proxy: flags.value("--proxy").cloned(),
        ..NetworkOptions::default()
    };
    if let Err(e) = network.validate() {
        eprintln!("{e}");
        return ExitCode::FAILURE;
    }

    match args.first().map(String::as_str) {
        Some("deps") => {
            let (report, _) = deps::inspect(&bin_dir).await;
            println!("{}", serde_json::to_string_pretty(&report).unwrap());
            ExitCode::SUCCESS
        }
        Some("updates") => {
            let (report, _) = deps::inspect(&bin_dir).await;
            let client = match updater::http_client(network.proxy_url()) {
                Ok(c) => c,
                Err(e) => return fail(&e),
            };
            let updates = updater::check_updates(&client, &report).await;
            println!("{}", serde_json::to_string_pretty(&updates).unwrap());
            ExitCode::SUCCESS
        }
        Some("install") => {
            let tool = match args.get(1).map(String::as_str) {
                Some("yt-dlp") => Tool::YtDlp,
                Some("ffmpeg") => Tool::Ffmpeg,
                Some("deno") => Tool::Deno,
                _ => {
                    eprintln!("usage: install yt-dlp|ffmpeg|deno [--bin DIR]");
                    return ExitCode::FAILURE;
                }
            };
            install(&bin_dir, tool, &network).await
        }
        Some("parse") => {
            let Some(path) = args.get(1) else {
                eprintln!("usage: parse <file with yt-dlp -J output>");
                return ExitCode::FAILURE;
            };
            let json = match std::fs::read_to_string(path) {
                Ok(json) => json,
                Err(e) => {
                    eprintln!("cannot read {path}: {e}");
                    return ExitCode::FAILURE;
                }
            };
            match ytdlp::metadata::parse_probe(&json) {
                Ok(result) => {
                    println!("{}", serde_json::to_string_pretty(&result).unwrap());
                    ExitCode::SUCCESS
                }
                Err(e) => fail(&e),
            }
        }
        Some("channel") => {
            let (_, toolchain) = deps::inspect(&bin_dir).await;
            let Some(tools) = toolchain else {
                eprintln!(
                    "yt-dlp not found (looked in {} and PATH)",
                    bin_dir.display()
                );
                return ExitCode::FAILURE;
            };
            let link = match args.get(1).map(|a| url::normalize_url(a)) {
                Some(Ok(link)) => link,
                Some(Err(e)) => return fail(&e),
                None => {
                    eprintln!("usage: channel <YouTube channel url>");
                    return ExitCode::FAILURE;
                }
            };
            let started = Instant::now();
            match ytdlp::channel::fetch_channel(&tools, &link, &network).await {
                Ok(details) => {
                    println!("{}", serde_json::to_string_pretty(&details).unwrap());
                    eprintln!("took {:.1}s", started.elapsed().as_secs_f64());
                    ExitCode::SUCCESS
                }
                Err(e) => fail(&e),
            }
        }
        Some(cmd @ ("info" | "download")) => {
            let (_, toolchain) = deps::inspect(&bin_dir).await;
            let Some(tools) = toolchain else {
                eprintln!(
                    "yt-dlp not found (looked in {} and PATH)",
                    bin_dir.display()
                );
                return ExitCode::FAILURE;
            };
            let Some(link) = args.get(1) else {
                eprintln!("usage: {cmd} <url>");
                return ExitCode::FAILURE;
            };
            if cmd == "info" {
                info(&tools, &jobs_dir, link, &network).await
            } else {
                download(&tools, &jobs_dir, link, &network, &flags).await
            }
        }
        _ => {
            eprintln!(
                "usage: cli deps | updates | install TOOL | info <url> | parse <file> | channel <url> | download <url> [flags]"
            );
            ExitCode::FAILURE
        }
    }
}

struct Flags<'a>(&'a [String]);

impl Flags<'_> {
    fn value(&self, name: &str) -> Option<&String> {
        self.0
            .iter()
            .position(|f| f == name)
            .and_then(|i| self.0.get(i + 1))
    }

    fn has(&self, name: &str) -> bool {
        self.0.iter().any(|f| f == name)
    }
}

fn fail(e: &syphra_core::SyphraError) -> ExitCode {
    eprintln!("{}", serde_json::to_string_pretty(e).unwrap());
    ExitCode::FAILURE
}

async fn install(bin_dir: &Path, tool: Tool, network: &NetworkOptions) -> ExitCode {
    let client = match updater::http_client(network.proxy_url()) {
        Ok(c) => c,
        Err(e) => return fail(&e),
    };
    let started = Instant::now();
    let on_progress = move |p: InstallProgress| {
        eprintln!(
            "[{:>5.1}s] {}",
            started.elapsed().as_secs_f64(),
            match p {
                InstallProgress::Downloading { received, total } => format!(
                    "downloading {} / {}",
                    fmt_bytes(Some(received)),
                    fmt_bytes(total)
                ),
                other => format!("{other:?}"),
            }
        );
    };
    let cancel = CancellationToken::new();
    match updater::install(&client, bin_dir, tool, &on_progress, &cancel).await {
        Ok(installed) => {
            println!("{}", serde_json::to_string_pretty(&installed).unwrap());
            ExitCode::SUCCESS
        }
        Err(e) => fail(&e),
    }
}

fn probe_dir(jobs_dir: &Path) -> PathBuf {
    jobs_dir.join(ytdlp::probe_dir_name())
}

async fn info(
    tools: &deps::Toolchain,
    jobs_dir: &Path,
    link: &str,
    network: &NetworkOptions,
) -> ExitCode {
    let started = Instant::now();
    let result = match url::normalize_url(link) {
        Ok(u) => ytdlp::probe(tools, &u, network, &probe_dir(jobs_dir)).await,
        Err(e) => Err(e),
    };
    match result {
        Ok(probe) => {
            println!("{}", serde_json::to_string_pretty(&probe.result).unwrap());
            eprintln!(
                "({:.1}s, {} bytes of JSON, cookies: {})",
                started.elapsed().as_secs_f64(),
                probe.raw_json.len(),
                probe.used_cookies
            );
            ExitCode::SUCCESS
        }
        Err(e) => fail(&e),
    }
}

fn parse_trim(text: &str) -> Option<TrimRange> {
    let (start, end) = text.split_once('-')?;
    Some(TrimRange {
        start: start.trim().parse().ok()?,
        end: end.trim().parse().ok()?,
        precise: false,
    })
}

async fn download(
    tools: &deps::Toolchain,
    jobs_dir: &Path,
    link: &str,
    network: &NetworkOptions,
    flags: &Flags<'_>,
) -> ExitCode {
    let preset = match flags.value("--preset").map(String::as_str) {
        None | Some("compatible") => Preset::Compatible,
        Some("best") => Preset::Best,
        Some("audio") => Preset::AudioOriginal,
        Some("mp3") => Preset::Mp3,
        Some(other) => {
            eprintln!("unknown preset {other}");
            return ExitCode::FAILURE;
        }
    };
    let mut options = DownloadOptions {
        preset,
        max_height: flags.value("--height").and_then(|h| h.parse().ok()),
        ..DownloadOptions::default()
    };
    if let Some(trim) = flags.value("--trim") {
        let Some(range) = parse_trim(trim) else {
            eprintln!("--trim expects START-END in seconds, e.g. 30-75.5");
            return ExitCode::FAILURE;
        };
        options.trim = Some(range);
    }
    options.audio_language = flags.value("--audio-language").cloned();
    if let Some(codes) = flags.value("--audio-tracks") {
        options.audio_tracks = codes.split(',').map(|s| s.trim().to_owned()).collect();
    }
    if let Some(subs) = flags.value("--subs") {
        options.subtitle_langs = subs.split(',').map(|s| s.trim().to_owned()).collect();
        options.auto_subtitles = true;
    }
    options.subtitle_files = flags.has("--sub-files");
    options.thumbnail_file = flags.has("--thumb-file");
    options.split_chapters = flags.has("--split-chapters");
    options.sponsor_block = match flags.value("--sponsorblock").map(String::as_str) {
        None => SponsorBlock::Off,
        Some("mark") => SponsorBlock::Mark,
        Some("remove") => SponsorBlock::Remove,
        Some(other) => {
            eprintln!("--sponsorblock expects mark or remove, not {other}");
            return ExitCode::FAILURE;
        }
    };
    if let Err(e) = options.validate() {
        return fail(&e);
    }
    let dest = flags
        .value("--dest")
        .map(PathBuf::from)
        .unwrap_or_else(|| dirs::download_dir().unwrap_or_else(|| PathBuf::from(".")));

    // Optionally probe first and hand the JSON over, like the app does, or use
    // a saved `yt-dlp -J` output.
    let mut info_json = None;
    let mut use_cookies = false;
    if let Some(path) = flags.value("--info-json") {
        match std::fs::read_to_string(path) {
            Ok(json) => info_json = Some(json),
            Err(e) => {
                eprintln!("cannot read {path}: {e}");
                return ExitCode::FAILURE;
            }
        }
    } else if flags.has("--reuse-info") {
        let u = match url::normalize_url(link) {
            Ok(u) => u,
            Err(e) => return fail(&e),
        };
        match ytdlp::probe(tools, &u, network, &probe_dir(jobs_dir)).await {
            Ok(probe) => {
                if let ProbeResult::Video(v) = &probe.result {
                    eprintln!(
                        "probed: {} ({:?}s), heights {:?}",
                        v.title, v.duration, v.heights
                    );
                }
                info_json = Some(probe.raw_json);
                use_cookies = probe.used_cookies;
            }
            Err(e) => eprintln!(
                "probe failed ({:?}), downloading without cached info",
                e.code
            ),
        }
    }

    let stop = StopSignal::new();
    for (flag, reason) in [
        ("--pause-after", StopReason::Pause),
        ("--cancel-after", StopReason::Cancel),
    ] {
        if let Some(secs) = flags.value(flag).and_then(|s| s.parse::<f64>().ok()) {
            let s = stop.clone();
            tokio::spawn(async move {
                tokio::time::sleep(Duration::from_secs_f64(secs)).await;
                eprintln!(">>> {reason:?} after {secs}s");
                s.stop(reason);
            });
        }
    }
    let ctrl_c = stop.clone();
    tokio::spawn(async move {
        if tokio::signal::ctrl_c().await.is_ok() {
            ctrl_c.stop(StopReason::Cancel);
        }
    });

    let job_id = flags
        .value("--job")
        .cloned()
        .unwrap_or_else(job::new_job_id);
    eprintln!("job {job_id}");
    let started = Instant::now();
    let emit = move |p: ProgressSnapshot| {
        eprintln!(
            "[{:>5.1}s] {:<16} {:>6} stream {}/{}  {} / {}  {}/s  eta {}{}",
            started.elapsed().as_secs_f64(),
            format!("{:?}", p.stage),
            p.percent.map_or("--".into(), |v| format!("{v:.1}%")),
            p.stream_index,
            p.stream_count,
            fmt_bytes(p.downloaded_bytes),
            fmt_bytes(p.total_bytes),
            fmt_bytes(p.speed),
            p.eta.map_or("--".into(), |e| format!("{e:.0}s")),
            p.postprocessor
                .map(|n| format!("  [{n}]"))
                .unwrap_or_default(),
        )
    };

    let spec = JobSpec {
        job_id: &job_id,
        url: link,
        playlist_item: flags.value("--item").and_then(|i| i.parse().ok()),
        options: &options,
        prefs: syphra_core::options::DownloadPrefs {
            file_names: Default::default(),
            speed_limit: flags.value("--limit-kib").and_then(|v| v.parse().ok()),
            concurrent_fragments: flags
                .value("--fragments")
                .and_then(|v| v.parse().ok())
                .unwrap_or(1),
        },
        network,
        use_cookies,
        dest_dir: &dest,
        info_json: info_json.as_deref(),
    };
    let outcome = job::run_download(tools, jobs_dir, spec, stop, &emit).await;
    match &outcome {
        JobOutcome::Completed(info) => {
            eprintln!("saved {}", info.file_path);
            let result = serde_json::json!({
                "filePath": info.file_path,
                "fileName": info.file_name,
                "sizeBytes": info.size_bytes,
                "saved": info.saved,
            });
            println!("{}", serde_json::to_string_pretty(&result).unwrap());
        }
        JobOutcome::Failed(e) => eprintln!("{}", serde_json::to_string_pretty(e).unwrap()),
        JobOutcome::Paused => eprintln!("paused; continue with --job {job_id}"),
        JobOutcome::Cancelled => eprintln!("cancelled"),
    }
    match outcome {
        JobOutcome::Completed(_) => ExitCode::SUCCESS,
        JobOutcome::Cancelled | JobOutcome::Paused => ExitCode::from(2),
        JobOutcome::Failed(_) => ExitCode::FAILURE,
    }
}

fn fmt_bytes(v: Option<f64>) -> String {
    match v {
        None => "--".into(),
        Some(b) if b >= 1_048_576.0 => format!("{:.1}MB", b / 1_048_576.0),
        Some(b) if b >= 1024.0 => format!("{:.0}KB", b / 1024.0),
        Some(b) => format!("{b:.0}B"),
    }
}
