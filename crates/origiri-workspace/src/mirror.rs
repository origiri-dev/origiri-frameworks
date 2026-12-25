//! A second window of the same component that shows and does what the first
//! one does.
//!
//! In Slint a component's properties and globals belong to one window. A pane
//! in a window of its own needs the app's state all the same, so the second
//! window's properties follow the first one's and the other way round, and what
//! the user does in it calls the first one's callbacks. The app talks to its
//! main window only.
//!
//! `origiri_build::compile_mirrored` writes the function that lists the
//! properties and callbacks of an app's component.

use std::cell::RefCell;
use std::rc::Rc;

use slint::private_unstable_api::re_exports::ChangeTracker;
use slint::{ComponentHandle, Weak};

/// Hands what changed in the other window to the main one.
type Handover = Rc<RefCell<Vec<Box<dyn Fn()>>>>;

/// Keeps two windows the same for as long as it lives.
pub struct Mirror<C: ComponentHandle> {
    main: Weak<C>,
    other: Weak<C>,
    trackers: Vec<ChangeTracker>,
    handover: Handover,
}

impl<C: ComponentHandle + 'static> Mirror<C> {
    pub fn new(main: &C, other: &C) -> Self {
        Self {
            main: main.as_weak(),
            other: other.as_weak(),
            trackers: Vec::new(),
            handover: Handover::default(),
        }
    }

    /// Gives the other window the main one's value of a property, and keeps the
    /// two equal.
    pub fn property<T: Default + PartialEq + Clone + 'static>(
        &mut self,
        get: fn(&C) -> T,
        set: fn(&C, T),
    ) {
        // What both had when they last were equal: who differs from it changed.
        let agreed = Rc::new(RefCell::new(T::default()));
        if let (Some(main), Some(other)) = (self.main.upgrade(), self.other.upgrade()) {
            *agreed.borrow_mut() = get(&main);
            set(&other, get(&main));
        }
        self.follow(
            self.main.clone(),
            self.other.clone(),
            get,
            set,
            agreed.clone(),
        );
        self.follow(
            self.other.clone(),
            self.main.clone(),
            get,
            set,
            agreed.clone(),
        );

        let (main, other) = (self.main.clone(), self.other.clone());
        self.handover.borrow_mut().push(Box::new(move || {
            let (Some(main), Some(other)) = (main.upgrade(), other.upgrade()) else {
                return;
            };
            let value = get(&other);
            if value != *agreed.borrow() {
                *agreed.borrow_mut() = value.clone();
                set(&main, value);
            }
        }));
    }

    /// To call before a callback of the main window for the other one: a
    /// property follows only once the event is over, and what the callback is
    /// about is often in one.
    pub fn handover(&self) -> impl Fn() + 'static {
        let handover = self.handover.clone();
        move || handover.borrow().iter().for_each(|property| property())
    }

    fn follow<T: Default + PartialEq + Clone + 'static>(
        &mut self,
        from: Weak<C>,
        to: Weak<C>,
        get: fn(&C) -> T,
        set: fn(&C, T),
        agreed: Rc<RefCell<T>>,
    ) {
        let tracker = ChangeTracker::default();
        tracker.init(
            (from, to),
            move |(from, _)| from.upgrade().map(|from| get(&from)).unwrap_or_default(),
            move |(from, to), value| {
                if let (Some(_), Some(to)) = (from.upgrade(), to.upgrade()) {
                    *agreed.borrow_mut() = value.clone();
                    if get(&to) != *value {
                        set(&to, value.clone());
                    }
                }
            },
        );
        self.trackers.push(tracker);
    }
}
