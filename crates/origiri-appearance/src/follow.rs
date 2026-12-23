//! Following the system (feature `system`): a watch that runs exactly while
//! the theme depends on the system, delivering snapshots on the UI thread.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::{Rc, Weak};

use origiri_theme::SystemAppearance;
use origiri_theme::system::{self, Watch};

/// What receives a system snapshot on the UI thread.
pub(crate) trait Follower {
    fn system_changed(&self, system: SystemAppearance);
}

thread_local! {
    /// The UI thread's followers by id. A watch reports from its own thread
    /// and can carry only an id across; the follower is found here again.
    static FOLLOWERS: RefCell<HashMap<u64, Weak<dyn Follower>>> = RefCell::new(HashMap::new());
    static NEXT_ID: Cell<u64> = const { Cell::new(0) };
}

pub(crate) struct Follow {
    id: u64,
    /// False for an `Appearance` the app reports changes to itself.
    enabled: bool,
    watch: RefCell<Option<Watch>>,
    /// The watch could not start once; it is not retried.
    failed: Cell<bool>,
}

impl Follow {
    pub(crate) fn new(enabled: bool) -> Self {
        let id = NEXT_ID.with(|next| {
            let id = next.get();
            next.set(id + 1);
            id
        });
        Self {
            id,
            enabled,
            watch: RefCell::new(None),
            failed: Cell::new(false),
        }
    }

    pub(crate) fn register<F: Follower + 'static>(&self, follower: &Rc<F>) {
        let follower: Weak<dyn Follower> = Rc::downgrade(follower) as Weak<F>;
        FOLLOWERS.with(|followers| followers.borrow_mut().insert(self.id, follower));
    }

    /// Watches the system iff `needed`.
    pub(crate) fn sync(&self, needed: bool) {
        if !self.enabled {
            return;
        }
        let mut watch = self.watch.borrow_mut();
        if !needed {
            *watch = None;
            return;
        }
        if watch.is_some() || self.failed.get() {
            return;
        }
        let id = self.id;
        match system::watch(move |snapshot| {
            let _ = slint::invoke_from_event_loop(move || deliver(id, snapshot));
        }) {
            Ok(started) => *watch = Some(started),
            Err(err) => {
                self.failed.set(true);
                eprintln!("origiri-appearance: cannot follow the system appearance: {err}");
            }
        }
    }
}

impl Drop for Follow {
    fn drop(&mut self) {
        let _ = FOLLOWERS.try_with(|followers| followers.borrow_mut().remove(&self.id));
    }
}

fn deliver(id: u64, snapshot: SystemAppearance) {
    let follower = FOLLOWERS.with(|followers| followers.borrow().get(&id).and_then(Weak::upgrade));
    if let Some(follower) = follower {
        follower.system_changed(snapshot);
    }
}
