//! Dragging the edges and corners of a `FloatingWindow` (`ResizeEdges`): the
//! side that is dragged follows the pointer, and the opposite one stays.
//!
//! Runs as its own test binary: hyohon installs its own headless platform.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use origiri_hyohon::{Condition, Findings, Frame, Hyohon, Observation, Stage};
use slint::platform::{PointerEventButton, WindowEvent};

/// The fixture's log per frame.
#[derive(Clone, Default)]
struct Record(Arc<Mutex<BTreeMap<String, String>>>);

impl Observation for Record {
    fn rule(&self) -> &'static str {
        "resize-log"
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

#[test]
fn an_edge_follows_the_pointer_and_the_opposite_one_stays() {
    // From an edge of the window at (200, 150), 300 by 200, to somewhere, and
    // where it is then.
    let cases = [
        ("top", (350.0, 152.0), (380.0, 112.0), "200 110 300 240"),
        ("bottom", (350.0, 348.0), (330.0, 378.0), "200 150 300 230"),
        ("left", (202.0, 250.0), (162.0, 270.0), "160 150 340 200"),
        ("right", (498.0, 250.0), (548.0, 230.0), "200 150 350 200"),
        (
            "top-left",
            (203.0, 153.0),
            (183.0, 133.0),
            "180 130 320 220",
        ),
        (
            "top-right",
            (497.0, 153.0),
            (517.0, 173.0),
            "200 170 320 180",
        ),
        (
            "bottom-left",
            (203.0, 347.0),
            (223.0, 367.0),
            "220 150 280 220",
        ),
        (
            "bottom-right",
            (497.0, 347.0),
            (537.0, 387.0),
            "200 150 340 240",
        ),
        // No smaller than it can be, and still where the other side was.
        ("least", (203.0, 153.0), (490.0, 340.0), "280 230 220 120"),
    ];
    let record = Record::default();
    let mut suite = Hyohon::new(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(".."))
        .library_paths(origiri_build::library_paths())
        .specimens("origiri-gallery/tests/fixtures/resize")
        .observe(record.clone());
    for (label, from, to, _) in cases {
        suite = suite.probes([Drag { label, from, to }]);
    }
    suite.run().assert_clean();
    let logs = record.0.lock().unwrap();
    let wrong: Vec<String> = cases
        .iter()
        .filter_map(|(label, _, _, wanted)| {
            let log = logs
                .iter()
                .find(|(key, _)| key.ends_with(&format!("@{label}")));
            let log = log.map_or("nothing", |(_, log)| log.as_str());
            (log != *wanted).then(|| format!("{label}: {log}, not {wanted}"))
        })
        .collect();
    assert!(wrong.is_empty(), "{wrong:#?} of {:?}", logs.keys());
}
