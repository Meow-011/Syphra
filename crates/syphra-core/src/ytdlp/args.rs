//! yt-dlp command lines. Always passed as an argv array, never through a shell.

use std::{ffi::OsString, path::Path};

use url::Url;

use crate::{
    deps::Toolchain,
    options::{
        DownloadOptions, DownloadPrefs, FileNameStyle, FileNumber, SponsorBlock, seconds_arg,
    },
};

/// Prefixes of the machine-readable lines Syphra asks yt-dlp to print.
pub(crate) const MARK_PROGRESS: &str = "SYPHRA_P|";
pub(crate) const MARK_POSTPROCESS: &str = "SYPHRA_PP|";
pub(crate) const MARK_PLAN: &str = "SYPHRA_PLAN ";
pub(crate) const MARK_FILE: &str = "SYPHRA_F ";
pub(crate) const MARK_HEIGHT: &str = "SYPHRA_H ";

/// File name template inside the job's private output directory; the id keeps names
/// unique per video. Windows limits a whole path to 260 UTF-16 characters, so the
/// title is capped at 100 characters there (YouTube titles never exceed that, Thai
/// included). Linux and macOS limit each name to 255 bytes, and Thai takes 3 bytes
/// per character, so the cap there is in bytes.
#[cfg(windows)]
const OUTPUT_TEMPLATE: &str = "%(title).100s [%(id)s].%(ext)s";
#[cfg(not(windows))]
const OUTPUT_TEMPLATE: &str = "%(title).150B [%(id)s].%(ext)s";
/// For clips: the time range (whole seconds) goes into the name, so clips of one
/// video don't look like the full download.
#[cfg(windows)]
const CLIP_TEMPLATE: &str = "%(title).90s [%(id)s] %(section_start)d-%(section_end)ds.%(ext)s";
#[cfg(not(windows))]
const CLIP_TEMPLATE: &str = "%(title).140B [%(id)s] %(section_start)d-%(section_end)ds.%(ext)s";

/// The other name styles, with the same length caps. Without the id, a second
/// file of the same name gets " (1)" when it is moved into the folder.
#[cfg(windows)]
const TITLE_TEMPLATE: &str = "%(title).100s.%(ext)s";
#[cfg(not(windows))]
const TITLE_TEMPLATE: &str = "%(title).150B.%(ext)s";
#[cfg(windows)]
const TITLE_CLIP_TEMPLATE: &str = "%(title).90s %(section_start)d-%(section_end)ds.%(ext)s";
#[cfg(not(windows))]
const TITLE_CLIP_TEMPLATE: &str = "%(title).140B %(section_start)d-%(section_end)ds.%(ext)s";
/// The channel's name, or the uploader's where a site has no channels.
#[cfg(windows)]
const CHANNEL_TEMPLATE: &str = "%(channel,uploader|Unknown channel).40s - %(title).100s.%(ext)s";
#[cfg(not(windows))]
const CHANNEL_TEMPLATE: &str = "%(channel,uploader|Unknown channel).60B - %(title).150B.%(ext)s";
#[cfg(windows)]
const CHANNEL_CLIP_TEMPLATE: &str = "%(channel,uploader|Unknown channel).40s - %(title).90s %(section_start)d-%(section_end)ds.%(ext)s";
#[cfg(not(windows))]
const CHANNEL_CLIP_TEMPLATE: &str = "%(channel,uploader|Unknown channel).60B - %(title).140B %(section_start)d-%(section_end)ds.%(ext)s";

/// The `-o` template: a playlist number first (if any), then the name in the
/// chosen style. Clips add their time range (whole seconds), so they don't look
/// like the full download.
fn output_template(options: &DownloadOptions, style: FileNameStyle) -> String {
    let clip = options.trim.is_some();
    let name = match (style, clip) {
        (FileNameStyle::TitleId, false) => OUTPUT_TEMPLATE,
        (FileNameStyle::TitleId, true) => CLIP_TEMPLATE,
        (FileNameStyle::Title, false) => TITLE_TEMPLATE,
        (FileNameStyle::Title, true) => TITLE_CLIP_TEMPLATE,
        (FileNameStyle::ChannelTitle, false) => CHANNEL_TEMPLATE,
        (FileNameStyle::ChannelTitle, true) => CHANNEL_CLIP_TEMPLATE,
    };
    // Digits, a space and a dash: nothing yt-dlp would read as a field.
    match options.number {
        Some(number) => format!("{}{name}", number.prefix()),
        None => name.to_owned(),
    }
}

