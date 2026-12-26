//! yt-dlp command lines. Always passed as an argv array, never through a shell.

use std::{ffi::OsString, path::Path};

use url::Url;

use crate::{deps::Toolchain, preset::Preset};

/// Prefixes of the machine-readable lines Syphra asks yt-dlp to print.
pub(crate) const MARK_PROGRESS: &str = "SYPHRA_P|";
pub(crate) const MARK_POSTPROCESS: &str = "SYPHRA_PP|";
pub(crate) const MARK_PLAN: &str = "SYPHRA_PLAN ";
pub(crate) const MARK_FILE: &str = "SYPHRA_F ";

/// File name template inside the job's private output directory; the id keeps names
/// unique per video. Windows limits a whole path to 260 UTF-16 characters, so the
/// title is capped at 100 characters there (YouTube titles never exceed that, Thai
/// included). Linux and macOS limit each name to 255 bytes, and Thai takes 3 bytes
/// per character, so the cap there is in bytes.
#[cfg(windows)]
pub const OUTPUT_TEMPLATE: &str = "%(title).100s [%(id)s].%(ext)s";
#[cfg(not(windows))]
pub const OUTPUT_TEMPLATE: &str = "%(title).150B [%(id)s].%(ext)s";

/// Pipe-separated fields; missing values come out as `NA`.
const PROGRESS_TEMPLATE: &str = "download:SYPHRA_P|%(info.format_id)s|%(info.vcodec)s|%(info.acodec)s|%(progress.status)s|%(progress.downloaded_bytes)s|%(progress.total_bytes)s|%(progress.total_bytes_estimate)s|%(progress.speed)s|%(progress.eta)s";
const POSTPROCESS_TEMPLATE: &str =
    "postprocess:SYPHRA_PP|%(progress.postprocessor)s|%(progress.status)s";
/// Selected streams (video + audio) with sizes, printed once before downloading, so
/// the UI can show one overall percentage instead of 0→100% twice.
const PLAN_PRINT: &str = "before_dl:SYPHRA_PLAN %(requested_formats.:.{format_id,vcodec,acodec,filesize,filesize_approx})j";
/// `j` escapes non-ASCII as \uXXXX, so Thai/emoji paths survive any console code page.
const FILE_PRINT: &str = "after_move:SYPHRA_F %(filepath)j";

/// Where a download takes its metadata from.
#[derive(Debug, Clone, Copy)]
pub enum Source<'a> {
    /// Fresh extraction from the URL.
    Url(&'a Url),
    /// The JSON saved from a probe (`--load-info-json`): no second extraction.
    InfoJson(&'a Path),
}

/// Private directories of one job: finished files land in `out`, partial ones in `temp`.
#[derive(Debug, Clone, Copy)]
pub struct JobPaths<'a> {
    pub out_dir: &'a Path,
    pub temp_dir: &'a Path,
}

/// Options every invocation gets, so behaviour doesn't depend on the user's setup.
fn base_args(tools: &Toolchain) -> Vec<OsString> {
    let mut args: Vec<OsString> = [
        // A user's yt-dlp.conf could change output and break parsing.
        "--ignore-config",
        "--no-playlist",
        "--encoding",
        "utf-8",
        "--color",
        "never",
    ]
    .map(OsString::from)
    .into();
    if let Some(dir) = &tools.ffmpeg_dir {
        args.push("--ffmpeg-location".into());
        args.push(dir.into());
    }
    if let Some(deno) = &tools.deno {
        let mut runtime = OsString::from("deno:");
        runtime.push(deno);
        args.push("--js-runtimes".into());
        args.push(runtime);
    }
    args
}

/// `yt-dlp -J`: full metadata for a video, or a flat listing for a playlist.
pub fn probe_args(tools: &Toolchain, url: &Url) -> Vec<OsString> {
    let mut args = base_args(tools);
    args.extend(["--flat-playlist", "-J", "--", url.as_str()].map(OsString::from));
    args
}

pub fn download_args(
    tools: &Toolchain,
    source: Source<'_>,
    preset: Preset,
    paths: JobPaths<'_>,
) -> Vec<OsString> {
    let mut args = base_args(tools);
    args.extend(
        [
            "--no-simulate",
            "--newline",
            "--progress",
            "--progress-delta",
            "0.25",
            "--match-filters",
            "!is_live",
        ]
        .map(OsString::from),
    );

    let mut home = OsString::from("home:");
    home.push(paths.out_dir);
    let mut temp = OsString::from("temp:");
    temp.push(paths.temp_dir);
    args.extend([OsString::from("-P"), home, OsString::from("-P"), temp]);
    args.extend(["-o", OUTPUT_TEMPLATE].map(OsString::from));
    args.extend(preset.ytdlp_args().iter().map(OsString::from));
    args.extend(
        [
            "--progress-template",
            PROGRESS_TEMPLATE,
            "--progress-template",
            POSTPROCESS_TEMPLATE,
            "--print",
            PLAN_PRINT,
            "--print",
            FILE_PRINT,
        ]
        .map(OsString::from),
    );

    match source {
        Source::Url(url) => {
            // `--` ends option parsing: the URL can never be read as an option.
            args.push("--".into());
            args.push(url.as_str().into());
        }
        Source::InfoJson(path) => {
            args.push("--load-info-json".into());
            args.push(path.into());
        }
    }
    args
}

