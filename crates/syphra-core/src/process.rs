//! Spawning external tools so that killing them also kills everything they started.
//!
//! yt-dlp launches ffmpeg (and deno). Killing only yt-dlp would leave ffmpeg running
//! and, on Windows, holding locks on the temp files. Each child therefore runs inside a
//! Job Object (Windows) or its own process group (Unix), and is killed when dropped.

use std::{
    ffi::OsString,
    io,
    path::Path,
    process::{ExitStatus, Stdio},
    time::Duration,
};

use process_wrap::tokio::{ChildWrapper, CommandWrap, KillOnDrop};
use tokio::{
    io::{AsyncBufReadExt, AsyncRead, BufReader},
    sync::mpsc,
};

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// Changes to the environment a child inherits: variables to set, then ones to
/// remove.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ChildEnv {
    pub set: Vec<(&'static str, OsString)>,
    pub remove: Vec<&'static str>,
}

/// One line of child output, decoded as UTF-8 (lossily, so odd bytes never abort reading).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StreamLine {
    Stdout(String),
    Stderr(String),
}

/// A running child process plus the merged stream of its output lines.
pub struct Child {
    inner: Box<dyn ChildWrapper>,
    pub lines: mpsc::Receiver<StreamLine>,
}

impl Child {
    /// Start killing the whole process tree (does not wait).
    pub fn kill(&mut self) -> io::Result<()> {
        self.inner.start_kill()
    }

    /// Wait until the process and everything it spawned have exited.
    pub async fn wait(&mut self) -> io::Result<ExitStatus> {
        self.inner.wait().await
    }
}

fn command(program: &Path, args: &[OsString], env: &ChildEnv) -> CommandWrap {
    let mut cmd = CommandWrap::with_new(program, |c| {
        c.args(args)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .env("PYTHONUTF8", "1")
            .env("PYTHONIOENCODING", "utf-8");
        for (name, value) in &env.set {
            c.env(name, value);
        }
        for name in &env.remove {
            c.env_remove(name);
        }
    });
    #[cfg(windows)]
    {
        use process_wrap::tokio::{CreationFlags, JobObject};
        cmd.wrap(CreationFlags(CREATE_NO_WINDOW));
        cmd.wrap(JobObject);
    }
    #[cfg(unix)]
    {
        use process_wrap::tokio::ProcessGroup;
        cmd.wrap(ProcessGroup::leader());
    }
    cmd.wrap(KillOnDrop);
    cmd
}

/// Spawn `program` and stream its stdout/stderr lines through [`Child::lines`].
pub fn spawn(program: &Path, args: &[OsString], env: &ChildEnv) -> io::Result<Child> {
    let mut inner = command(program, args, env).spawn()?;
    let (tx, rx) = mpsc::channel(512);
    if let Some(out) = inner.stdout().take() {
        tokio::spawn(pump(out, tx.clone(), StreamLine::Stdout));
    }
    if let Some(err) = inner.stderr().take() {
        tokio::spawn(pump(err, tx, StreamLine::Stderr));
    }
    Ok(Child { inner, lines: rx })
}

async fn pump<R: AsyncRead + Unpin>(
    reader: R,
    tx: mpsc::Sender<StreamLine>,
    wrap: fn(String) -> StreamLine,
) {
    let mut reader = BufReader::new(reader);
    let mut buf = Vec::with_capacity(1024);
    loop {
        buf.clear();
        match reader.read_until(b'\n', &mut buf).await {
            Ok(0) | Err(_) => break,
            Ok(_) => {
                let line = String::from_utf8_lossy(&buf)
                    .trim_end_matches(['\r', '\n'])
                    .to_owned();
                if tx.send(wrap(line)).await.is_err() {
                    break;
                }
            }
        }
    }
}

/// Output of a short-lived command.
#[derive(Debug)]
pub struct Captured {
    pub status: ExitStatus,
    pub stdout: String,
    pub stderr: Vec<String>,
}

#[derive(Debug, thiserror::Error)]
pub enum CaptureError {
    #[error("could not start process: {0}")]
    Spawn(io::Error),
    #[error("process I/O failed: {0}")]
    Io(io::Error),
    #[error("timed out after {0:?}")]
    Timeout(Duration),
}

/// Run a command to completion, killing the whole tree if it exceeds `timeout`.
pub async fn run_capture(
    program: &Path,
    args: &[OsString],
    env: &ChildEnv,
    timeout: Duration,
) -> Result<Captured, CaptureError> {
    let mut child = spawn(program, args, env).map_err(CaptureError::Spawn)?;
    let mut stdout = String::new();
    let mut stderr = Vec::new();

    let collect = async {
        while let Some(line) = child.lines.recv().await {
            match line {
                StreamLine::Stdout(l) => {
                    if !stdout.is_empty() {
                        stdout.push('\n');
                    }
                    stdout.push_str(&l);
                }
                StreamLine::Stderr(l) => stderr.push(l),
            }
        }
        child.wait().await
    };
    let result = tokio::time::timeout(timeout, collect).await;

    match result {
        Ok(Ok(status)) => Ok(Captured {
            status,
            stdout,
            stderr,
        }),
        Ok(Err(e)) => Err(CaptureError::Io(e)),
        Err(_) => {
            let _ = child.kill();
            let _ = child.wait().await;
            Err(CaptureError::Timeout(timeout))
        }
    }
}
