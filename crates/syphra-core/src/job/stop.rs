//! Asking a running job to stop: to pause, to end a recording and save it, to
//! stop where it is as Syphra closes, or to cancel.

use std::sync::{
    Arc,
    atomic::{AtomicU8, Ordering},
};

use tokio_util::sync::CancellationToken;

use super::JobOutcome;
use crate::fsutil;

/// Why a running job is being stopped.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StopReason {
    Pause,
    /// End a live recording and save what it holds.
    Finish,
    /// Syphra is closing and can't wait any longer: stop where it is, even while
    /// saving a recording, and keep the files for next time, as a pause does.
    Abandon,
    Cancel,
}

/// Asks a running job to stop. A cancel wins over everything sent before it, an
/// abandon over a finish or pause, and a finish over a pause.
#[derive(Debug, Clone, Default)]
pub struct StopSignal {
    token: CancellationToken,
    /// Cancelled by a cancel only: it still reaches a recording that is saving.
    cancel: CancellationToken,
    reason: Arc<AtomicU8>,
}

impl StopSignal {
    const PAUSE: u8 = 1;
    const FINISH: u8 = 2;
    const ABANDON: u8 = 3;
    const CANCEL: u8 = 4;

    pub fn new() -> Self {
        Self::default()
    }

    pub fn stop(&self, reason: StopReason) {
        let code = match reason {
            StopReason::Pause => Self::PAUSE,
            StopReason::Finish => Self::FINISH,
            StopReason::Abandon => Self::ABANDON,
            StopReason::Cancel => Self::CANCEL,
        };
        self.reason.fetch_max(code, Ordering::SeqCst);
        if reason == StopReason::Cancel {
            self.cancel.cancel();
        }
        self.token.cancel();
    }

    pub fn reason(&self) -> Option<StopReason> {
        match self.reason.load(Ordering::SeqCst) {
            Self::PAUSE => Some(StopReason::Pause),
            Self::FINISH => Some(StopReason::Finish),
            Self::ABANDON => Some(StopReason::Abandon),
            Self::CANCEL => Some(StopReason::Cancel),
            _ => None,
        }
    }

    pub async fn stopped(&self) {
        self.token.cancelled().await;
    }

    pub(super) async fn cancelled(&self) {
        self.cancel.cancelled().await;
    }

    /// How a job stopped by this signal ends: paused, or else cancelled (a
    /// recording asked to finish before it recorded anything has nothing to save).
    pub fn outcome(&self) -> JobOutcome {
        match self.reason() {
            Some(StopReason::Pause | StopReason::Abandon) => JobOutcome::Paused,
            _ => JobOutcome::Cancelled,
        }
    }

    /// Whether moving the files into place should stop: on anything but a
    /// finish, which is how a recording gets saved.
    pub(super) fn stops_saving(&self) -> bool {
        self.reason()
            .is_some_and(|reason| reason != StopReason::Finish)
    }

    pub(super) fn saving_interrupt(&self) -> fsutil::Interrupt {
        let stop = self.clone();
        Arc::new(move || stop.stops_saving())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn cancel_wins_over_pause() {
        let s = StopSignal::new();
        assert_eq!(s.reason(), None);
        s.stop(StopReason::Pause);
        assert_eq!(s.reason(), Some(StopReason::Pause));
        s.stop(StopReason::Cancel);
        assert_eq!(s.reason(), Some(StopReason::Cancel));
        s.stop(StopReason::Pause);
        assert_eq!(s.reason(), Some(StopReason::Cancel));
    }

    #[tokio::test]
    async fn a_finish_can_still_be_cancelled() {
        let s = StopSignal::new();
        s.stop(StopReason::Pause);
        s.stop(StopReason::Finish);
        assert_eq!(s.reason(), Some(StopReason::Finish));
        s.stop(StopReason::Pause);
        assert_eq!(s.reason(), Some(StopReason::Finish));
        // Nothing recorded yet: there's nothing to save.
        assert!(matches!(s.outcome(), JobOutcome::Cancelled));
        let cancelled = tokio::time::timeout(Duration::from_millis(20), s.cancelled()).await;
        assert!(cancelled.is_err(), "a finish isn't a cancel");
        s.stop(StopReason::Cancel);
        s.cancelled().await;
        assert_eq!(s.reason(), Some(StopReason::Cancel));
    }

    #[test]
    fn only_a_finish_lets_saving_go_on() {
        let s = StopSignal::new();
        assert!(!s.stops_saving());
        s.stop(StopReason::Finish);
        assert!(!s.stops_saving(), "how a recording is saved");
        // Closing can't wait any longer: it stops and keeps what's there.
        s.stop(StopReason::Abandon);
        s.stop(StopReason::Pause);
        assert_eq!(s.reason(), Some(StopReason::Abandon));
        assert!(s.stops_saving());
        assert!(matches!(s.outcome(), JobOutcome::Paused));
        s.stop(StopReason::Cancel);
        assert!(matches!(s.outcome(), JobOutcome::Cancelled));
    }
}
