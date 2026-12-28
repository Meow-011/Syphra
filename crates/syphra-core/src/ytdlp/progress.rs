//! Parsing Syphra's tagged yt-dlp output lines and folding them into one progress view.
//!
//! A merged download is several streams in a row (video, then audio, then a merge).
//! [`ProgressTracker`] combines them into a single overall percentage using the
//! stream sizes yt-dlp reports up front (the "plan"), so the bar doesn't restart.

use serde::Serialize;
use serde_json::Value;
use ts_rs::TS;

use super::args::{MARK_FILE, MARK_HEIGHT, MARK_PLAN, MARK_POSTPROCESS, MARK_PROGRESS};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = crate::BINDINGS_DIR)]
pub enum Stage {
    /// Waiting for a free download slot.
    Queued,
    /// Starting yt-dlp / extracting (can take several seconds).
    Preparing,
    DownloadingVideo,
    DownloadingAudio,
    /// A single stream with both video and audio, or an unknown kind.
    Downloading,
    /// Recording a live stream: no total, so no percentage (see `recorded_secs`).
    Recording,
    /// Post-processing: merging, converting audio, fixing containers...
    Processing,
    /// Moving the finished file into the destination folder.
    Finalizing,
}

#[derive(Debug, Clone, PartialEq, Serialize, TS)]
#[serde(rename_all = "camelCase")]
#[ts(export, export_to = crate::BINDINGS_DIR)]
pub struct ProgressSnapshot {
    pub stage: Stage,
    /// Overall progress across all streams, 0–100. `None` while unknown.
    pub percent: Option<f64>,
    pub downloaded_bytes: Option<f64>,
    pub total_bytes: Option<f64>,
    /// Bytes per second.
    pub speed: Option<f64>,
    /// Seconds remaining for the whole download.
    pub eta: Option<f64>,
    /// 1-based index of the stream being downloaded (0 before the first one starts).
    pub stream_index: u32,
    pub stream_count: u32,
    /// yt-dlp postprocessor name while processing (Merger, ExtractAudio, ...).
    pub postprocessor: Option<String>,
    /// A live recording: how many seconds of the stream it holds so far.
    pub recorded_secs: Option<f64>,
}

