//! Dev CLI that drives syphra-core end to end, without the GUI.
//!
//! ```text
//! cargo run -p syphra-core --example cli -- deps
//! cargo run -p syphra-core --example cli -- info <url>
//! cargo run -p syphra-core --example cli -- download <url> [--preset compatible|best|audio|mp3]
//!                                                    [--dest DIR] [--reuse-info] [--cancel-after SECS]
//! ```
//! Uses the app's `bin/` folder (`%LOCALAPPDATA%\com.syphra.desktop\bin`) and a job
//! folder under the system temp directory.
//! Set `RUST_LOG=syphra_core=debug` to see every yt-dlp line.

use std::{
    path::PathBuf,
    process::ExitCode,
    time::{Duration, Instant},
};

use syphra_core::{
    APP_IDENTIFIER, JobEvent, JobOutcome, JobSpec, Preset, ProbeResult, deps, job, url, ytdlp,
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
    let data = dirs::data_local_dir()
        .expect("no local data directory")
        .join(APP_IDENTIFIER);
    let bin_dir = data.join("bin");
    // Not the app's jobs folder: the app sweeps that one at startup.
    let jobs_dir = std::env::temp_dir().join("syphra-cli-jobs");

    let (report, toolchain) = deps::inspect(&bin_dir).await;
    match args.first().map(String::as_str) {
        Some("deps") => {
            println!("{}", serde_json::to_string_pretty(&report).unwrap());
            ExitCode::SUCCESS
        }
        Some(cmd @ ("info" | "download")) => {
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
                info(&tools, link).await
            } else {
                download(&tools, &jobs_dir, link, &args[2..]).await
            }
        }
        _ => {
            eprintln!(
                "usage: cli deps | info <url> | download <url> [--preset P] [--dest DIR] [--reuse-info] [--cancel-after SECS]"
            );
            ExitCode::FAILURE
        }
    }
}

async fn info(tools: &deps::Toolchain, link: &str) -> ExitCode {
    let started = Instant::now();
    let result = match url::normalize_url(link) {
        Ok(u) => ytdlp::probe(tools, &u).await,
        Err(e) => Err(e),
    };
    match result {
        Ok(probe) => {
            println!("{}", serde_json::to_string_pretty(&probe.result).unwrap());
            eprintln!(
                "({:.1}s, {} bytes of JSON)",
                started.elapsed().as_secs_f64(),
                probe.raw_json.len()
            );
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("{}", serde_json::to_string_pretty(&e).unwrap());
            ExitCode::FAILURE
        }
    }
}

async fn download(
    tools: &deps::Toolchain,
    jobs_dir: &std::path::Path,
    link: &str,
    flags: &[String],
) -> ExitCode {
    let flag = |name: &str| {
        flags
            .iter()
            .position(|f| f == name)
            .and_then(|i| flags.get(i + 1))
    };
    let preset = match flag("--preset").map(String::as_str) {
        None | Some("compatible") => Preset::Compatible,
        Some("best") => Preset::Best,
        Some("audio") => Preset::AudioOriginal,
        Some("mp3") => Preset::Mp3,
        Some(other) => {
            eprintln!("unknown preset {other}");
            return ExitCode::FAILURE;
        }
    };
    let dest = flag("--dest")
        .map(PathBuf::from)
        .unwrap_or_else(|| dirs::download_dir().unwrap_or_else(|| PathBuf::from(".")));

    // Optionally probe first and hand the JSON over, like the app does.
    let mut info_json = None;
    if flags.iter().any(|f| f == "--reuse-info") {
        let u = match url::normalize_url(link) {
            Ok(u) => u,
            Err(e) => {
                eprintln!("{e}");
                return ExitCode::FAILURE;
            }
        };
        match ytdlp::probe(tools, &u).await {
            Ok(probe) => {
                if let ProbeResult::Video(v) = &probe.result {
                    eprintln!("probed: {} ({:?}s)", v.title, v.duration);
                }
                info_json = Some(probe.raw_json);
            }
            Err(e) => eprintln!(
                "probe failed ({:?}), downloading without cached info",
                e.code
            ),
        }
    }

    let cancel = CancellationToken::new();
    if let Some(secs) = flag("--cancel-after").and_then(|s| s.parse::<f64>().ok()) {
        let c = cancel.clone();
        tokio::spawn(async move {
            tokio::time::sleep(Duration::from_secs_f64(secs)).await;
            eprintln!(">>> cancelling after {secs}s");
            c.cancel();
        });
    }
    let ctrl_c = cancel.clone();
    tokio::spawn(async move {
        if tokio::signal::ctrl_c().await.is_ok() {
            ctrl_c.cancel();
        }
    });

    let job_id = job::new_job_id();
    let started = Instant::now();
    let emit = |event: JobEvent| match event {
        JobEvent::Progress(p) => eprintln!(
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
        ),
        other => eprintln!(
            "[{:>5.1}s] {}",
            started.elapsed().as_secs_f64(),
            serde_json::to_string(&other).unwrap()
        ),
    };

    let spec = JobSpec {
        job_id: &job_id,
        url: link,
        preset,
        dest_dir: &dest,
        info_json: info_json.as_deref(),
    };
    match job::run_download(tools, jobs_dir, spec, cancel, &emit).await {
        JobOutcome::Completed(_) => ExitCode::SUCCESS,
        JobOutcome::Cancelled => ExitCode::from(2),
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
