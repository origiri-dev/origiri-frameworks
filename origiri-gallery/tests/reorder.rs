//! Pointer and keyboard behavior of `ReorderList` / `ReorderItem` /
//! `ReorderHandle` (dragging by the handle within a list, into another list
//! and into an empty one; Alt+Up/Down) and of a selectable, collapsible
//! `DisclosureHeader` (select first, fold when selected, chevron always folds).
//!
//! Runs as its own test binary: hyohon installs its own headless platform.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use origiri_hyohon::{Condition, Findings, Frame, Hyohon, Observation, Stage};
use slint::platform::{Key, PointerEventButton, WindowEvent};

/// The fixture's log per frame.
#[derive(Clone, Default)]
struct Record(Arc<Mutex<BTreeMap<String, String>>>);

impl Observation for Record {
    fn rule(&self) -> &'static str {
        "reorder-log"
    }

    fn observe(&self, frame: &Frame<'_>, _findings: &mut Findings<'_>) {
        let log = frame
            .elements
            .iter()
            .filter_map(|e| e.accessible_label.as_deref())
            .find_map(|l| l.strip_prefix("log:"))
            .unwrap_or_default()
            .trim()
            .to_string();
        self.0.lock().unwrap().insert(frame.key.clone(), log);
    }
}

fn at(x: f32, y: f32) -> slint::LogicalPosition {
    slint::LogicalPosition::new(x, y)
}

fn click(stage: &Stage, x: f32, y: f32) {
    let window = stage.window();
    let (position, button) = (at(x, y), PointerEventButton::Left);
    window.dispatch_event(WindowEvent::PointerMoved { position });
    window.dispatch_event(WindowEvent::PointerPressed { position, button });
    window.dispatch_event(WindowEvent::PointerReleased { position, button });
    stage.advance(16);
}

/// Press at `from`, move to `to` in steps, release there.
struct Drag {
    label: &'static str,
    from: (f32, f32),
    to: (f32, f32),
}

impl Condition for Drag {
    fn label(&self) -> String {
        self.label.into()
    }

    fn act(&self, stage: &Stage) -> Result<(), String> {
        let window = stage.window();
        let button = PointerEventButton::Left;
        let start = at(self.from.0, self.from.1);
        window.dispatch_event(WindowEvent::PointerMoved { position: start });
        window.dispatch_event(WindowEvent::PointerPressed {
            position: start,
            button,
        });
        stage.advance(16);
        const STEPS: usize = 8;
        for step in 1..=STEPS {
            let t = step as f32 / STEPS as f32;
            let position = at(
                self.from.0 + (self.to.0 - self.from.0) * t,
                self.from.1 + (self.to.1 - self.from.1) * t,
            );
            window.dispatch_event(WindowEvent::PointerMoved { position });
            stage.advance(16);
        }
        let end = at(self.to.0, self.to.1);
        window.dispatch_event(WindowEvent::PointerReleased {
            position: end,
            button,
        });
        stage.advance(16);
        Ok(())
    }
}

/// Click at a point, then press `key` with Alt held.
struct AltKey {
    label: &'static str,
    click: (f32, f32),
    key: Key,
}

impl Condition for AltKey {
    fn label(&self) -> String {
        self.label.into()
    }

    fn act(&self, stage: &Stage) -> Result<(), String> {
        click(stage, self.click.0, self.click.1);
        let window = stage.window();
        let key = |k: &Key| slint::SharedString::from(k.clone());
        window.dispatch_event(WindowEvent::KeyPressed {
            text: key(&Key::Alt),
        });
        window.dispatch_event(WindowEvent::KeyPressed {
            text: key(&self.key),
        });
        window.dispatch_event(WindowEvent::KeyReleased {
            text: key(&self.key),
        });
        window.dispatch_event(WindowEvent::KeyReleased {
            text: key(&Key::Alt),
        });
        stage.advance(16);
        Ok(())
    }
}

/// Clicks at the given points, in order.
struct Clicks {
    label: &'static str,
    points: &'static [(f32, f32)],
}

impl Condition for Clicks {
    fn label(&self) -> String {
        self.label.into()
    }

    fn act(&self, stage: &Stage) -> Result<(), String> {
        for &(x, y) in self.points {
            click(stage, x, y);
        }
        Ok(())
    }
}

// Fixture geometry (row headers 40px tall with an 8px inset; handles 24px
// wide): handles centered at x 20; rows A, B, C at y 0..40,
// 40..80, 80..120 (list 0); D at 140..180 (list 1); the empty list 2 at
// 200..240; the card header at 250..290, its chevron at x 268..284.
const HANDLE_X: f32 = 20.0;

#[test]
fn reorder() {
    let workspace_root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..");
    let record = Record::default();
    let drag = |label, from_y: f32, to: (f32, f32)| Drag {
        label,
        from: (HANDLE_X, from_y),
        to,
    };
    Hyohon::new(workspace_root)
        .library_paths(origiri_build::library_paths())
        .specimens("origiri-gallery/tests/fixtures/reorder")
        .probes([
            drag("a-below-c", 20.0, (150.0, 110.0)),
            drag("c-above-a", 100.0, (150.0, 5.0)),
            drag("a-into-list-1", 20.0, (150.0, 170.0)),
            drag("a-into-empty-list", 20.0, (150.0, 220.0)),
            drag("a-onto-itself", 20.0, (150.0, 30.0)),
            drag("a-jitter", 20.0, (HANDLE_X + 2.0, 21.0)),
            Drag {
                label: "drag-from-text",
                from: (150.0, 20.0),
                to: (150.0, 110.0),
            },
        ])
        .probes([
            AltKey {
                label: "alt-down-b",
                click: (150.0, 60.0),
                key: Key::DownArrow,
            },
            AltKey {
                label: "alt-up-b",
                click: (150.0, 60.0),
                key: Key::UpArrow,
            },
        ])
        .probes([
            Clicks {
                label: "card-click",
                points: &[(100.0, 270.0)],
            },
            Clicks {
                label: "card-click-twice",
                points: &[(100.0, 270.0), (100.0, 270.0)],
            },
            Clicks {
                label: "card-chevron",
                points: &[(276.0, 270.0)],
            },
        ])
        .observe(record.clone())
        .run()
        .assert_clean();

    let expected = [
        ("Reorder", ""),
        ("Reorder@a-below-c", "A->0/2"),
        ("Reorder@c-above-a", "C->0/0"),
        ("Reorder@a-into-list-1", "A->1/1"),
        ("Reorder@a-into-empty-list", "A->2/0"),
        ("Reorder@a-onto-itself", ""),
        ("Reorder@a-jitter", ""),
        // Only the handle starts a drag: dragging the row's text moves
        // nothing (the press selects the row).
        ("Reorder@drag-from-text", "sel-A"),
        ("Reorder@alt-down-b", "sel-B B->0/2"),
        ("Reorder@alt-up-b", "sel-B B->0/0"),
        ("Reorder@card-click", "select"),
        ("Reorder@card-click-twice", "select closed"),
        ("Reorder@card-chevron", "closed"),
    ];
    let seen = record.0.lock().unwrap();
    let mismatches: Vec<_> = expected
        .iter()
        .filter_map(|(key, want)| {
            let got = seen.get(*key).map(String::as_str);
            (got != Some(want)).then(|| format!("{key}: want {want:?}, got {got:?}"))
        })
        .collect();
    assert!(
        mismatches.is_empty(),
        "{}\nall frames: {:#?}",
        mismatches.join("\n"),
        seen
    );
}
