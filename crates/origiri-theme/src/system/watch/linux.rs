//! What [`super::detect`] reads on Linux: the XDG desktop portal's
//! `org.freedesktop.appearance` settings (`color-scheme` and `accent-color`) --
//! watched through the portal's `SettingChanged` signal -- and
//! `~/.config/kdeglobals` (KDE's desktop palette) -- watched as a file.

use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use notify::Watcher as _;
use notify::event::{AccessKind, AccessMode, EventKind, ModifyKind};

use super::{Change, Changed, WatchError, portal};

pub(super) struct Watcher {
    stopped: Arc<AtomicBool>,
    portal: Option<zbus::blocking::Connection>,
    _kdeglobals: Option<notify::RecommendedWatcher>,
}

impl Drop for Watcher {
    fn drop(&mut self) {
        // No callback runs after this. Closing the connection ends the
        // portal thread's signal iteration; the thread is not joined, so a
        // slow bus can never block the drop.
        self.stopped.store(true, Ordering::SeqCst);
        if let Some(connection) = self.portal.take() {
            let _ = connection.close();
        }
    }
}

pub(super) fn start(changed: Changed) -> Result<Watcher, WatchError> {
    let stopped = Arc::new(AtomicBool::new(false));
    let changed = Arc::new(Mutex::new(changed));
    let notify_change = {
        let stopped = stopped.clone();
        move |change: Change| {
            if !stopped.load(Ordering::SeqCst) {
                let mut changed = changed.lock().unwrap_or_else(|e| e.into_inner());
                changed(change);
            }
        }
    };

    let portal = watch_portal(notify_change.clone());
    let kdeglobals = watch_kdeglobals(notify_change);
    match (&portal, &kdeglobals) {
        (Err(portal), Err(file)) => Err(WatchError(format!(
            "neither the desktop portal ({portal}) nor ~/.config/kdeglobals ({file}) can be watched"
        ))),
        _ => Ok(Watcher {
            stopped,
            portal: portal.ok(),
            _kdeglobals: kdeglobals.ok(),
        }),
    }
}

fn watch_portal(
    notify_change: impl Fn(Change) + Send + 'static,
) -> Result<zbus::blocking::Connection, String> {
    let connection = zbus::blocking::Connection::session().map_err(|e| e.to_string())?;
    let proxy = portal::SettingsProxyBlocking::new(&connection).map_err(|e| e.to_string())?;
    let signals = proxy.receive_setting_changed().map_err(|e| e.to_string())?;
    std::thread::Builder::new()
        .name("origiri-theme-watch".into())
        .spawn(move || {
            let _proxy = proxy;
            for signal in signals {
                let Ok(args) = signal.args() else { continue };
                if let Some(change) =
                    portal::change_from_setting(args.namespace, args.key, &args.value)
                {
                    notify_change(change);
                }
            }
        })
        .map_err(|e| e.to_string())?;
    Ok(connection)
}

fn watch_kdeglobals(
    notify_change: impl Fn(Change) + Send + 'static,
) -> Result<notify::RecommendedWatcher, String> {
    let config_dir = directories::BaseDirs::new()
        .ok_or("no home directory")?
        .config_dir()
        .to_path_buf();
    watch_kdeglobals_in(&config_dir, notify_change)
}

fn watch_kdeglobals_in(
    config_dir: &Path,
    notify_change: impl Fn(Change) + Send + 'static,
) -> Result<notify::RecommendedWatcher, String> {
    // Watch the directory, not the file: KDE replaces `kdeglobals` by
    // renaming a new file over it, which ends a watch on the old file.
    let mut watcher = notify::recommended_watcher(move |event: notify::Result<notify::Event>| {
        let Ok(event) = event else { return };
        if is_kdeglobals_change(&event) {
            notify_change(Change::DesktopPalette);
        }
    })
    .map_err(|e| e.to_string())?;
    watcher
        .watch(config_dir, notify::RecursiveMode::NonRecursive)
        .map_err(|e| e.to_string())?;
    Ok(watcher)
}

