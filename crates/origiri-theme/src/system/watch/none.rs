use super::{Changed, WatchError};

pub(super) struct Watcher;

pub(super) fn start(_changed: Changed) -> Result<Watcher, WatchError> {
    Err(WatchError(
        "watching the OS theme is not supported on this platform".into(),
    ))
}
