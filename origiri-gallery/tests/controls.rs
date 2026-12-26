//! Pointer and keyboard behavior of the small controls: a press in a text
//! puts the caret there, checks change themselves, a `ToggleIconButton`
//! leaves its state to its owner, and a column of tools picks and steps.
//!
//! Runs as its own test binary: hyohon installs its own headless platform.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use origiri_hyohon::{Condition, Findings, Frame, Hyohon, Observation, Stage};
use slint::platform::{Key, PointerEventButton, WindowEvent};

/// The fixture's log per frame, then the radio marks that show.
#[derive(Clone, Default)]
struct Record(Arc<Mutex<BTreeMap<String, String>>>);

impl Observation for Record {
    fn rule(&self) -> &'static str {
        "controls-log"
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
        // The rows of an open menu whose radio mark is on, by their middle.
        let marks = frame
            .elements
            .iter()
            .filter(|e| e.in_popup && (e.width, e.height) == (8.0, 8.0));
        let marks: Vec<_> = marks.map(|e| format!("mark-{}", e.y + 4.0)).collect();
        let seen = [vec![log], marks].concat().join(" ");
        self.0.lock().unwrap().insert(frame.key.clone(), seen);
    }
}

fn at(x: f32, y: f32) -> slint::LogicalPosition {
    slint::LogicalPosition::new(x, y)
}

fn press(stage: &Stage, x: f32, y: f32) {
    let window = stage.window();
    let (position, button) = (at(x, y), PointerEventButton::Left);
    window.dispatch_event(WindowEvent::PointerMoved { position });
    window.dispatch_event(WindowEvent::PointerPressed { position, button });
}

fn click(stage: &Stage, x: f32, y: f32) {
    press(stage, x, y);
    let window = stage.window();
    let (position, button) = (at(x, y), PointerEventButton::Left);
    window.dispatch_event(WindowEvent::PointerReleased { position, button });
    stage.advance(16);
}

/// Clicks a point, then types.
struct Act {
    label: &'static str,
    clicks: &'static [(f32, f32)],
    keys: &'static [&'static str],
}

impl Condition for Act {
    fn label(&self) -> String {
        self.label.into()
    }

    fn act(&self, stage: &Stage) -> Result<(), String> {
        for &(x, y) in self.clicks {
            click(stage, x, y);
        }
        for key in self.keys {
            let text = match *key {
                "Down" => slint::SharedString::from(Key::DownArrow),
                key => key.into(),
            };
            let window = stage.window();
            window.dispatch_event(WindowEvent::KeyPressed { text: text.clone() });
            window.dispatch_event(WindowEvent::KeyReleased { text });
            stage.advance(16);
        }
        Ok(())
    }
}

/// Presses a point and does not let go.
struct Hold(&'static str, (f32, f32));

impl Condition for Hold {
    fn label(&self) -> String {
        self.0.into()
    }

    fn act(&self, stage: &Stage) -> Result<(), String> {
        press(stage, self.1.0, self.1.1);
        stage.advance(16);
        Ok(())
    }
}

type Case = (
    &'static str,
    &'static [(f32, f32)],
    &'static [&'static str],
    &'static str,
);

