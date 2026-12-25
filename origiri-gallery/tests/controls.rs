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

/// The fixture's log per frame.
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

type Case = (&'static str, &'static [(f32, f32)], &'static [&'static str], &'static str);

/// What to do, and the log it leaves.
const CASES: &[Case] = &[
    // At the start of the text, and past its end.
    ("text-start", &[(9.0, 16.0)], &["X"], "XHello"),
    ("text-end", &[(190.0, 16.0)], &["X"], "HelloX"),
    ("search-start", &[(30.0, 66.0)], &["X"], "XHello"),
    ("adaptive-start", &[(27.0, 116.0)], &["X"], "XHello"),
    ("check", &[(12.0, 162.0), (12.0, 162.0)], &[" "], "on off on"),
    ("labeled-check-label", &[(50.0, 212.0)], &[], "on"),
    // Its owner does not let it be turned off.
    ("toggle", &[(16.0, 266.0), (16.0, 266.0), (16.0, 266.0)], &[], "on off off"),
    ("action", &[(16.0, 316.0)], &[" "], "close close"),
    ("group", &[(25.0, 366.0), (75.0, 366.0)], &[], "cut copy"),
    ("tools", &[(16.0, 442.0)], &["Down"], "brush eraser"),
];

#[test]
fn controls() {
    let workspace_root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..");
    let record = Record::default();
    Hyohon::new(workspace_root)
        .library_paths(origiri_build::library_paths())
        .specimens("origiri-gallery/tests/fixtures/controls")
        .probes(CASES.iter().map(|&(label, clicks, keys, _)| Act { label, clicks, keys }))
        .observe(record.clone())
        .run()
        .assert_clean();

    let seen = record.0.lock().unwrap();
    let mismatches: Vec<_> = CASES
        .iter()
        .filter_map(|(label, .., want)| {
            let got = seen.get(&format!("Controls@{label}")).map(String::as_str);
            (got != Some(want)).then(|| format!("{label}: want {want:?}, got {got:?}"))
        })
        .collect();
    assert!(mismatches.is_empty(), "{}\nall frames: {seen:#?}", mismatches.join("\n"));
}
