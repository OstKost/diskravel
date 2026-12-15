//! Scan progress: counters, speed and ETA.
//!
//! Progress is published through a [`tokio::sync::watch`] channel, so a GUI or
//! TUI can subscribe without blocking the scanner. Updates are produced by a
//! ticker (50 ms by default); the final snapshot always has
//! [`ProgressSnapshot::finished`] set.

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicU8, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use diskravel_core::EntryKind;
use tokio::sync::watch;

/// Immutable progress sample at a point in time.
#[derive(Clone, Debug, Default)]
pub struct ProgressSnapshot {
    /// Current stage of processing.
    pub phase: ScanPhase,
    pub files_scanned: u64,
    pub dirs_scanned: u64,
    pub symlinks_scanned: u64,
    pub other_scanned: u64,
    /// Logical bytes of regular files processed so far.
    pub bytes_scanned: u64,
    /// Non-fatal issues encountered (including issues without a stored message).
    pub errors: u64,
    /// Entries skipped because of permissions, cross-filesystem or depth.
    pub skipped: u64,
    /// Directory currently being read.
    pub current_path: Option<PathBuf>,
    /// Time since the scan started.
    pub elapsed: Duration,
    /// Average files processed per second.
    pub files_per_second: f64,
    /// Average logical bytes processed per second.
    pub bytes_per_second: f64,
    /// Total bytes if the caller supplied a known total.
    pub total_bytes: Option<u64>,
    /// Fraction in `0.0..=1.0` when `total_bytes` is known.
    pub fraction: Option<f64>,
    /// Estimated time to completion when `total_bytes` is known.
    pub eta: Option<Duration>,
    pub cancelled: bool,
    pub finished: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ScanPhase {
    #[default]
    Scanning,
    Finalizing,
    Finished,
}

impl ProgressSnapshot {
    pub fn files_per_second_rounded(&self) -> u64 {
        self.files_per_second.max(0.0).round() as u64
    }
}

/// Cloneable handle for reading live progress.
#[derive(Clone, Debug)]
pub struct ProgressHandle {
    receiver: watch::Receiver<ProgressSnapshot>,
}

impl ProgressHandle {
    /// Latest published snapshot.
    pub fn snapshot(&self) -> ProgressSnapshot {
        self.receiver.borrow().clone()
    }

    /// A receiver for `changed().await` based UIs.
    pub fn receiver(&self) -> watch::Receiver<ProgressSnapshot> {
        self.receiver.clone()
    }

    /// Waits until the next snapshot is published.
    pub async fn changed(&mut self) -> Result<(), watch::error::RecvError> {
        self.receiver.changed().await
    }
}

pub(crate) struct ProgressTracker {
    started: Instant,
    total_bytes: Option<u64>,
    files: AtomicU64,
    dirs: AtomicU64,
    symlinks: AtomicU64,
    other: AtomicU64,
    bytes: AtomicU64,
    errors: AtomicU64,
    skipped: AtomicU64,
    current_path: Mutex<Option<PathBuf>>,
    cancelled: AtomicBool,
    finished: AtomicBool,
    phase: AtomicU8,
    sender: watch::Sender<ProgressSnapshot>,
}

impl ProgressTracker {
    pub(crate) fn new(total_bytes: Option<u64>) -> (Arc<Self>, ProgressHandle) {
        let initial = ProgressSnapshot {
            total_bytes,
            ..ProgressSnapshot::default()
        };
        let (sender, receiver) = watch::channel(initial);
        let tracker = Arc::new(Self {
            started: Instant::now(),
            total_bytes,
            files: AtomicU64::new(0),
            dirs: AtomicU64::new(0),
            symlinks: AtomicU64::new(0),
            other: AtomicU64::new(0),
            bytes: AtomicU64::new(0),
            errors: AtomicU64::new(0),
            skipped: AtomicU64::new(0),
            current_path: Mutex::new(None),
            cancelled: AtomicBool::new(false),
            finished: AtomicBool::new(false),
            phase: AtomicU8::new(0),
            sender,
        });
        (tracker, ProgressHandle { receiver })
    }

    pub(crate) fn record_entry(&self, kind: EntryKind, apparent_size: u64) {
        match kind {
            EntryKind::File => {
                self.files.fetch_add(1, Ordering::Relaxed);
                self.bytes.fetch_add(apparent_size, Ordering::Relaxed);
            }
            EntryKind::Directory => {
                self.dirs.fetch_add(1, Ordering::Relaxed);
            }
            EntryKind::Symlink => {
                self.symlinks.fetch_add(1, Ordering::Relaxed);
            }
            EntryKind::Other => {
                self.other.fetch_add(1, Ordering::Relaxed);
            }
        }
    }