/// What to do, and the log it leaves.
const CASES: &[Case] = &[
    // At the start of the text, and past its end.
    ("text-start", &[(9.0, 16.0)], &["X"], "XHello"),
    ("text-end", &[(190.0, 16.0)], &["X"], "HelloX"),
    ("search-start", &[(30.0, 66.0)], &["X"], "XHello"),
    ("adaptive-start", &[(27.0, 116.0)], &["X"], "XHello"),
    (
        "check",
        &[(12.0, 162.0), (12.0, 162.0)],
        &[" "],
        "on off on",
    ),
    ("labeled-check-label", &[(50.0, 212.0)], &[], "on"),
    // Its owner does not let it be turned off.
    (
        "toggle",
        &[(16.0, 266.0), (16.0, 266.0), (16.0, 266.0)],
        &[],
        "on off off",
    ),
    ("action", &[(16.0, 316.0)], &[" "], "close close"),
    ("group", &[(25.0, 366.0), (75.0, 366.0)], &[], "cut copy"),
    // The options open and are set while what they are of is off; while it is
    // disabled they open, but stay as they are.
    (
        "options-off",
        &[(268.0, 164.0), (220.0, 202.0)],
        &[" "],
        "option-on option-off",
    ),
    (
        "options-disabled",
        &[(368.0, 164.0), (320.0, 202.0)],
        &[" "],
        "",
    ),
    ("tools", &[(16.0, 442.0)], &["Down"], "brush eraser"),
    // A check box leaves its menu open, by the pointer and by the keyboard.
    (
        "menu",
        &[
            (214.0, 264.0),
            (260.0, 300.0),
            (260.0, 300.0),
            (260.0, 328.0),
            (260.0, 328.0),
        ],
        &[],
        "grid-on grid-off run",
    ),
    (
        "menu-keys",
        &[(214.0, 264.0)],
        &["Down", " ", " ", "Down", " ", " "],
        // The last key opens it again.
        "grid-on grid-off run mark-352",
    ),
    (
        "bar",
        &[
            (215.0, 464.0),
            (260.0, 497.0),
            (260.0, 497.0),
            (260.0, 523.0),
        ],
        &[],
        "grid-on grid-off closed run",
    ),
    (
        "bar-keys",
        &[(215.0, 464.0)],
        &["Down", " ", " ", "Down", " "],
        "grid-on grid-off closed run",
    ),
    // So does a choice of several...
    (
        "menu-radio",
        &[
            (214.0, 264.0),
            (260.0, 384.0),
            (260.0, 356.0),
            (260.0, 328.0),
        ],
        &[],
        "board list run",
    ),
    (
        "bar-radio",
        &[
            (215.0, 464.0),
            (260.0, 577.0),
            (260.0, 551.0),
            (260.0, 523.0),
        ],
        &[],
        "board list closed run",
    ),
    // The marks of a toolbar's menu follow what is chosen in it.
    (
        "toolbar-menu",
        &[(16.0, 554.0), (90.0, 374.0), (90.0, 439.0)],
        &[],
        "size-2-lines-0 size-0-lines-2 mark-374 mark-439",
    ),
    // ...but not a menu that is itself the choice.
    (
        "bar-choice",
        &[(325.0, 464.0), (350.0, 523.0)],
        &[],
        "closed erase",
    ),
    (
        "bar-away",
        &[(215.0, 464.0), (260.0, 497.0), (150.0, 580.0)],
        &[],
        "grid-on closed",
    ),
];

/// What a press leaves in the log before it is released: what changes a state
/// has done it, what runs something waits.
const HELD: &[(&str, (f32, f32), &str)] = &[
    ("held-check", (12.0, 162.0), "on"),
    ("held-labeled-check", (50.0, 212.0), "on"),
    ("held-toggle", (16.0, 266.0), "on"),
    ("held-tools", (16.0, 442.0), "brush"),
    ("held-action", (16.0, 316.0), ""),
];

#[test]
fn controls() {
    let workspace_root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..");
    let record = Record::default();
    Hyohon::new(workspace_root)
        .library_paths(origiri_build::library_paths())
        .specimens("origiri-gallery/tests/fixtures/controls")
        .probes(CASES.iter().map(|&(label, clicks, keys, _)| Act {
            label,
            clicks,
            keys,
        }))
        .probes(HELD.iter().map(|&(label, point, _)| Hold(label, point)))
        .observe(record.clone())
        .run()
        .assert_clean();

    let seen = record.0.lock().unwrap();
    let mismatches: Vec<_> = CASES
        .iter()
        .map(|(label, .., want)| (label, want))
        .chain(HELD.iter().map(|(label, _, want)| (label, want)))
        .filter_map(|(label, want)| {
            let got = seen.get(&format!("Controls@{label}")).map(String::as_str);
            (got != Some(want)).then(|| format!("{label}: want {want:?}, got {got:?}"))
        })
        .collect();
    assert!(
        mismatches.is_empty(),
        "{}\nall frames: {seen:#?}",
        mismatches.join("\n")
    );
}