/// Returns `true` only for completed mutations of `kdeglobals` (creation,
/// atomic rename replacement, write-close, or removal).
///
/// Crucially, Linux's `notify` inotify backend enables `WatchMask::OPEN` and
/// `WatchMask::ATTRIB`, so read-only opens (`Access(Open)`) and metadata
/// updates (`Modify(Metadata)`) must be ignored; otherwise reading `kdeglobals`
/// in response to a notification would re-trigger the watcher in an infinite
/// self-feedback loop. Mid-write `Modify(Data)` chunks are also ignored in
/// favor of `Access(Close(Write))` so we never parse a half-written file.
fn is_kdeglobals_change(event: &notify::Event) -> bool {
    let is_mutation = matches!(
        event.kind,
        EventKind::Create(_)
            | EventKind::Modify(ModifyKind::Name(_))
            | EventKind::Access(AccessKind::Close(AccessMode::Write))
            | EventKind::Remove(_)
    );
    is_mutation
        && event
            .paths
            .iter()
            .any(|p| p.file_name().is_some_and(|n| n == "kdeglobals"))
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;
    use std::sync::mpsc;
    use std::time::{Duration, SystemTime, UNIX_EPOCH};

    use notify::event::{CreateKind, DataChange, MetadataKind, RemoveKind, RenameMode};

    use super::*;

    fn event_for(kind: EventKind, name: &str) -> notify::Event {
        notify::Event::new(kind).add_path(PathBuf::from("/tmp/config").join(name))
    }

    #[test]
    fn is_kdeglobals_change_ignores_reads_metadata_and_midwrite_data() {
        assert!(!is_kdeglobals_change(&event_for(
            EventKind::Access(AccessKind::Open(AccessMode::Any)),
            "kdeglobals",
        )));
        assert!(!is_kdeglobals_change(&event_for(
            EventKind::Access(AccessKind::Close(AccessMode::Read)),
            "kdeglobals",
        )));
        assert!(!is_kdeglobals_change(&event_for(
            EventKind::Access(AccessKind::Read),
            "kdeglobals",
        )));
        assert!(!is_kdeglobals_change(&event_for(
            EventKind::Modify(ModifyKind::Data(DataChange::Any)),
            "kdeglobals",
        )));
        assert!(!is_kdeglobals_change(&event_for(
            EventKind::Modify(ModifyKind::Metadata(MetadataKind::Any)),
            "kdeglobals",
        )));
    }

    #[test]
    fn is_kdeglobals_change_accepts_completed_mutations_for_kdeglobals_only() {
        assert!(is_kdeglobals_change(&event_for(
            EventKind::Create(CreateKind::File),
            "kdeglobals",
        )));
        assert!(is_kdeglobals_change(&event_for(
            EventKind::Modify(ModifyKind::Name(RenameMode::To)),
            "kdeglobals",
        )));
        assert!(is_kdeglobals_change(&event_for(
            EventKind::Modify(ModifyKind::Name(RenameMode::From)),
            "kdeglobals",
        )));
        assert!(is_kdeglobals_change(&event_for(
            EventKind::Access(AccessKind::Close(AccessMode::Write)),
            "kdeglobals",
        )));
        assert!(is_kdeglobals_change(&event_for(
            EventKind::Remove(RemoveKind::File),
            "kdeglobals",
        )));
        assert!(!is_kdeglobals_change(&event_for(
            EventKind::Access(AccessKind::Close(AccessMode::Write)),
            "other.conf",
        )));
    }

    #[test]
    fn reading_kdeglobals_does_not_loop_while_mutations_notify() {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("system clock after epoch")
            .as_nanos();
        let dir = std::env::temp_dir().join(format!(
            "origiri-theme-kdeglobals-test-{}-{nanos}",
            std::process::id()
        ));
        std::fs::create_dir_all(&dir).expect("create temp dir");
        let kdeglobals = dir.join("kdeglobals");
        std::fs::write(&kdeglobals, "[Colors:Window]\nBackgroundNormal=10,20,30\n")
            .expect("write initial kdeglobals");

        let (tx, rx) = mpsc::channel();
        let read_path = kdeglobals.clone();
        let _watcher = watch_kdeglobals_in(&dir, move |change| {
            // Re-reading the file inside the callback reproduces the exact
            // condition that previously caused an infinite inotify loop.
            let _ = std::fs::read_to_string(&read_path);
            let _ = tx.send(change);
        })
        .expect("start kdeglobals watcher");

        // 1. Reading `kdeglobals` repeatedly must never fire the watcher.
        for _ in 0..5 {
            let _ = std::fs::read_to_string(&kdeglobals).expect("read kdeglobals");
        }
        std::fs::write(dir.join("unrelated"), "ignored").expect("write unrelated file");
        assert!(
            rx.recv_timeout(Duration::from_millis(150)).is_err(),
            "reading kdeglobals or writing unrelated files must not trigger watcher"
        );

        // 2. Direct overwrite triggers `Change::DesktopPalette` without self-looping.
        std::fs::write(&kdeglobals, "[Colors:Window]\nBackgroundNormal=40,50,60\n")
            .expect("overwrite kdeglobals");
        assert_eq!(
            rx.recv_timeout(Duration::from_secs(2)),
            Ok(Change::DesktopPalette)
        );
        // Drain any paired event from the single write (bounded so a future
        // regression fails fast instead of hanging), then verify silence.
        let mut extra = 0;
        while extra < 8 && rx.recv_timeout(Duration::from_millis(150)).is_ok() {
            extra += 1;
        }
        assert!(extra < 8, "watcher must not self-loop after write");
        assert!(
            rx.recv_timeout(Duration::from_millis(150)).is_err(),
            "watcher must remain quiet after re-reading kdeglobals"
        );

        // 3. Atomic rename replacement (how KDE / Stylix updates `kdeglobals`).
        let staged = dir.join("kdeglobals.tmp");
        std::fs::write(&staged, "[Colors:Window]\nBackgroundNormal=70,80,90\n")
            .expect("write staged kdeglobals");
        std::fs::rename(&staged, &kdeglobals).expect("rename over kdeglobals");
        assert_eq!(
            rx.recv_timeout(Duration::from_secs(2)),
            Ok(Change::DesktopPalette)
        );
        let mut extra = 0;
        while extra < 8 && rx.recv_timeout(Duration::from_millis(150)).is_ok() {
            extra += 1;
        }
        assert!(extra < 8, "watcher must not self-loop after rename");
        assert!(
            rx.recv_timeout(Duration::from_millis(150)).is_err(),
            "watcher must remain quiet after rename re-read"
        );

        // 4. Removal triggers `Change::DesktopPalette`.
        std::fs::remove_file(&kdeglobals).expect("remove kdeglobals");
        assert_eq!(
            rx.recv_timeout(Duration::from_secs(2)),
            Ok(Change::DesktopPalette)
        );

        let _ = std::fs::remove_dir_all(&dir);
    }
}