    pub(crate) fn record_issue(&self) {
        self.errors.fetch_add(1, Ordering::Relaxed);
    }

    pub(crate) fn record_skipped(&self) {
        self.skipped.fetch_add(1, Ordering::Relaxed);
    }

    pub(crate) fn set_current_path(&self, path: &std::path::Path) {
        let mut current = self
            .current_path
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if current.as_deref() != Some(path) {
            *current = Some(path.to_path_buf());
        }
    }

    pub(crate) fn set_cancelled(&self) {
        self.cancelled.store(true, Ordering::Relaxed);
    }

    pub(crate) fn set_finalizing(&self) {
        self.phase.store(1, Ordering::Relaxed);
        self.publish(false);
    }

    pub(crate) fn publish(&self, finished: bool) -> ProgressSnapshot {
        if finished {
            self.finished.store(true, Ordering::Relaxed);
            self.phase.store(2, Ordering::Relaxed);
        }
        let elapsed = self.started.elapsed();
        let seconds = elapsed.as_secs_f64().max(1e-9);
        let files = self.files.load(Ordering::Relaxed);
        let bytes = self.bytes.load(Ordering::Relaxed);
        let files_per_second = files as f64 / seconds;
        let bytes_per_second = bytes as f64 / seconds;
        let fraction = self.total_bytes.map(|total| {
            if total == 0 {
                1.0
            } else {
                (bytes as f64 / total as f64).clamp(0.0, 1.0)
            }
        });
        let eta = match self.total_bytes {
            Some(total) if bytes >= total => Some(Duration::ZERO),
            Some(total) if bytes_per_second > 0.0 => Some(Duration::from_secs_f64(
                (total - bytes) as f64 / bytes_per_second,
            )),
            _ => None,
        };
        let current_path = self
            .current_path
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .clone();
        let snapshot = ProgressSnapshot {
            phase: match self.phase.load(Ordering::Relaxed) {
                1 => ScanPhase::Finalizing,
                2 => ScanPhase::Finished,
                _ => ScanPhase::Scanning,
            },
            files_scanned: files,
            dirs_scanned: self.dirs.load(Ordering::Relaxed),
            symlinks_scanned: self.symlinks.load(Ordering::Relaxed),
            other_scanned: self.other.load(Ordering::Relaxed),
            bytes_scanned: bytes,
            errors: self.errors.load(Ordering::Relaxed),
            skipped: self.skipped.load(Ordering::Relaxed),
            current_path,
            elapsed,
            files_per_second,
            bytes_per_second,
            total_bytes: self.total_bytes,
            fraction,
            eta,
            cancelled: self.cancelled.load(Ordering::Relaxed),
            finished: self.finished.load(Ordering::Relaxed),
        };
        self.sender.send_replace(snapshot.clone());
        snapshot
    }
}

/// Spawns the periodic progress publisher.
pub(crate) fn spawn_ticker(
    tracker: Arc<ProgressTracker>,
    interval: Duration,
) -> (
    tokio::task::JoinHandle<()>,
    tokio_util::sync::CancellationToken,
) {
    let stop = tokio_util::sync::CancellationToken::new();
    let stop_for_task = stop.clone();
    let handle = tokio::spawn(async move {
        let mut ticker = tokio::time::interval(interval);
        ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        loop {
            tokio::select! {
                biased;
                _ = stop_for_task.cancelled() => return,
                _ = ticker.tick() => {
                    tracker.publish(false);
                }
            }
        }
    });
    (handle, stop)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn progress_reports_speed_and_eta() {
        let (tracker, handle) = ProgressTracker::new(Some(1000));
        tracker.record_entry(EntryKind::File, 250);
        std::thread::sleep(Duration::from_millis(10));
        let snapshot = tracker.publish(false);
        assert_eq!(snapshot.files_scanned, 1);
        assert_eq!(snapshot.bytes_scanned, 250);
        assert!(snapshot.files_per_second > 0.0);
        assert!(snapshot.fraction.unwrap() > 0.0);
        assert!(snapshot.eta.is_some());
        assert!(!handle.snapshot().finished);
        tracker.set_finalizing();
        assert_eq!(handle.snapshot().phase, ScanPhase::Finalizing);
        let final_snapshot = tracker.publish(true);
        assert!(final_snapshot.finished);
        assert_eq!(final_snapshot.phase, ScanPhase::Finished);
    }
}
