//! Spawning external tools so that killing them also kills everything they started.
//!
//! yt-dlp launches ffmpeg (and deno). Killing only yt-dlp would leave ffmpeg running
//! and, on Windows, holding locks on the temp files. Each child therefore runs inside a
//! Job Object (Windows) or its own process group (Unix), and is killed when dropped.
//!
//! A child can also be asked to stop as if Ctrl+C had been pressed
//! ([`Child::interrupt`]): that's how yt-dlp ends a live recording and keeps it.

use std::{
    ffi::OsString,
    io,
    path::{Path, PathBuf},
    process::{ExitStatus, Stdio},
    sync::OnceLock,
    time::Duration,
};

use process_wrap::tokio::{ChildWrapper, CommandWrap, KillOnDrop};
use tokio::{
    io::{AsyncBufReadExt, AsyncRead, BufReader},
    sync::mpsc,
};

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// What Syphra's executable is started with to send a child Ctrl+C on Windows
/// (see [`interrupt_helper`]), followed by the child's process id.
pub const INTERRUPT_HELPER_ARG: &str = "--syphra-interrupt";

/// The program that sends Ctrl+C on Windows: Syphra's own executable.
static INTERRUPT_HELPER: OnceLock<PathBuf> = OnceLock::new();

/// Name the program [`Child::interrupt`] starts on Windows to send Ctrl+C: an
/// executable that calls [`interrupt_helper`] first thing. Without one, a
/// child can't be interrupted there. Other systems need none.
pub fn set_interrupt_helper(program: PathBuf) {
    let _ = INTERRUPT_HELPER.set(program);
}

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

    /// Ask the process to stop as if Ctrl+C had been pressed, and return once
    /// it's been told. yt-dlp then ends a live recording and saves it.
    pub async fn interrupt(&self) -> io::Result<()> {
        let pid = self
            .inner
            .id()
            .ok_or_else(|| io::Error::other("the process has ended"))?;
        interrupt_process(pid).await
    }

    /// Wait until the process and everything it spawned have exited.
    pub async fn wait(&mut self) -> io::Result<ExitStatus> {
        self.inner.wait().await
    }
}

/// SIGINT to yt-dlp alone: it asks FFmpeg to finish the file itself.
#[cfg(unix)]
async fn interrupt_process(pid: u32) -> io::Result<()> {
    let pid = libc::pid_t::try_from(pid).map_err(io::Error::other)?;
    // SAFETY: kill only sends a signal; the pid is our own running child.
    if unsafe { libc::kill(pid, libc::SIGINT) } == 0 {
        Ok(())
    } else {
        Err(io::Error::last_os_error())
    }
}

/// Ctrl+C reaches only the processes on the sender's console, and each child
/// has a hidden console of its own. The helper attaches to the child's and sends
/// it there, so Syphra never joins a console whose Ctrl+C would end it too.
/// yt-dlp and the FFmpeg it started both get it, as from a keyboard.
#[cfg(windows)]
async fn interrupt_process(pid: u32) -> io::Result<()> {
    let helper = INTERRUPT_HELPER
        .get()
        .ok_or_else(|| io::Error::other("no program to send Ctrl+C with"))?;
    let mut helper = tokio::process::Command::new(helper);
    helper
        .arg(INTERRUPT_HELPER_ARG)
        .arg(pid.to_string())
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .creation_flags(CREATE_NO_WINDOW)
        .kill_on_drop(true);
    let status = tokio::time::timeout(Duration::from_secs(10), helper.status())
        .await
        .map_err(|_| io::Error::other("the Ctrl+C helper didn't finish"))??;
    if status.success() {
        Ok(())
    } else {
        Err(io::Error::other(format!(
            "the Ctrl+C helper failed ({status})"
        )))
    }
}

#[cfg(not(any(unix, windows)))]
async fn interrupt_process(_pid: u32) -> io::Result<()> {
    Err(io::Error::other("can't send Ctrl+C here"))
}

/// The helper's side of [`Child::interrupt`] on Windows. Call it first thing in
/// `main` with the program's arguments: when they are [`INTERRUPT_HELPER_ARG`]
/// and a process id, it sends Ctrl+C to every process on that process's console
/// and returns the exit code to end with. Otherwise `None`, and the program goes on.
pub fn interrupt_helper(mut args: impl Iterator<Item = OsString>) -> Option<i32> {
    let _program = args.next();
    if args.next()? != INTERRUPT_HELPER_ARG {
        return None;
    }
    let pid = args.next().and_then(|a| a.to_str()?.parse::<u32>().ok());
    Some(match pid {
        Some(pid) if args.next().is_none() => send_ctrl_c(pid),
        _ => 1,
    })
}

#[cfg(windows)]
fn send_ctrl_c(pid: u32) -> i32 {
    use windows_sys::Win32::System::Console::{
        AttachConsole, CTRL_C_EVENT, FreeConsole, GenerateConsoleCtrlEvent, SetConsoleCtrlHandler,
    };
    // SAFETY: plain calls on this short-lived process's own console state.
    unsafe {
        FreeConsole();
        if AttachConsole(pid) == 0 {
            return 2;
        }
        // The helper itself carries on.
        SetConsoleCtrlHandler(None, 1);
        let sent = GenerateConsoleCtrlEvent(CTRL_C_EVENT, 0);
        std::thread::sleep(Duration::from_millis(100));
        FreeConsole();
        if sent == 0 { 3 } else { 0 }
    }
}

#[cfg(not(windows))]
fn send_ctrl_c(_pid: u32) -> i32 {
    1
}

/// Windows passes "ignore Ctrl+C" on to children, so a Syphra started from a
/// console that set it would start tools deaf to [`Child::interrupt`]. Turn it
/// off once, before the first child. It changes nothing for Syphra's own window.
#[cfg(windows)]
fn let_children_hear_ctrl_c() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        use windows_sys::Win32::System::Console::SetConsoleCtrlHandler;
        // SAFETY: clears a flag of this process; no handler is registered.
        unsafe { SetConsoleCtrlHandler(None, 0) };
    });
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
        let_children_hear_ctrl_c();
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