/// Chapter files (`--split-chapters`) go into one folder named after the video:
/// `<folder>/01 - Chapter title.mp4`. The folder and the chapter's name share the
/// 260 characters Windows allows a whole path (a playlist folder may come first),
/// so both are shorter than a whole download's name. Same caps in bytes elsewhere.
#[cfg(windows)]
const CHAPTER_FOLDER: &str = "%(title).60s [%(id)s]";
#[cfg(not(windows))]
const CHAPTER_FOLDER: &str = "%(title).100B [%(id)s]";
#[cfg(windows)]
const TITLE_CHAPTER_FOLDER: &str = "%(title).60s";
#[cfg(not(windows))]
const TITLE_CHAPTER_FOLDER: &str = "%(title).100B";
#[cfg(windows)]
const CHANNEL_CHAPTER_FOLDER: &str = "%(channel,uploader|Unknown channel).30s - %(title).60s";
#[cfg(not(windows))]
const CHANNEL_CHAPTER_FOLDER: &str = "%(channel,uploader|Unknown channel).40B - %(title).100B";
/// One chapter's file in that folder: its number, then its title.
#[cfg(windows)]
const CHAPTER_FILE: &str = "%(section_number)02d - %(section_title|Chapter).50s.%(ext)s";
#[cfg(not(windows))]
const CHAPTER_FILE: &str = "%(section_number)02d - %(section_title|Chapter).120B.%(ext)s";

/// The `-o chapter:` template. yt-dlp writes the chapter files under the `home`
/// path (the job's `out`) and keeps the whole file beside their folder. A
/// playlist number goes in front of the folder, as it does for the whole file.
fn chapter_template(options: &DownloadOptions, style: FileNameStyle) -> String {
    let folder = match style {
        FileNameStyle::TitleId => CHAPTER_FOLDER,
        FileNameStyle::Title => TITLE_CHAPTER_FOLDER,
        FileNameStyle::ChannelTitle => CHANNEL_CHAPTER_FOLDER,
    };
    let number = options.number.map(FileNumber::prefix).unwrap_or_default();
    format!("chapter:{number}{folder}/{CHAPTER_FILE}")
}

/// SponsorBlock categories that are skipped or cut: paid sponsors, unpaid self
/// promotion and "subscribe" reminders. Intros, outros and the like stay.
const SPONSOR_CATEGORIES: &str = "sponsor,selfpromo,interaction";

/// Pipe-separated fields; missing values come out as `NA`.
const PROGRESS_TEMPLATE: &str = "download:SYPHRA_P|%(info.format_id)s|%(info.vcodec)s|%(info.acodec)s|%(progress.status)s|%(progress.downloaded_bytes)s|%(progress.total_bytes)s|%(progress.total_bytes_estimate)s|%(progress.speed)s|%(progress.eta)s";
const POSTPROCESS_TEMPLATE: &str =
    "postprocess:SYPHRA_PP|%(progress.postprocessor)s|%(progress.status)s";
/// Selected streams (video + audio) with sizes, printed once before downloading, so
/// the UI can show one overall percentage instead of 0→100% twice.
const PLAN_PRINT: &str = "before_dl:SYPHRA_PLAN %(requested_formats.:.{format_id,vcodec,acodec,filesize,filesize_approx})j";
/// `j` escapes non-ASCII as \uXXXX, so Thai/emoji paths survive any console code page.
const FILE_PRINT: &str = "after_move:SYPHRA_F %(filepath)j";
/// Height of the saved video in pixels (`NA` when unknown, e.g. audio).
const HEIGHT_PRINT: &str = "after_move:SYPHRA_H %(height)s";

/// A live recording waits for a stream that hasn't started, looking again a
/// minute to ten minutes apart (few requests, so few bot checks), then records.
const LIVE_WAIT: &str = "60-600";
/// FFmpeg records live streams, and yt-dlp reports no progress for it. FFmpeg's
/// own comes as `key=value` lines on yt-dlp's standard output (read by
/// `progress::parse_recording`).
const LIVE_PROGRESS: &str = "ffmpeg_o:-progress pipe:1 -nostats";
/// yt-dlp hands live HLS and DASH streams to FFmpeg itself, but downloads a live
/// stream sent as one plain HTTP response (internet radio, HTTP-FLV) on its own,
/// with no recording progress and no way to end it and save. FFmpeg takes those
/// too.
const LIVE_OVER_HTTP: &str = "http:ffmpeg";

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

/// What the network settings add to one download run.
#[derive(Debug, Clone, Copy, Default)]
pub struct NetworkArgs<'a> {
    /// Cookie arguments for this run (`network::cookie_args`).
    pub cookies: &'a [OsString],
    /// The proxy is one FFmpeg can't use (`NetworkOptions::ffmpeg_can_use_proxy`).
    pub ffmpeg_cant_use_proxy: bool,
}

/// A proxy for FFmpeg where nothing answers (port 9, discard), when the real one
/// is of a kind it can't use: a download handed to FFmpeg then fails instead of
/// connecting to the site directly.
const NO_FFMPEG_PROXY: &str = "http://127.0.0.1:9";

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
/// `cookies`: arguments from [`crate::network::cookie_args`].
pub fn probe_args(
    tools: &Toolchain,
    url: &Url,
    cookies: &[OsString],
    upcoming: bool,
) -> Vec<OsString> {
    let mut args = base_args(tools);
    args.extend_from_slice(cookies);
    if upcoming {
        // A stream that hasn't started has nothing to download yet, which yt-dlp
        // reports as an error; this way it gives its details (and start time).
        args.push("--ignore-no-formats-error".into());
    }
    args.extend(["--flat-playlist", "-J", "--", url.as_str()].map(OsString::from));
    args
}