/// Options whose value must never reach a log file (credentials, cookies, proxies
/// that may embed `user:password@`, custom headers that may carry tokens).
const SECRET_OPTIONS: &[&str] = &[
    "-u",
    "--username",
    "-p",
    "--password",
    "--video-password",
    "-2",
    "--twofactor",
    "--ap-username",
    "--ap-password",
    "--client-certificate-password",
    "--cookies",
    "--cookies-from-browser",
    "--proxy",
    "--geo-verification-proxy",
    "--add-headers",
    "--netrc-cmd",
];

/// The command line as text for logging, with secrets masked and any
/// `user:password@` removed from URLs.
pub fn redact_for_log(args: &[OsString]) -> Vec<String> {
    let mut out = Vec::with_capacity(args.len());
    let mut mask_next = false;
    for arg in args {
        let text = arg.to_string_lossy();
        if std::mem::take(&mut mask_next) {
            out.push("<redacted>".to_owned());
        } else if SECRET_OPTIONS.contains(&text.as_ref()) {
            out.push(text.into_owned());
            mask_next = true;
        } else if let Some((opt, _)) = text
            .split_once('=')
            .filter(|(o, _)| SECRET_OPTIONS.contains(o))
        {
            out.push(format!("{opt}=<redacted>"));
        } else {
            out.push(without_userinfo(&text));
        }
    }
    out
}

fn without_userinfo(text: &str) -> String {
    match Url::parse(text) {
        Ok(mut url) if !url.username().is_empty() || url.password().is_some() => {
            let _ = url.set_username("");
            let _ = url.set_password(None);
            url.to_string()
        }
        _ => text.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    #[test]
    fn log_redaction_masks_secrets_only() {
        let args: Vec<OsString> = [
            "--proxy",
            "http://user:hunter2@10.0.0.1:8080",
            "--cookies=C:\\Users\\me\\cookies.txt",
            "-p",
            "hunter2",
            "-P",
            "home:/o",
            "--",
            "https://me:secret@example.com/video.mp4",
        ]
        .map(OsString::from)
        .into();
        let shown = redact_for_log(&args).join(" ");
        assert!(
            !shown.contains("hunter2")
                && !shown.contains("secret")
                && !shown.contains("cookies.txt")
        );
        assert!(shown.contains("--proxy <redacted>"));
        assert!(shown.contains("--cookies=<redacted>"));
        assert!(shown.contains("-P home:/o"));
        assert!(shown.ends_with("-- https://example.com/video.mp4"));
    }

    fn tools() -> Toolchain {
        Toolchain {
            yt_dlp: PathBuf::from("yt-dlp"),
            ffmpeg_dir: Some(PathBuf::from("/opt/ffmpeg")),
            deno: Some(PathBuf::from("/opt/deno")),
        }
    }

    fn strings(args: &[OsString]) -> Vec<String> {
        args.iter()
            .map(|a| a.to_string_lossy().into_owned())
            .collect()
    }

    #[test]
    fn templates_carry_the_markers() {
        assert!(PROGRESS_TEMPLATE.starts_with(&format!("download:{MARK_PROGRESS}")));
        assert!(POSTPROCESS_TEMPLATE.starts_with(&format!("postprocess:{MARK_POSTPROCESS}")));
        assert!(PLAN_PRINT.starts_with(&format!("before_dl:{MARK_PLAN}")));
        assert!(FILE_PRINT.starts_with(&format!("after_move:{MARK_FILE}")));
    }

    #[test]
    fn url_comes_last_after_double_dash() {
        let url = Url::parse("https://www.youtube.com/watch?v=jNQXAC9IVRw").unwrap();
        let paths = JobPaths {
            out_dir: Path::new("/jobs/1/out"),
            temp_dir: Path::new("/jobs/1/tmp"),
        };
        for args in [
            probe_args(&tools(), &url),
            download_args(&tools(), Source::Url(&url), Preset::Compatible, paths),
        ] {
            let args = strings(&args);
            assert_eq!(args[0], "--ignore-config");
            assert_eq!(args[args.len() - 2], "--");
            assert_eq!(args[args.len() - 1], url.as_str());
            assert!(args.contains(&"deno:/opt/deno".to_owned()));
        }
    }

    #[test]
    fn info_json_source_has_no_url() {
        let paths = JobPaths {
            out_dir: Path::new("/o"),
            temp_dir: Path::new("/t"),
        };
        let args = strings(&download_args(
            &tools(),
            Source::InfoJson(Path::new("/jobs/1/info.json")),
            Preset::Mp3,
            paths,
        ));
        assert_eq!(args[args.len() - 2], "--load-info-json");
        assert!(!args.contains(&"--".to_owned()));
        assert!(args.contains(&"home:/o".to_owned()));
        assert!(args.contains(&"temp:/t".to_owned()));
        assert!(args.windows(2).any(|w| w == ["--audio-format", "mp3"]));
    }
}
