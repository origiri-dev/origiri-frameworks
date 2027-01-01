//! Lightweight in-memory diagnostics recorder for Origiri applications.
//!
//! Collects scoped timing histograms ([`perf`]) and a bounded ring buffer of
//! diagnostic events ([`events`]). Nothing touches the disk until
//! [`report_json`] is called, and recording is gated behind a single relaxed
//! atomic flag so disabled instrumentation is effectively free.
//!
//! Enable the `slint` feature to access [`perf::FrameMonitor`].

pub mod events;
pub mod perf;

use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

static RECORDING: AtomicBool = AtomicBool::new(false);
static STARTED_AT: Mutex<Option<Instant>> = Mutex::new(None);
static RECORDED_DURATION: Mutex<Duration> = Mutex::new(Duration::ZERO);

/// Summary of the current or most recently stopped recording session.
#[derive(Debug, Clone, Copy, Default)]
pub struct Summary {
    pub recorded_seconds: f64,
    pub frame_count: u64,
    pub event_count: usize,
}

/// Returns `true` while a diagnostics session is actively recording.
pub fn is_recording() -> bool {
    RECORDING.load(Ordering::Relaxed)
}

/// Returns milliseconds elapsed since [`start`] was called, or `0.0` if never started.
pub(crate) fn elapsed_ms() -> f64 {
    STARTED_AT
        .lock()
        .ok()
        .and_then(|t| t.map(|i| i.elapsed().as_secs_f64() * 1000.0))
        .unwrap_or(0.0)
}

/// Clears previous data and begins recording timings and events.
pub fn start() {
    perf::clear();
    events::clear();
    if let Ok(mut t) = STARTED_AT.lock() {
        *t = Some(Instant::now());
    }
    if let Ok(mut d) = RECORDED_DURATION.lock() {
        *d = Duration::ZERO;
    }
    RECORDING.store(true, Ordering::Relaxed);
}

/// Freezes recording without discarding collected statistics or events.
pub fn stop() {
    if RECORDING.swap(false, Ordering::Relaxed)
        && let Ok(t) = STARTED_AT.lock()
        && let Some(started) = *t
        && let Ok(mut d) = RECORDED_DURATION.lock()
    {
        *d = started.elapsed();
    }
}

/// Returns a lightweight summary of the recorded session.
pub fn summary() -> Summary {
    let recorded_seconds = if is_recording() {
        STARTED_AT
            .lock()
            .ok()
            .and_then(|t| t.map(|i| i.elapsed().as_secs_f64()))
            .unwrap_or(0.0)
    } else {
        RECORDED_DURATION
            .lock()
            .ok()
            .map(|d| d.as_secs_f64())
            .unwrap_or(0.0)
    };
    Summary {
        recorded_seconds,
        frame_count: perf::frame_count(),
        event_count: events::len(),
    }
}

/// Serializes the collected statistics and events as pretty-printed JSON.
pub fn report_json(context: &serde_json::Value) -> String {
    let sum = summary();
    let doc = serde_json::json!({
        "recorded_seconds": sum.recorded_seconds,
        "note": "p50/p95/p99 are bucket upper bounds. frame_gap_lateness = lateness of a 16ms UI-loop timer.",
        "context": context,
        "stats": perf::snapshot_json(),
        "events": events::snapshot_json(),
    });
    serde_json::to_string_pretty(&doc).unwrap_or_default()
}