/// `yt-dlp -J` for a channel page: the channel's own details, none of its videos.
pub fn channel_args(tools: &Toolchain, url: &Url) -> Vec<OsString> {
    let mut args = base_args(tools);
    args.extend(
        [
            "--flat-playlist",
            "--playlist-items",
            "0",
            "-J",
            "--",
            url.as_str(),
        ]
        .map(OsString::from),
    );
    args
}

/// Format selection and extras (time range, subtitles, embedding, files kept
/// beside the download, SponsorBlock) for `options`.
fn option_args(options: &DownloadOptions) -> Vec<OsString> {
    let mut args: Vec<OsString> = options
        .preset
        .ytdlp_args(
            options.max_height,
            options.video_codec,
            options.audio_choice(),
        )
        .into_iter()
        .map(OsString::from)
        .collect();
    let mut push = |items: &[&str]| args.extend(items.iter().map(OsString::from));

    if let Some(trim) = options.trim {
        // Only the requested range is fetched (yt-dlp hands it to ffmpeg).
        let range = format!("*{}-{}", seconds_arg(trim.start), seconds_arg(trim.end));
        push(&["--download-sections", &range]);
        if trim.precise {
            push(&["--force-keyframes-at-cuts"]);
        }
    }
    if options.wants_subtitles() {
        let langs = options.subtitle_langs.join(",");
        push(&["--write-subs", "--sub-langs", &langs, "--embed-subs"]);
        if options.auto_subtitles {
            push(&["--write-auto-subs"]);
        }
        if options.wants_subtitle_files() {
            // Written explicitly, the subtitle files stay after being embedded;
            // they are saved beside the video. SRT opens in every player.
            push(&["--convert-subs", "srt"]);
        }
        // A subtitle that fails to download (YouTube rate-limits them) should not
        // cost the whole video: with -i it becomes a warning. Real download and
        // extraction errors still exit non-zero.
        push(&["--ignore-errors"]);
    }
    if options.embed_metadata {
        push(&["--embed-metadata"]);
        if options.trim.is_some() {
            // Chapter times refer to the whole video.
            push(&["--no-embed-chapters"]);
        }
    }
    if options.embed_thumbnail {
        if !options.preset.is_audio_only() {
            // yt-dlp fails the whole download when the file's container can't hold
            // a cover (WebM, Ogg video, MPEG, AVI...): move those into MKV first.
            // Lossless (no re-encode); files that can hold one keep their format.
            push(&["--remux-video", COVER_CONTAINERS]);
        }
        push(&["--embed-thumbnail"]);
    }
    if options.thumbnail_file {
        // Asked for explicitly, the thumbnail file stays after being embedded too.
        push(&["--write-thumbnail", "--convert-thumbnails", "jpg"]);
    }
    match options.sponsor_block_action() {
        SponsorBlock::Off => {}
        // yt-dlp looks segments up for YouTube only (other sites go on as they
        // are), sending sponsor.ajay.app just the first 4 hex characters of the
        // SHA-256 of the video id. Marking embeds them as chapters by itself.
        SponsorBlock::Mark => push(&["--sponsorblock-mark", SPONSOR_CATEGORIES]),
        // FFmpeg cuts them out after the download.
        SponsorBlock::Remove => push(&["--sponsorblock-remove", SPONSOR_CATEGORIES]),
    }
    args
}

/// `--remux-video` rules: containers that can hold cover art stay as they are
/// (`m4v` and `aac` aren't remux targets, so they map to their family), the rest
/// becomes MKV.
const COVER_CONTAINERS: &str =
    "mp4>mp4/m4v>mp4/mov>mov/m4a>m4a/aac>m4a/mp3>mp3/opus>opus/ogg>ogg/flac>flac/mkv";