impl ProgressSnapshot {
    /// A job that is waiting for a free download slot. Only the tests' fake
    /// downloads report it: the queue shows waiting jobs by their status.
    #[cfg(test)]
    pub fn queued() -> Self {
        Self {
            stage: Stage::Queued,
            percent: None,
            downloaded_bytes: None,
            total_bytes: None,
            speed: None,
            eta: None,
            stream_index: 0,
            stream_count: 0,
            postprocessor: None,
            recorded_secs: None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StreamKind {
    Video,
    Audio,
    Muxed,
    Unknown,
}

impl StreamKind {
    fn from_codecs(vcodec: Option<&str>, acodec: Option<&str>) -> Self {
        let none = |c: Option<&str>| c == Some("none");
        let some = |c: Option<&str>| c.is_some_and(|c| c != "none");
        if none(vcodec) {
            Self::Audio
        } else if none(acodec) {
            Self::Video
        } else if some(vcodec) && some(acodec) {
            Self::Muxed
        } else {
            Self::Unknown
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct DownloadTick {
    pub format_id: Option<String>,
    pub kind: StreamKind,
    /// `downloading`, `finished` or `error`.
    pub status: String,
    pub downloaded: Option<f64>,
    /// `total_bytes`, or `total_bytes_estimate` when the exact size is unknown.
    pub total: Option<f64>,
    pub speed: Option<f64>,
    pub eta: Option<f64>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct PlannedStream {
    pub format_id: String,
    pub kind: StreamKind,
    pub size: Option<f64>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum OutputLine {
    Download(DownloadTick),
    Postprocess {
        name: String,
        status: String,
    },
    Plan(Vec<PlannedStream>),
    FinalPath(String),
    /// Height of the saved video in pixels; `None` when yt-dlp doesn't know it.
    Height(Option<u32>),
    Other,
}

/// A line of FFmpeg's `-progress` output while it records a live stream: one
/// `key=value` per line, in a block every second.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum RecordingLine {
    /// Seconds of the stream recorded so far.
    Time(f64),
    /// Bytes written so far.
    Size(f64),
    /// FFmpeg has stopped recording (`progress=end`).
    Ended,
    /// Another key of the block, or a value not known yet (`N/A`).
    Other,
}

/// The other keys of a `-progress` block (with `stream_*` ones).
const FFMPEG_PROGRESS_KEYS: [&str; 7] = [
    "frame",
    "fps",
    "bitrate",
    "out_time_ms",
    "out_time",
    "dup_frames",
    "drop_frames",
];

/// FFmpeg's `-progress` lines, which reach yt-dlp's standard output as they
/// are. `None` for any other line.
pub fn parse_recording(line: &str) -> Option<RecordingLine> {
    let (key, value) = line.split_once('=')?;
    let value = number(value).filter(|v| *v >= 0.0);
    Some(match key {
        "out_time_us" => value.map_or(RecordingLine::Other, |us| RecordingLine::Time(us / 1e6)),
        "total_size" => value.map_or(RecordingLine::Other, RecordingLine::Size),
        "progress" if line == "progress=end" => RecordingLine::Ended,
        "progress" | "speed" => RecordingLine::Other,
        k if FFMPEG_PROGRESS_KEYS.contains(&k) || k.starts_with("stream_") => RecordingLine::Other,
        _ => return None,
    })
}

/// Postprocessors yt-dlp runs before the download starts: SponsorBlock's lookup,
/// and converting subtitles and thumbnails as they arrive. They don't mean the
/// download is done, so the stage stays as it was.
const BEFORE_DOWNLOAD: [&str; 3] = ["SponsorBlock", "SubtitlesConvertor", "ThumbnailsConvertor"];

fn field(raw: &str) -> Option<&str> {
    let raw = raw.trim();
    (!raw.is_empty() && raw != "NA" && raw != "None").then_some(raw)
}

fn number(raw: &str) -> Option<f64> {
    field(raw)?.parse::<f64>().ok().filter(|n| n.is_finite())
}

pub fn parse_line(line: &str) -> OutputLine {
    if let Some(rest) = line.strip_prefix(MARK_PROGRESS) {
        let f: Vec<&str> = rest.split('|').collect();
        if f.len() == 9 {
            return OutputLine::Download(DownloadTick {
                format_id: field(f[0]).map(str::to_owned),
                kind: StreamKind::from_codecs(field(f[1]), field(f[2])),
                status: field(f[3]).unwrap_or("downloading").to_owned(),
                downloaded: number(f[4]),
                total: number(f[5]).or_else(|| number(f[6])),
                speed: number(f[7]),
                eta: number(f[8]),
            });
        }
    } else if let Some(rest) = line.strip_prefix(MARK_POSTPROCESS) {
        if let Some((name, status)) = rest.split_once('|') {
            return OutputLine::Postprocess {
                name: name.trim().to_owned(),
                status: status.trim().to_owned(),
            };
        }
    } else if let Some(rest) = line.strip_prefix(MARK_PLAN) {
        // `NA` when there is no requested_formats list (single-stream downloads).
        let plan = serde_json::from_str::<Vec<Value>>(rest.trim())
            .unwrap_or_default()
            .iter()
            .filter_map(|f| {
                let s = |k: &str| f.get(k).and_then(Value::as_str);
                Some(PlannedStream {
                    format_id: s("format_id")?.to_owned(),
                    kind: StreamKind::from_codecs(s("vcodec"), s("acodec")),
                    size: f
                        .get("filesize")
                        .and_then(Value::as_f64)
                        .or_else(|| f.get("filesize_approx").and_then(Value::as_f64)),
                })
            })
            .collect();
        return OutputLine::Plan(plan);
    } else if let Some(rest) = line.strip_prefix(MARK_FILE)
        && let Ok(path) = serde_json::from_str::<String>(rest.trim())
    {
        return OutputLine::FinalPath(path);
    } else if let Some(rest) = line.strip_prefix(MARK_HEIGHT) {
        // A whole number of pixels; some sites report it as a float.
        let height = number(rest)
            .filter(|h| (1.0..=f64::from(u32::MAX)).contains(h))
            .map(|h| h.round() as u32);
        return OutputLine::Height(height);
    }
    OutputLine::Other
}

#[derive(Debug, Clone)]
struct StreamState {
    format_id: Option<String>,
    downloaded: f64,
    total: Option<f64>,
    finished: bool,
}

impl StreamState {
    fn done_bytes(&self) -> f64 {
        if self.finished {
            self.total.unwrap_or(self.downloaded)
        } else {
            self.downloaded
        }
    }
}

/// Accumulates parsed lines into [`ProgressSnapshot`]s.
#[derive(Debug, Clone, Default)]
pub struct ProgressTracker {
    plan: Vec<PlannedStream>,
    streams: Vec<StreamState>,
    current: Option<usize>,
    stage: Option<Stage>,
    postprocessor: Option<String>,
    speed: Option<f64>,
    eta: Option<f64>,
    /// A live recording: seconds and bytes recorded so far.
    recorded_secs: Option<f64>,
    recorded_bytes: Option<f64>,
}

impl ProgressTracker {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn stage(&self) -> Stage {
        self.stage.unwrap_or(Stage::Preparing)
    }

    pub fn set_plan(&mut self, plan: Vec<PlannedStream>) {
        self.plan = plan;
    }

    pub fn on_tick(&mut self, tick: DownloadTick) {
        // Once recording, the only tick is yt-dlp's "finished" when FFmpeg stops:
        // the recording's own figures stay.
        if self.is_recording() {
            return;
        }
        let index = match self
            .streams
            .iter()
            .position(|s| s.format_id.is_some() && s.format_id == tick.format_id)
        {
            Some(i) => i,
            None => {
                self.streams.push(StreamState {
                    format_id: tick.format_id.clone(),
                    downloaded: 0.0,
                    total: None,
                    finished: false,
                });
                self.streams.len() - 1
            }
        };
        // Streams before the current one are complete even if their "finished"
        // line was throttled away.
        for earlier in &mut self.streams[..index] {
            earlier.finished = true;
        }

        let stream = &mut self.streams[index];
        if let Some(d) = tick.downloaded {
            stream.downloaded = d;
        }
        if tick.total.is_some() {
            stream.total = tick.total;
        }
        if tick.status == "finished" {
            stream.finished = true;
            stream.total = stream.total.or(Some(stream.downloaded));
            self.speed = None;
            self.eta = None;
        } else {
            self.speed = tick.speed;
            self.eta = tick.eta;
        }

        self.current = Some(index);
        self.postprocessor = None;
        self.stage = Some(match tick.kind {
            StreamKind::Video => Stage::DownloadingVideo,
            StreamKind::Audio => Stage::DownloadingAudio,
            StreamKind::Muxed | StreamKind::Unknown => Stage::Downloading,
        });
    }

    pub fn on_postprocess(&mut self, name: String, status: &str) {
        if status == "finished" || BEFORE_DOWNLOAD.contains(&name.as_str()) {
            return;
        }
        for s in &mut self.streams {
            s.finished = true;
        }
        self.stage = Some(Stage::Processing);
        self.postprocessor = Some(name);
        self.speed = None;
        self.eta = None;
    }

    /// A line of FFmpeg's `-progress` output (see [`parse_recording`]).
    pub fn on_recording(&mut self, line: RecordingLine) {
        match line {
            RecordingLine::Time(secs) => self.recorded_secs = Some(secs),
            RecordingLine::Size(bytes) => self.recorded_bytes = Some(bytes),
            RecordingLine::Ended => {
                // The stream ended, or FFmpeg was told to stop: what follows is
                // saving the recording.
                if self.is_recording() {
                    self.set_saving();
                }
                return;
            }
            RecordingLine::Other => return,
        }
        if !matches!(self.stage, Some(Stage::Processing | Stage::Finalizing)) {
            self.stage = Some(Stage::Recording);
        }
    }

    /// FFmpeg has reported recording something.
    pub fn is_recording(&self) -> bool {
        self.recorded_secs.is_some() || self.recorded_bytes.is_some()
    }

    /// The recording was asked to end: what follows is saving it.
    pub fn set_saving(&mut self) {
        self.stage = Some(Stage::Processing);
        self.postprocessor = None;
    }

    pub fn set_finalizing(&mut self) {
        self.stage = Some(Stage::Finalizing);
        self.postprocessor = None;
        self.speed = None;
        self.eta = None;
    }

    fn state_for(&self, format_id: &str) -> Option<&StreamState> {
        self.streams
            .iter()
            .find(|s| s.format_id.as_deref() == Some(format_id))
    }

    /// `(done, total)` in bytes when the size of every stream is known.
    fn byte_totals(&self) -> (f64, Option<f64>) {
        let mut done = 0.0;
        let mut total = Some(0.0);
        if self.plan.is_empty() {
            for s in &self.streams {
                done += s.done_bytes();
                total = total.zip(s.total).map(|(a, b)| a + b);
            }
        } else {
            for p in &self.plan {
                let state = self.state_for(&p.format_id);
                let size = state.and_then(|s| s.total).or(p.size);
                total = total.zip(size).map(|(a, b)| a + b);
                done += state.map_or(0.0, StreamState::done_bytes);
            }
        }
        (done, total.filter(|t| *t > 0.0))
    }

    pub fn snapshot(&self) -> ProgressSnapshot {
        let stage = self.stage();
        let stream_count = self.plan.len().max(self.streams.len()).max(1) as u32;
        let stream_index = self.current.map_or(0, |i| {
            let planned = self.streams[i]
                .format_id
                .as_deref()
                .and_then(|id| self.plan.iter().position(|p| p.format_id == id));
            planned.unwrap_or(i) as u32 + 1
        });

        let (done, total) = self.byte_totals();
        if self.is_recording() {
            // No total: what's recorded is the whole of it so far.
            return ProgressSnapshot {
                stage,
                percent: matches!(stage, Stage::Processing | Stage::Finalizing).then_some(100.0),
                downloaded_bytes: self.recorded_bytes,
                total_bytes: None,
                speed: None,
                eta: None,
                stream_index,
                stream_count,
                postprocessor: self.postprocessor.clone(),
                recorded_secs: self.recorded_secs,
            };
        }
        let percent = match stage {
            Stage::Processing | Stage::Finalizing => Some(100.0),
            Stage::Queued | Stage::Preparing | Stage::Recording => None,
            _ => total
                .map(|t| (done / t * 100.0).clamp(0.0, 100.0))
                .or_else(|| {
                    // Sizes unknown: weight streams equally.
                    let s = &self.streams[self.current?];
                    let fraction = s.total.filter(|t| *t > 0.0).map(|t| s.downloaded / t)?;
                    let finished_before = (stream_index.saturating_sub(1)) as f64;
                    Some(
                        ((finished_before + fraction) / stream_count as f64 * 100.0)
                            .clamp(0.0, 100.0),
                    )
                }),
        };
        let eta = match (total, self.speed) {
            (Some(t), Some(speed)) if speed > 0.0 => Some(((t - done) / speed).max(0.0)),
            _ => self.eta,
        };

        ProgressSnapshot {
            stage,
            percent,
            downloaded_bytes: (done > 0.0).then_some(done),
            total_bytes: total,
            speed: self.speed,
            eta,
            stream_index,
            stream_count,
            postprocessor: self.postprocessor.clone(),
            recorded_secs: None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_a_recordings_progress_from_ffmpeg() {
        let block = "frame=245\nfps=25.00\nstream_0_0_q=-1.0\nbitrate=561.4kbits/s\ntotal_size=1310720\nout_time_us=18680000\nout_time_ms=18680000\nout_time=00:00:18.680000\ndup_frames=0\ndrop_frames=0\nspeed=1.01x\nprogress=continue";
        let lines: Vec<_> = block
            .lines()
            .map(|l| parse_recording(l).expect(l))
            .collect();
        assert!(lines.contains(&RecordingLine::Size(1_310_720.0)));
        assert!(lines.contains(&RecordingLine::Time(18.68)));
        assert_eq!(
            lines.iter().filter(|l| **l != RecordingLine::Other).count(),
            2
        );
        assert_eq!(parse_recording("progress=end"), Some(RecordingLine::Ended));
        assert_eq!(
            parse_recording("out_time_us=N/A"),
            Some(RecordingLine::Other)
        );
        assert_eq!(
            parse_recording("total_size=N/A"),
            Some(RecordingLine::Other)
        );
        // Not FFmpeg's: yt-dlp's own lines and anything else.
        assert_eq!(parse_recording("SYPHRA_PP|FixupM3u8|started"), None);
        assert_eq!(parse_recording("title=x"), None);
        assert_eq!(parse_recording("[download] Destination: a=b.mp4"), None);
    }

    #[test]
    fn a_recording_shows_time_and_size_without_a_percentage() {
        let mut t = ProgressTracker::new();
        assert!(!t.is_recording());
        t.on_recording(RecordingLine::Other);
        assert_eq!(t.stage(), Stage::Preparing);
        t.on_recording(RecordingLine::Time(12.5));
        t.on_recording(RecordingLine::Size(4096.0));
        let s = t.snapshot();
        assert_eq!(s.stage, Stage::Recording);
        assert_eq!(
            (s.percent, s.recorded_secs, s.downloaded_bytes),
            (None, Some(12.5), Some(4096.0))
        );
        assert_eq!((s.total_bytes, s.eta), (None, None));

        // Stopped: saving, then yt-dlp's closing tick and FFmpeg's last block
        // don't bring "recording" back.
        t.set_saving();
        t.on_tick(tick("SYPHRA_P|598|avc1|mp4a|finished|5000|5000|NA|NA|NA"));
        t.on_recording(RecordingLine::Time(13.0));
        let s = t.snapshot();
        assert_eq!(
            (s.stage, s.percent, s.recorded_secs),
            (Stage::Processing, Some(100.0), Some(13.0))
        );
        assert_eq!(s.downloaded_bytes, Some(4096.0));
        t.on_postprocess("FixupM3u8".into(), "started");
        assert_eq!(t.snapshot().postprocessor.as_deref(), Some("FixupM3u8"));

        // A stream that ends by itself is being saved from FFmpeg's last block.
        let mut t = ProgressTracker::new();
        t.on_recording(RecordingLine::Ended);
        assert_eq!(t.stage(), Stage::Preparing, "nothing was recorded");
        t.on_recording(RecordingLine::Time(60.0));
        t.on_recording(RecordingLine::Ended);
        assert_eq!(t.stage(), Stage::Processing);
    }

    fn tick(line: &str) -> DownloadTick {
        match parse_line(line) {
            OutputLine::Download(t) => t,
            other => panic!("not a tick: {other:?}"),
        }
    }

    #[test]
    fn parses_tagged_lines() {
        let t = tick("SYPHRA_P|395|av01.0.00M.08|none|downloading|1024|223779|NA|51200.5|4");
        assert_eq!(t.format_id.as_deref(), Some("395"));
        assert_eq!(t.kind, StreamKind::Video);
        assert_eq!(t.downloaded, Some(1024.0));
        assert_eq!(t.total, Some(223_779.0));
        assert_eq!(t.speed, Some(51_200.5));
        assert_eq!(t.eta, Some(4.0));

        // Estimate used when the exact size is missing.
        let t = tick("SYPHRA_P|251|none|opus|downloading|10|NA|2000.0|NA|NA");
        assert_eq!(
            (t.kind, t.total, t.speed),
            (StreamKind::Audio, Some(2000.0), None)
        );

        assert_eq!(
            parse_line("SYPHRA_PP|Merger|started"),
            OutputLine::Postprocess {
                name: "Merger".into(),
                status: "started".into()
            }
        );
        assert_eq!(
            parse_line(r#"SYPHRA_F "C:\\Downloads\\\u0e40\u0e1e\u0e25\u0e07 [x].mp4""#),
            OutputLine::FinalPath(r"C:\Downloads\เพลง [x].mp4".into())
        );
        assert_eq!(parse_line("SYPHRA_PLAN NA"), OutputLine::Plan(vec![]));
        assert_eq!(parse_line("SYPHRA_PLAN []"), OutputLine::Plan(vec![]));
        assert_eq!(parse_line("WARNING: something"), OutputLine::Other);
        assert_eq!(parse_line("SYPHRA_P|too|few"), OutputLine::Other);
    }

    #[test]
    fn parses_the_saved_height() {
        assert_eq!(parse_line("SYPHRA_H 1080"), OutputLine::Height(Some(1080)));
        assert_eq!(parse_line("SYPHRA_H 360\r"), OutputLine::Height(Some(360)));
        assert_eq!(parse_line("SYPHRA_H 720.0"), OutputLine::Height(Some(720)));
        // Audio and sites that don't say: unknown, never an error.
        for unknown in ["NA", "None", "", "tall", "-5", "0", "NaN", "1e99"] {
            assert_eq!(
                parse_line(&format!("SYPHRA_H {unknown}")),
                OutputLine::Height(None),
                "{unknown:?}"
            );
        }
    }

    #[test]
    fn merged_download_is_one_continuous_percentage() {
        let mut t = ProgressTracker::new();
        assert_eq!(t.snapshot().stage, Stage::Preparing);
        assert_eq!(t.snapshot().percent, None);

        let OutputLine::Plan(plan) = parse_line(
            r#"SYPHRA_PLAN [{"format_id": "395", "vcodec": "av01", "acodec": "none", "filesize": 750, "filesize_approx": 750}, {"format_id": "251", "vcodec": "none", "acodec": "opus", "filesize": null, "filesize_approx": 250}]"#,
        ) else {
            panic!()
        };
        t.set_plan(plan);

        t.on_tick(tick("SYPHRA_P|395|av01|none|downloading|375|750|NA|100|3"));
        let s = t.snapshot();
        assert_eq!(s.stage, Stage::DownloadingVideo);
        assert_eq!((s.stream_index, s.stream_count), (1, 2));
        assert_eq!(s.percent, Some(37.5)); // 375 of 750 + 250
        assert_eq!(s.eta, Some(6.25)); // (1000 - 375) / 100

        // The video's "finished" line was throttled away; audio starts.
        t.on_tick(tick("SYPHRA_P|251|none|opus|downloading|125|250|NA|50|2"));
        let s = t.snapshot();
        assert_eq!(s.stage, Stage::DownloadingAudio);
        assert_eq!(s.stream_index, 2);
        assert_eq!(s.percent, Some(87.5)); // (750 + 125) / 1000

        t.on_postprocess("Merger".into(), "started");
        let s = t.snapshot();
        assert_eq!((s.stage, s.percent), (Stage::Processing, Some(100.0)));
        assert_eq!(s.postprocessor.as_deref(), Some("Merger"));
    }

    #[test]
    fn steps_before_the_download_are_not_processing() {
        let mut t = ProgressTracker::new();
        t.on_postprocess("SponsorBlock".into(), "started");
        let s = t.snapshot();
        assert_eq!(
            (s.stage, s.percent, s.postprocessor),
            (Stage::Preparing, None, None)
        );
        t.on_tick(tick("SYPHRA_P|18|avc1|mp4a|downloading|50|100|NA|10|5"));
        t.on_postprocess("SubtitlesConvertor".into(), "started");
        t.on_postprocess("ThumbnailsConvertor".into(), "processing");
        assert_eq!(t.snapshot().stage, Stage::Downloading);
        assert_eq!(t.snapshot().percent, Some(50.0));
        // Steps after the download still show as processing.
        t.on_postprocess("SplitChapters".into(), "started");
        assert_eq!(t.snapshot().stage, Stage::Processing);
    }

    #[test]
    fn single_stream_without_plan() {
        let mut t = ProgressTracker::new();
        t.set_plan(vec![]);
        t.on_tick(tick(
            "SYPHRA_P|140|none|mp4a.40.2|downloading|50|200|NA|25|6",
        ));
        let s = t.snapshot();
        assert_eq!((s.stream_index, s.stream_count), (1, 1));
        assert_eq!(s.percent, Some(25.0));
        t.on_tick(tick(
            "SYPHRA_P|140|none|mp4a.40.2|finished|200|200|NA|NA|NA",
        ));
        assert_eq!(t.snapshot().percent, Some(100.0));
    }

    #[test]
    fn unknown_sizes_fall_back_to_equal_weights() {
        let mut t = ProgressTracker::new();
        t.set_plan(vec![
            PlannedStream {
                format_id: "v".into(),
                kind: StreamKind::Video,
                size: None,
            },
            PlannedStream {
                format_id: "a".into(),
                kind: StreamKind::Audio,
                size: None,
            },
        ]);
        t.on_tick(tick("SYPHRA_P|v|vp9|none|downloading|50|100|NA|NA|NA"));
        // v's total is known from the tick but a's isn't: 0.5 of the first half.
        assert_eq!(t.snapshot().percent, Some(25.0));
    }
}
