//! Scoped timing histograms and optional Slint frame-gap monitor.

use std::collections::BTreeMap;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, Instant};

/// Durations are bucketed in microseconds on a log-ish scale to estimate percentiles cheaply.
const BUCKET_BOUNDS_US: [u64; 12] = [
    100, 250, 500, 1_000, 2_000, 4_000, 8_000, 16_000, 33_000, 66_000, 133_000, 266_000,
];

/// Label recorded by [`FrameMonitor`] for every tick.
pub const FRAME_GAP_LABEL: &str = "frame_gap_lateness";

#[derive(Default, Clone)]
struct Stat {
    count: u64,
    total_us: u64,
    max_us: u64,
    /// Calls slower than one 60 Hz frame (16.6 ms).
    over_frame: u64,
    buckets: [u64; BUCKET_BOUNDS_US.len() + 1],
}

impl Stat {
    fn record(&mut self, d: Duration) {
        let us = d.as_micros().min(u128::from(u64::MAX)) as u64;
        self.count += 1;
        self.total_us += us;
        self.max_us = self.max_us.max(us);
        if us > 16_600 {
            self.over_frame += 1;
        }
        let idx = BUCKET_BOUNDS_US
            .iter()
            .position(|&b| us <= b)
            .unwrap_or(BUCKET_BOUNDS_US.len());
        self.buckets[idx] += 1;
    }

    fn percentile_us(&self, p: f64) -> u64 {
        if self.count == 0 {
            return 0;
        }
        let target = (self.count as f64 * p).ceil() as u64;
        let mut seen = 0;
        for (i, n) in self.buckets.iter().enumerate() {
            seen += n;
            if seen >= target {
                return BUCKET_BOUNDS_US.get(i).copied().unwrap_or(self.max_us);
            }
        }
        self.max_us
    }
}

static STATS: Mutex<BTreeMap<&'static str, Stat>> = Mutex::new(BTreeMap::new());
static FRAME_MARKS: AtomicU32 = AtomicU32::new(0);

/// Records the elapsed time of a scope under `label` when dropped.
pub struct Scope {
    label: &'static str,
    start: Instant,
}

/// Starts a timing scope if recording is active; otherwise returns `None`.
#[inline]
pub fn scope(label: &'static str) -> Option<Scope> {
    crate::is_recording().then(|| Scope {
        label,
        start: Instant::now(),
    })
}

impl Drop for Scope {
    fn drop(&mut self) {
        record(self.label, self.start.elapsed());
    }
}

/// Records an arbitrary duration under `label`.
pub fn record(label: &'static str, d: Duration) {
    if let Ok(mut m) = STATS.lock() {
        m.entry(label).or_default().record(d);
    }
}

/// ORs `bits` into the current frame's mark mask for frame-gap attribution.
///
/// The meaning of each bit is defined by the caller (app or framework layer).
#[inline]
pub fn mark(bits: u32) {
    if crate::is_recording() {
        FRAME_MARKS.fetch_or(bits, Ordering::Relaxed);
    }
}

/// Atomically reads and clears the current frame's mark mask.
#[inline]
pub fn take_marks() -> u32 {
    FRAME_MARKS.swap(0, Ordering::Relaxed)
}

pub(crate) fn clear() {
    if let Ok(mut m) = STATS.lock() {
        m.clear();
    }
    FRAME_MARKS.store(0, Ordering::Relaxed);
}

pub(crate) fn frame_count() -> u64 {
    STATS
        .lock()
        .ok()
        .and_then(|m| m.get(FRAME_GAP_LABEL).map(|s| s.count))
        .unwrap_or(0)
}

pub(crate) fn snapshot_json() -> serde_json::Value {
    let stats = STATS.lock().map(|m| m.clone()).unwrap_or_default();
    let mut out = serde_json::Map::new();
    for (label, s) in stats {
        let avg = s.total_us.checked_div(s.count).unwrap_or(0);
        out.insert(
            label.to_string(),
            serde_json::json!({
                "count": s.count,
                "avg_ms": avg as f64 / 1000.0,
                "p50_ms": s.percentile_us(0.50) as f64 / 1000.0,
                "p95_ms": s.percentile_us(0.95) as f64 / 1000.0,
                "p99_ms": s.percentile_us(0.99) as f64 / 1000.0,
                "max_ms": s.max_us as f64 / 1000.0,
                "over_16_6ms": s.over_frame,
                "total_ms": s.total_us as f64 / 1000.0,
            }),
        );
    }
    serde_json::Value::Object(out)
}

/// Handle returned by [`FrameMonitor::start`]; dropping it stops the monitor.
#[cfg(feature = "slint")]
pub struct FrameMonitor {
    _timer: slint::Timer,
}

#[cfg(feature = "slint")]
impl FrameMonitor {
    /// Fires every 16 ms on the Slint UI thread and records how late each tick is.
    ///
    /// `attributor` receives the bitmask accumulated via [`mark`] since the previous
    /// tick and returns a static bucket label (e.g. `"frame_gap/scroll_only"`).
    pub fn start(attributor: impl Fn(u32) -> &'static str + 'static) -> Self {
        const PERIOD: Duration = Duration::from_millis(16);
        let timer = slint::Timer::default();
        let last = std::cell::Cell::new(Instant::now());
        timer.start(slint::TimerMode::Repeated, PERIOD, move || {
            let now = Instant::now();
            let gap = now.duration_since(last.replace(now));
            let marks = take_marks();
            if crate::is_recording() {
                let lateness = gap.saturating_sub(PERIOD);
                record(FRAME_GAP_LABEL, lateness);
                record(attributor(marks), lateness);
            }
        });
        Self { _timer: timer }
    }
}
