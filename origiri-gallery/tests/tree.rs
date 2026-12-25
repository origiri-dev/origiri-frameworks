//! Pointer and keyboard behavior of `TreeView`: dragging a node before, inside
//! and after another one, places that are refused, folding, and the arrow
//! keys with and without Alt.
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
        "tree-log"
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

/// Clicks a row's label, then presses keys (with Alt held if `alt`).
struct Press {
    label: &'static str,
    click: (f32, f32),
    alt: bool,
    keys: &'static [Key],
}

impl Condition for Press {
    fn label(&self) -> String {
        self.label.into()
    }

    fn act(&self, stage: &Stage) -> Result<(), String> {
        click(stage, self.click.0, self.click.1);
        let window = stage.window();
        let text = |k: &Key| slint::SharedString::from(k.clone());
        if self.alt {
            let text = text(&Key::Alt);
            window.dispatch_event(WindowEvent::KeyPressed { text });
        }
        for key in self.keys {
            window.dispatch_event(WindowEvent::KeyPressed { text: text(key) });
            window.dispatch_event(WindowEvent::KeyReleased { text: text(key) });
            stage.advance(16);
        }
        if self.alt {
            let text = text(&Key::Alt);
            window.dispatch_event(WindowEvent::KeyReleased { text });
        }
        stage.advance(16);
        Ok(())
    }
}

/// The grips' column.
const GRIP: f32 = 14.0;

/// The top of a row (see the fixture).
const fn top(row: u32) -> f32 {
    4.0 + 30.0 * row as f32
}

#[test]
fn tree() {
    let workspace_root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..");
    let record = Record::default();
    let drag = |label, from: u32, to_y: f32| Drag {
        label,
        from: (GRIP, top(from) + 14.0),
        to: (150.0, to_y),
    };
    let press = |label, row: u32, alt, keys| Press {
        label,
        click: (150.0, top(row) + 14.0),
        alt,
        keys,
    };
    Hyohon::new(workspace_root)
        .library_paths(origiri_build::library_paths())
        .specimens("origiri-gallery/tests/fixtures/tree")
        .probes([
            drag("c-before-a", 4, top(1) + 3.0),
            drag("c-inside-a", 4, top(1) + 14.0),
            // `a` shows its children: its lower part is still inside it.
            drag("c-low-on-a", 4, top(1) + 26.0),
            drag("c-after-a1", 4, top(2) + 26.0),
            drag("c-after-b", 4, top(3) + 26.0),
            // `c` takes nothing inside, so its halves are before and after.
            drag("b-upper-c", 3, top(4) + 12.0),
            drag("b-lower-c", 3, top(4) + 16.0),
            // Refused: a node into its own child.
            drag("a-onto-a1", 1, top(2) + 14.0),
            // Beside the root is refused: inside it takes the whole row.
            drag("c-top-of-root", 4, top(0) + 2.0),
            drag("c-onto-itself", 4, top(4) + 14.0),
            drag("c-below-the-tree", 4, 350.0),
            // The root has no grip: the press selects it, and nothing moves.
            drag("root-onto-b", 0, top(3) + 14.0),
        ])
        .probes([
            press("select-c", 4, false, &[] as &[Key]),
            press("keys-up", 4, false, &[Key::UpArrow]),
            press("keys-left-to-parent", 2, false, &[Key::LeftArrow]),
            press("keys-left-folds", 1, false, &[Key::LeftArrow]),
            press("keys-right-to-child", 1, false, &[Key::RightArrow]),
            press("keys-right-unfolds", 3, false, &[Key::RightArrow]),
            press("alt-up", 4, true, &[Key::UpArrow]),
            press("alt-down", 4, true, &[Key::DownArrow]),
            press("alt-left", 4, true, &[Key::LeftArrow]),
            press("alt-right", 4, true, &[Key::RightArrow]),
            Press {
                label: "chevron-of-b",
                click: (4.0 + 4.0 + 24.0 + 16.0 + 12.0, top(3) + 14.0),
                alt: false,
                keys: &[],
            },
        ])
        .observe(record.clone())
        .run()
        .assert_clean();

    let expected = [
        ("c-before-a", "4->before-1"),
        ("c-inside-a", "4->inside-1"),
        ("c-low-on-a", "4->inside-1"),
        ("c-after-a1", "4->after-2"),
        ("c-after-b", "4->after-3"),
        ("b-upper-c", "3->before-4"),
        ("b-lower-c", "3->after-4"),
        ("a-onto-a1", ""),
        ("c-top-of-root", "4->inside-0"),
        ("c-onto-itself", ""),
        ("c-below-the-tree", ""),
        ("root-onto-b", "sel-root"),
        ("select-c", "sel-c"),
        ("keys-up", "sel-c sel-b"),
        ("keys-left-to-parent", "sel-a1 sel-a"),
        ("keys-left-folds", "sel-a fold-a"),
        ("keys-right-to-child", "sel-a sel-a1"),
        ("keys-right-unfolds", "sel-b fold-b"),
        ("alt-up", "sel-c 4-up"),
        ("alt-down", "sel-c 4-down"),
        ("alt-left", "sel-c 4-out"),
        ("alt-right", "sel-c 4-in"),
        ("chevron-of-b", "fold-b"),
    ];
    let seen = record.0.lock().unwrap();
    let mismatches: Vec<_> = expected
        .iter()
        .filter_map(|(key, want)| {
            let got = seen.get(&format!("Tree@{key}")).map(String::as_str);
            (got != Some(want)).then(|| format!("{key}: want {want:?}, got {got:?}"))
        })
        .collect();
    assert!(
        mismatches.is_empty(),
        "{}\nall frames: {seen:#?}",
        mismatches.join("\n")
    );
}
