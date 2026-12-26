//! Keeping the computer from going to sleep on its own while downloads run (the
//! "Keep the computer awake" setting). The screen can still turn off, and the user
//! can still put the computer to sleep.
//!
//! - Windows: a power request, the way browsers keep a download going. It shows in
//!   `powercfg /requests` and ends with the process.
//! - macOS: `caffeinate -i`, which exits with Syphra.
//! - Linux: a `systemd-inhibit` idle lock held by a process that exits with
//!   Syphra. Where there is no systemd, nothing happens.

use std::time::Duration;

use tauri::{AppHandle, Manager};

use crate::state::AppState;

/// How often to look whether downloads are running. Sleep timers count minutes.
const TICK: Duration = Duration::from_secs(15);
/// Why the computer is kept awake, where the system shows it: Windows' power
/// requests and systemd-inhibit. caffeinate on macOS takes no reason.
#[cfg(not(target_os = "macos"))]
const REASON: &str = "Downloading videos";

pub fn start(app: &AppHandle) {
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        let mut held: Option<imp::Hold> = None;
        let mut tick = tokio::time::interval(TICK);
        loop {
            tick.tick().await;
            let state = app.state::<AppState>();
            let wanted = state.settings().keep_awake && state.manager.running_count() > 0;
            match (wanted, held.is_some()) {
                (true, false) => {
                    held = imp::Hold::start();
                    if held.is_some() {
                        tracing::debug!("keeping the computer awake");
                    }
                }
                (false, true) => {
                    held = None;
                    tracing::debug!("the computer may sleep again");
                }
                _ => {}
            }
        }
    });
}

#[cfg(windows)]
mod imp {
    use windows_sys::Win32::{
        Foundation::{CloseHandle, HANDLE, INVALID_HANDLE_VALUE},
        System::{
            Power::{
                PowerClearRequest, PowerCreateRequest, PowerRequestExecutionRequired,
                PowerRequestSystemRequired, PowerSetRequest,
            },
            Threading::{POWER_REQUEST_CONTEXT_SIMPLE_STRING, REASON_CONTEXT, REASON_CONTEXT_0},
        },
    };

    /// "System required" keeps a classic (S3) computer awake; "execution required"
    /// keeps Syphra running when a Modern Standby computer turns its screen off.
    const KINDS: [i32; 2] = [PowerRequestSystemRequired, PowerRequestExecutionRequired];

    pub struct Hold(HANDLE);

    // The handle is a kernel object: usable from any thread.
    unsafe impl Send for Hold {}

    impl Hold {
        pub fn start() -> Option<Self> {
            let mut reason: Vec<u16> = super::REASON.encode_utf16().chain([0]).collect();
            let context = REASON_CONTEXT {
                Version: 0, // POWER_REQUEST_CONTEXT_VERSION
                Flags: POWER_REQUEST_CONTEXT_SIMPLE_STRING,
                Reason: REASON_CONTEXT_0 {
                    SimpleReasonString: reason.as_mut_ptr(),
                },
            };
            // SAFETY: `context` and the string it points to outlive the call, which
            // copies the reason.
            let handle = unsafe { PowerCreateRequest(&context) };
            if handle.is_null() || handle == INVALID_HANDLE_VALUE {
                tracing::warn!(
                    error = %std::io::Error::last_os_error(),
                    "could not ask Windows to stay awake"
                );
                return None;
            }
            for kind in KINDS {
                // SAFETY: a valid power request handle, owned here.
                if unsafe { PowerSetRequest(handle, kind) } == 0 {
                    tracing::debug!(kind, error = %std::io::Error::last_os_error(), "power request refused");
                }
            }
            Some(Self(handle))
        }
    }

    impl Drop for Hold {
        fn drop(&mut self) {
            // SAFETY: the handle is ours and closed only here.
            unsafe {
                for kind in KINDS {
                    PowerClearRequest(self.0, kind);
                }
                CloseHandle(self.0);
            }
        }
    }
}

#[cfg(not(windows))]
mod imp {
    use std::process::{Child, Command, Stdio};

    /// A helper process that keeps the computer awake until it is killed, or until
    /// Syphra exits (it watches Syphra's process id).
    pub struct Hold(Child);

    impl Hold {
        pub fn start() -> Option<Self> {
            let pid = std::process::id().to_string();
            let mut command;
            #[cfg(target_os = "macos")]
            {
                command = Command::new("caffeinate");
                command.args(["-i", "-w", &pid]);
            }
            #[cfg(not(target_os = "macos"))]
            {
                command = Command::new("systemd-inhibit");
                command.args([
                    "--what=idle",
                    "--who=Syphra",
                    &format!("--why={}", super::REASON),
                    "--mode=block",
                    "tail",
                    &format!("--pid={pid}"),
                    "-f",
                    "/dev/null",
                ]);
            }
            command
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null());
            match command.spawn() {
                Ok(child) => Some(Self(child)),
                Err(e) => {
                    tracing::debug!(error = %e, "cannot keep the computer awake here");
                    None
                }
            }
        }
    }

    impl Drop for Hold {
        fn drop(&mut self) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }
}