/// `playlist_item`: download only this position of the playlist at `source`
/// (entries without a page of their own, see `PlaylistEntry::playlist_item`).
/// `prefs`: file names, speed limit and fragments at once from the settings.
pub fn download_args(
    tools: &Toolchain,
    source: Source<'_>,
    playlist_item: Option<u32>,
    options: &DownloadOptions,
    prefs: DownloadPrefs,
    network: NetworkArgs<'_>,
    paths: JobPaths<'_>,
) -> Vec<OsString> {
    let mut args = base_args(tools);
    args.extend_from_slice(network.cookies);
    if let (Source::Url(_), Some(item)) = (source, playlist_item) {
        // Later options win over base_args' --no-playlist.
        args.extend([
            "--yes-playlist".into(),
            "--playlist-items".into(),
            item.to_string().into(),
        ]);
    }
    args.extend(
        [
            "--no-simulate",
            "--newline",
            "--progress",
            "--progress-delta",
            "0.25",
        ]
        .map(OsString::from),
    );
    if options.is_live() {
        args.extend(
            [
                "--wait-for-video",
                LIVE_WAIT,
                "--downloader",
                LIVE_OVER_HTTP,
                "--downloader-args",
                LIVE_PROGRESS,
            ]
            .map(OsString::from),
        );
    } else {
        // A download skips a stream that's live now: it would never end.
        args.extend(["--match-filters", "!is_live"].map(OsString::from));
    }
    // When ffmpeg does the downloading (time ranges, some streams) it has no
    // network timeout of its own, and a server that stops answering would hang
    // the job forever. Give up after 30 s without data instead.
    let mut ffmpeg_input = String::from("ffmpeg_i:-rw_timeout 30000000");
    if network.ffmpeg_cant_use_proxy {
        // FFmpeg would go around a SOCKS or https:// proxy. Streams go to
        // yt-dlp's own downloader, which uses it, and what still reaches FFmpeg
        // (a stream feature the native downloader lacks) fails at a dead proxy
        // instead. Time ranges, which only FFmpeg cuts, are refused before
        // this, in job.rs.
        args.extend(["--downloader", "dash,m3u8:native"].map(OsString::from));
        ffmpeg_input.push_str(" -http_proxy ");
        ffmpeg_input.push_str(NO_FFMPEG_PROXY);
    }
    args.extend([OsString::from("--downloader-args"), ffmpeg_input.into()]);

    let mut home = OsString::from("home:");
    home.push(paths.out_dir);
    let mut temp = OsString::from("temp:");
    temp.push(paths.temp_dir);
    args.extend([OsString::from("-P"), home, OsString::from("-P"), temp]);
    args.push("-o".into());
    args.push(output_template(options, prefs.file_names).into());
    if options.wants_chapter_split() {
        // After everything else (cover, metadata, SponsorBlock cuts). A video
        // without chapters is left whole.
        args.push("--split-chapters".into());
        args.push("-o".into());
        args.push(chapter_template(options, prefs.file_names).into());
    }
    args.extend(option_args(options));
    if let Some(kib) = prefs.speed_limit {
        // Per download (each is its own yt-dlp). Streams ffmpeg fetches itself
        // (time ranges, some live formats) aren't limited by it.
        args.push("--limit-rate".into());
        args.push(format!("{kib}K").into());
    }
    if prefs.concurrent_fragments > 1 {
        // Only streams sent in pieces (HLS, DASH) use it; a single file at one
        // link still comes in one piece.
        args.push("--concurrent-fragments".into());
        args.push(prefs.concurrent_fragments.to_string().into());
    }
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
            "--print",
            HEIGHT_PRINT,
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
        assert!(HEIGHT_PRINT.starts_with(&format!("after_move:{MARK_HEIGHT}")));
    }

    fn paths() -> JobPaths<'static> {
        JobPaths {
            out_dir: Path::new("/jobs/1/out"),
            temp_dir: Path::new("/jobs/1/tmp"),
        }
    }

    fn has_pair(args: &[String], a: &str, b: &str) -> bool {
        args.windows(2).any(|w| w[0] == a && w[1] == b)
    }

    #[test]
    fn url_comes_last_after_double_dash() {
        let url = Url::parse("https://www.youtube.com/watch?v=jNQXAC9IVRw").unwrap();
        let network: Vec<OsString> = ["--cookies-from-browser", "firefox"]
            .map(OsString::from)
            .into();
        for args in [
            probe_args(&tools(), &url, &network, false),
            download_args(
                &tools(),
                Source::Url(&url),
                None,
                &DownloadOptions::default(),
                DownloadPrefs::default(),
                NetworkArgs {
                    cookies: &network,
                    ..NetworkArgs::default()
                },
                paths(),
            ),
        ] {
            let args = strings(&args);
            assert_eq!(args[0], "--ignore-config");
            assert_eq!(args[args.len() - 2], "--");
            assert_eq!(args[args.len() - 1], url.as_str());
            assert!(args.contains(&"deno:/opt/deno".to_owned()));
            assert!(has_pair(&args, "--cookies-from-browser", "firefox"));
            assert!(!args.contains(&"--yes-playlist".to_owned()));
        }
        let args = strings(&download_args(
            &tools(),
            Source::Url(&url),
            None,
            &DownloadOptions::default(),
            DownloadPrefs::default(),
            NetworkArgs::default(),
            paths(),
        ));
        // The default video preset embeds a cover, so it needs a container for one.
        assert!(has_pair(&args, "--remux-video", COVER_CONTAINERS));

        // A stream that hasn't started is looked up again without formats.
        let plain = strings(&probe_args(&tools(), &url, &[], false));
        assert!(!plain.contains(&"--ignore-no-formats-error".to_owned()));
        let upcoming = strings(&probe_args(&tools(), &url, &[], true));
        assert!(upcoming.contains(&"--ignore-no-formats-error".to_owned()));
        assert_eq!(upcoming.last().map(String::as_str), Some(url.as_str()));
    }

    #[test]
    fn the_format_chosen_reaches_yt_dlp() {
        use crate::preset::{Preset, VideoCodec};
        let url = Url::parse("https://www.youtube.com/watch?v=jfKfPfyJRdk").unwrap();
        let run = |options: &DownloadOptions| {
            strings(&download_args(
                &tools(),
                Source::Url(&url),
                None,
                options,
                DownloadPrefs::default(),
                NetworkArgs::default(),
                paths(),
            ))
        };
        let best = run(&DownloadOptions {
            preset: Preset::Best,
            max_height: Some(1080),
            video_codec: Some(VideoCodec::H264),
            ..DownloadOptions::default()
        });
        assert!(has_pair(&best, "-S", "vcodec:h264,res:1080"));
        assert!(has_pair(&best, "--merge-output-format", "mkv"));

        let dubbed = run(&DownloadOptions {
            audio_language: Some("th".into()),
            ..DownloadOptions::default()
        });
        assert!(has_pair(&dubbed, "-f", "bv+ba[language=th]/bv*+ba/b"));
        assert!(!dubbed.contains(&"--audio-multistreams".to_owned()));
        let all = run(&DownloadOptions {
            audio_language: Some("th".into()),
            audio_tracks: vec!["th".into(), "en-US".into()],
            ..DownloadOptions::default()
        });
        assert!(has_pair(
            &all,
            "-f",
            "bv+ba[language=th]+ba[language=en-US]/bv*+ba/b"
        ));
        assert!(all.contains(&"--audio-multistreams".to_owned()));
        // A live recording takes the stream's own sound.
        let live = run(&DownloadOptions {
            audio_language: Some("th".into()),
            live: Some(crate::options::LiveRecording::default()),
            ..DownloadOptions::default()
        });
        assert!(has_pair(&live, "-f", "bv*+ba/b"));
    }

    #[test]
    fn a_live_recording_waits_records_and_reports_progress() {
        let url = Url::parse("https://www.youtube.com/watch?v=jfKfPfyJRdk").unwrap();
        let run = |options: &DownloadOptions| {
            strings(&download_args(
                &tools(),
                Source::Url(&url),
                None,
                options,
                DownloadPrefs::default(),
                NetworkArgs::default(),
                paths(),
            ))
        };
        let download = run(&DownloadOptions {
            subtitle_langs: vec!["en".into()],
            sponsor_block: SponsorBlock::Mark,
            ..DownloadOptions::default()
        });
        assert!(has_pair(&download, "--match-filters", "!is_live"));
        assert!(!download.contains(&"--wait-for-video".to_owned()));
        assert!(!download.iter().any(|a| a.contains("-progress pipe:1")));

        let live = run(&DownloadOptions {
            subtitle_langs: vec!["en".into()],
            sponsor_block: SponsorBlock::Mark,
            live: Some(crate::options::LiveRecording::default()),
            ..DownloadOptions::default()
        });
        assert!(!live.contains(&"!is_live".to_owned()));
        assert!(has_pair(&live, "--wait-for-video", "60-600"));
        assert!(has_pair(
            &live,
            "--downloader-args",
            "ffmpeg_o:-progress pipe:1 -nostats"
        ));
        assert!(has_pair(&live, "--downloader", "http:ffmpeg"));
        assert!(!download.contains(&"http:ffmpeg".to_owned()));
        // FFmpeg's input timeout stays, under its own name.
        assert!(live.iter().any(|a| a.starts_with("ffmpeg_i:-rw_timeout")));
        // No live chat recorded as "subtitles", no SponsorBlock lookup.
        assert!(!live.contains(&"--write-subs".to_owned()));
        assert!(!live.contains(&"--sponsorblock-mark".to_owned()));
        assert_eq!(live.last().map(String::as_str), Some(url.as_str()));
    }

    #[test]
    fn playlist_items_override_no_playlist() {
        let url = Url::parse("https://archive.org/details/Election_Ads").unwrap();
        let args = strings(&download_args(
            &tools(),
            Source::Url(&url),
            Some(3),
            &DownloadOptions::default(),
            DownloadPrefs::default(),
            NetworkArgs::default(),
            paths(),
        ));
        let no = args.iter().position(|a| a == "--no-playlist").unwrap();
        let yes = args.iter().position(|a| a == "--yes-playlist").unwrap();
        assert!(yes > no, "the later option wins");
        assert!(has_pair(&args, "--playlist-items", "3"));
        assert_eq!(args.last().map(String::as_str), Some(url.as_str()));
    }

    #[test]
    fn ffmpeg_never_goes_around_the_proxy() {
        let url = Url::parse("https://example.com/v").unwrap();
        let run = |ffmpeg_cant_use_proxy| {
            strings(&download_args(
                &tools(),
                Source::Url(&url),
                None,
                &DownloadOptions::default(),
                DownloadPrefs::default(),
                NetworkArgs {
                    cookies: &[],
                    ffmpeg_cant_use_proxy,
                },
                paths(),
            ))
        };
        let usable = run(false);
        assert!(has_pair(
            &usable,
            "--downloader-args",
            "ffmpeg_i:-rw_timeout 30000000"
        ));
        assert!(!usable.contains(&"--downloader".to_owned()));

        let socks = run(true);
        assert!(has_pair(&socks, "--downloader", "dash,m3u8:native"));
        // One --downloader-args: a second ffmpeg_i would replace the first.
        let ffmpeg: Vec<_> = socks.iter().filter(|a| *a == "--downloader-args").collect();
        assert_eq!(ffmpeg.len(), 1);
        assert!(has_pair(
            &socks,
            "--downloader-args",
            "ffmpeg_i:-rw_timeout 30000000 -http_proxy http://127.0.0.1:9"
        ));
    }

    #[test]
    fn info_json_source_has_no_url() {
        let options = DownloadOptions {
            preset: crate::preset::Preset::Mp3,
            ..DownloadOptions::default()
        };
        let args = strings(&download_args(
            &tools(),
            Source::InfoJson(Path::new("/jobs/1/info.json")),
            Some(2),
            &options,
            DownloadPrefs::default(),
            NetworkArgs::default(),
            paths(),
        ));
        assert_eq!(args[args.len() - 2], "--load-info-json");
        assert!(!args.contains(&"--".to_owned()));
        // Saved metadata is one video already: no playlist selection applies.
        assert!(!args.contains(&"--playlist-items".to_owned()));
        assert!(args.contains(&"home:/jobs/1/out".to_owned()));
        assert!(args.contains(&"temp:/jobs/1/tmp".to_owned()));
        assert!(has_pair(&args, "--audio-format", "mp3"));
        assert!(has_pair(&args, "-o", OUTPUT_TEMPLATE));
        // Defaults embed metadata and cover art; no subtitles were asked for.
        assert!(args.contains(&"--embed-metadata".to_owned()));
        assert!(args.contains(&"--embed-thumbnail".to_owned()));
        assert!(!args.contains(&"--embed-subs".to_owned()));
        assert!(!args.contains(&"--ignore-errors".to_owned()));
        // MP3 holds a cover; audio isn't remuxed into a video container.
        assert!(!args.contains(&"--remux-video".to_owned()));
    }

    #[test]
    fn extras_map_to_flags() {
        let url = Url::parse("https://example.com/v").unwrap();
        let options = DownloadOptions {
            max_height: Some(720),
            subtitle_langs: vec!["th".into(), "en".into()],
            auto_subtitles: true,
            embed_thumbnail: false,
            ..DownloadOptions::default()
        };
        let args = strings(&download_args(
            &tools(),
            Source::Url(&url),
            None,
            &options,
            DownloadPrefs::default(),
            NetworkArgs::default(),
            paths(),
        ));
        assert!(has_pair(
            &args,
            "-S",
            "vcodec:h264,ext:mp4:m4a,res:720,acodec:aac"
        ));
        assert!(has_pair(&args, "--sub-langs", "th,en"));
        for flag in [
            "--write-subs",
            "--write-auto-subs",
            "--embed-subs",
            "--ignore-errors",
        ] {
            assert!(args.contains(&flag.to_owned()), "{flag}");
        }
        assert!(!args.contains(&"--embed-thumbnail".to_owned()));
        assert!(
            !args.contains(&"--remux-video".to_owned()),
            "no cover, no remux"
        );

        // A clip: time range in, subtitles and chapters out, clip file name.
        let clip = DownloadOptions {
            trim: Some(crate::options::TrimRange {
                start: 83.5,
                end: 120.0,
                precise: true,
            }),
            ..options
        };
        let args = strings(&download_args(
            &tools(),
            Source::Url(&url),
            None,
            &clip,
            DownloadPrefs::default(),
            NetworkArgs::default(),
            paths(),
        ));
        assert!(has_pair(&args, "--download-sections", "*83.5-120"));
        assert!(args.contains(&"--force-keyframes-at-cuts".to_owned()));
        assert!(args.contains(&"--no-embed-chapters".to_owned()));
        assert!(!args.contains(&"--embed-subs".to_owned()));
        assert!(has_pair(&args, "-o", CLIP_TEMPLATE));
    }

    #[test]
    fn name_styles_numbers_and_speed_limit() {
        let url = Url::parse("https://example.com/v").unwrap();
        let run = |options: &DownloadOptions, prefs: DownloadPrefs| {
            strings(&download_args(
                &tools(),
                Source::Url(&url),
                None,
                options,
                prefs,
                NetworkArgs::default(),
                paths(),
            ))
        };
        let plain = DownloadOptions::default();
        let prefs = |file_names, speed_limit| DownloadPrefs {
            file_names,
            speed_limit,
            ..DownloadPrefs::default()
        };

        let args = run(&plain, DownloadPrefs::default());
        assert!(has_pair(&args, "-o", OUTPUT_TEMPLATE));
        assert!(!args.contains(&"--limit-rate".to_owned()));

        let args = run(&plain, prefs(FileNameStyle::Title, Some(2048)));
        assert!(has_pair(&args, "-o", TITLE_TEMPLATE));
        assert!(has_pair(&args, "--limit-rate", "2048K"));

        let numbered = DownloadOptions {
            number: Some(crate::options::FileNumber { value: 7, width: 3 }),
            ..DownloadOptions::default()
        };
        let args = run(&numbered, prefs(FileNameStyle::ChannelTitle, None));
        assert!(has_pair(&args, "-o", &format!("007 - {CHANNEL_TEMPLATE}")));

        let clip = DownloadOptions {
            trim: Some(crate::options::TrimRange {
                start: 0.0,
                end: 30.0,
                precise: false,
            }),
            ..numbered
        };
        let args = run(&clip, prefs(FileNameStyle::Title, None));
        assert!(has_pair(
            &args,
            "-o",
            &format!("007 - {TITLE_CLIP_TEMPLATE}")
        ));
        let args = run(&clip, prefs(FileNameStyle::ChannelTitle, None));
        assert!(has_pair(
            &args,
            "-o",
            &format!("007 - {CHANNEL_CLIP_TEMPLATE}")
        ));

        // Every style names the extension and keeps the title capped.
        for template in [
            OUTPUT_TEMPLATE,
            CLIP_TEMPLATE,
            TITLE_TEMPLATE,
            TITLE_CLIP_TEMPLATE,
            CHANNEL_TEMPLATE,
            CHANNEL_CLIP_TEMPLATE,
        ] {
            assert!(template.ends_with(".%(ext)s"), "{template}");
            assert!(template.contains("%(title)."), "{template}");
        }
    }

    fn run(options: &DownloadOptions, prefs: DownloadPrefs) -> Vec<String> {
        let url = Url::parse("https://www.youtube.com/watch?v=jNQXAC9IVRw").unwrap();
        strings(&download_args(
            &tools(),
            Source::Url(&url),
            None,
            options,
            prefs,
            NetworkArgs::default(),
            paths(),
        ))
    }

    /// Flags only the new options add; a plain download has none of them.
    const EXTRA_FLAGS: [&str; 7] = [
        "--split-chapters",
        "--sponsorblock-mark",
        "--sponsorblock-remove",
        "--convert-subs",
        "--write-thumbnail",
        "--convert-thumbnails",
        "--concurrent-fragments",
    ];

    #[test]
    fn plain_downloads_print_the_height_and_nothing_extra() {
        let args = run(&DownloadOptions::default(), DownloadPrefs::default());
        assert!(has_pair(&args, "--print", HEIGHT_PRINT));
        assert!(has_pair(&args, "--print", FILE_PRINT));
        for flag in EXTRA_FLAGS {
            assert!(!args.contains(&flag.to_owned()), "{flag}");
        }
        assert_eq!(args.iter().filter(|a| *a == "-o").count(), 1);
    }

    #[test]
    fn subtitle_and_thumbnail_files() {
        // Subtitle files without subtitle languages: nothing to keep.
        let files = DownloadOptions {
            subtitle_files: true,
            ..DownloadOptions::default()
        };
        assert!(!run(&files, DownloadPrefs::default()).contains(&"--convert-subs".to_owned()));

        // Languages without files: embedded only, as before.
        let subs = DownloadOptions {
            subtitle_langs: vec!["en".into()],
            ..DownloadOptions::default()
        };
        assert!(!run(&subs, DownloadPrefs::default()).contains(&"--convert-subs".to_owned()));

        let both = DownloadOptions {
            subtitle_files: true,
            ..subs.clone()
        };
        let args = run(&both, DownloadPrefs::default());
        assert!(has_pair(&args, "--convert-subs", "srt"));
        assert!(
            args.contains(&"--write-subs".to_owned()) && args.contains(&"--embed-subs".to_owned())
        );

        // An audio preset has no subtitles, so no subtitle files either.
        let audio = DownloadOptions {
            preset: crate::preset::Preset::Mp3,
            ..both
        };
        assert!(!run(&audio, DownloadPrefs::default()).contains(&"--convert-subs".to_owned()));

        let thumb = DownloadOptions {
            thumbnail_file: true,
            ..DownloadOptions::default()
        };
        let args = run(&thumb, DownloadPrefs::default());
        assert!(args.contains(&"--write-thumbnail".to_owned()));
        assert!(has_pair(&args, "--convert-thumbnails", "jpg"));
        assert!(
            args.contains(&"--embed-thumbnail".to_owned()),
            "still embedded"
        );
        // A thumbnail file without a cover inside: no cover, no remux.
        let file_only = DownloadOptions {
            embed_thumbnail: false,
            ..thumb
        };
        let args = run(&file_only, DownloadPrefs::default());
        assert!(args.contains(&"--write-thumbnail".to_owned()));
        assert!(!args.contains(&"--embed-thumbnail".to_owned()));
        assert!(!args.contains(&"--remux-video".to_owned()));
    }

    #[test]
    fn sponsor_block_marks_or_removes() {
        let mark = DownloadOptions {
            sponsor_block: SponsorBlock::Mark,
            ..DownloadOptions::default()
        };
        let args = run(&mark, DownloadPrefs::default());
        assert!(has_pair(&args, "--sponsorblock-mark", SPONSOR_CATEGORIES));
        assert!(!args.contains(&"--sponsorblock-remove".to_owned()));

        let remove = DownloadOptions {
            sponsor_block: SponsorBlock::Remove,
            ..DownloadOptions::default()
        };
        let args = run(&remove, DownloadPrefs::default());
        assert!(has_pair(&args, "--sponsorblock-remove", SPONSOR_CATEGORIES));
        assert!(!args.contains(&"--sponsorblock-mark".to_owned()));
    }

    #[test]
    fn chapter_files_go_into_one_folder() {
        let split = DownloadOptions {
            split_chapters: true,
            ..DownloadOptions::default()
        };
        let style = |file_names| DownloadPrefs {
            file_names,
            ..DownloadPrefs::default()
        };
        let args = run(&split, DownloadPrefs::default());
        assert!(args.contains(&"--split-chapters".to_owned()));
        // The whole file keeps its usual name; the chapters get their own template.
        assert!(has_pair(&args, "-o", OUTPUT_TEMPLATE));
        assert!(has_pair(
            &args,
            "-o",
            &format!("chapter:{CHAPTER_FOLDER}/{CHAPTER_FILE}")
        ));
        let args = run(&split, style(FileNameStyle::Title));
        assert!(has_pair(
            &args,
            "-o",
            &format!("chapter:{TITLE_CHAPTER_FOLDER}/{CHAPTER_FILE}")
        ));
        let args = run(&split, style(FileNameStyle::ChannelTitle));
        assert!(has_pair(
            &args,
            "-o",
            &format!("chapter:{CHANNEL_CHAPTER_FOLDER}/{CHAPTER_FILE}")
        ));

        // A playlist number goes in front of the folder, as for the whole file.
        let numbered = DownloadOptions {
            number: Some(crate::options::FileNumber { value: 3, width: 2 }),
            ..split.clone()
        };
        let args = run(&numbered, DownloadPrefs::default());
        assert!(has_pair(
            &args,
            "-o",
            &format!("chapter:03 - {CHAPTER_FOLDER}/{CHAPTER_FILE}")
        ));
        assert!(has_pair(&args, "-o", &format!("03 - {OUTPUT_TEMPLATE}")));

        // Each folder template names the video; each chapter file its number,
        // title and extension, inside one folder.
        for folder in [CHAPTER_FOLDER, TITLE_CHAPTER_FOLDER, CHANNEL_CHAPTER_FOLDER] {
            assert!(
                folder.contains("%(title).") && !folder.contains('/'),
                "{folder}"
            );
        }
        assert!(CHAPTER_FILE.starts_with("%(section_number)02d - %(section_title|Chapter)."));
        assert!(CHAPTER_FILE.ends_with(".%(ext)s") && !CHAPTER_FILE.contains('/'));
    }

    #[test]
    fn clips_are_never_split_or_cut_by_sponsor_block() {
        let clip = DownloadOptions {
            trim: Some(crate::options::TrimRange {
                start: 10.0,
                end: 40.0,
                precise: false,
            }),
            split_chapters: true,
            sponsor_block: SponsorBlock::Remove,
            thumbnail_file: true,
            ..DownloadOptions::default()
        };
        let args = run(&clip, DownloadPrefs::default());
        for flag in [
            "--split-chapters",
            "--sponsorblock-mark",
            "--sponsorblock-remove",
        ] {
            assert!(!args.contains(&flag.to_owned()), "{flag}");
        }
        assert!(!args.iter().any(|a| a.starts_with("chapter:")));
        assert!(has_pair(&args, "-o", CLIP_TEMPLATE));
        // A clip's thumbnail file is still saved.
        assert!(args.contains(&"--write-thumbnail".to_owned()));
    }

    #[test]
    fn fragments_at_once_only_above_one() {
        let options = DownloadOptions::default();
        for n in [0, 1] {
            let prefs = DownloadPrefs {
                concurrent_fragments: n,
                ..DownloadPrefs::default()
            };
            assert!(!run(&options, prefs).contains(&"--concurrent-fragments".to_owned()));
        }
        let prefs = DownloadPrefs {
            concurrent_fragments: 4,
            ..DownloadPrefs::default()
        };
        assert!(has_pair(
            &run(&options, prefs),
            "--concurrent-fragments",
            "4"
        ));
    }
}
