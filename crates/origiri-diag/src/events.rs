//! Bounded in-memory ring buffer for non-timing diagnostic events (errors, state changes, etc.).

use std::collections::VecDeque;
use std::sync::Mutex;

const MAX_EVENTS: usize = 256;

/// Severity level for a recorded diagnostic event.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Level {
    Info,
    Warn,
    Error,
}

impl Level {
    fn as_str(self) -> &'static str {
        match self {
            Self::Info => "info",
            Self::Warn => "warn",
            Self::Error => "error",
        }
    }
}

#[derive(Debug, Clone)]
struct Event {
    t_ms: f64,
    level: Level,
    target: &'static str,
    message: String,
}

static EVENTS: Mutex<VecDeque<Event>> = Mutex::new(VecDeque::new());

/// Records a diagnostic event while recording is active.
///
/// When the buffer exceeds `MAX_EVENTS`, the oldest entry is dropped.
pub fn record(level: Level, target: &'static str, message: impl Into<String>) {
    if !crate::is_recording() {
        return;
    }
    let event = Event {
        t_ms: crate::elapsed_ms(),
        level,
        target,
        message: message.into(),
    };
    if let Ok(mut q) = EVENTS.lock() {
        if q.len() >= MAX_EVENTS {
            q.pop_front();
        }
        q.push_back(event);
    }
}

pub(crate) fn clear() {
    if let Ok(mut q) = EVENTS.lock() {
        q.clear();
    }
}

pub(crate) fn len() -> usize {
    EVENTS.lock().map(|q| q.len()).unwrap_or(0)
}

pub(crate) fn snapshot_json() -> serde_json::Value {
    let list = EVENTS
        .lock()
        .map(|q| {
            q.iter()
                .map(|e| {
                    serde_json::json!({
                        "t_ms": e.t_ms,
                        "level": e.level.as_str(),
                        "target": e.target,
                        "message": e.message,
                    })
                })
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();
    serde_json::Value::Array(list)
}
