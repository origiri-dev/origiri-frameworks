//! Keyboard and pointer behavior of the modal dialogs (`ConfirmDialog`,
//! `PromptDialog` over `ModalDialog`): initial focus, Tab staying inside,
//! Escape cancelling, and clicks outside doing nothing.
//!
//! Runs as its own test binary: hyohon installs its own headless platform.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use origiri_hyohon::{Condition, Findings, Frame, Hyohon, Keys, Observation, Stage};
use slint::platform::{Key, PointerEventButton, WindowEvent};

/// What a frame shows: whether the dialog is open, the callbacks the
/// window received, and the focused control.
#[derive(Debug, Clone, PartialEq, Eq)]
struct State {
    open: bool,
    log: String,
    focused: String,
}

#[derive(Clone, Default)]
struct Record(Arc<Mutex<BTreeMap<String, State>>>);

impl Observation for Record {
    fn rule(&self) -> &'static str {
        "dialog-state"
    }

    fn observe(&self, frame: &Frame<'_>, _findings: &mut Findings<'_>) {
        let labels = || {
            frame
                .elements
                .iter()
                .filter_map(|e| e.accessible_label.as_deref())
        };
        let open = labels().any(|l| l == "Cancel");
        let log = labels()
            .find_map(|l| l.strip_prefix("log:"))
            .unwrap_or_default()
            .trim()
            .to_string();
        // The focused element is a control's key scope (or the text
        // field); name it by the nearest labelled element at its origin.
        let focused = frame
            .elements
            .iter()
            .find(|e| e.focused)
            .map(|f| {
                frame
                    .elements
                    .iter()
                    .filter(|e| e.x == f.x && e.y == f.y && e.accessible_role.is_some())
                    .find_map(|e| e.accessible_label.clone())
                    .unwrap_or_else(|| f.label.clone())
            })
            .unwrap_or_default();
        self.0
            .lock()
            .unwrap()
            .insert(frame.key.clone(), State { open, log, focused });
    }
}

/// A left click at a window position.
struct Click {
    label: &'static str,
    x: f32,
    y: f32,
}

impl Click {
    fn send(&self, stage: &Stage) {
        let window = stage.window();
        let position = slint::LogicalPosition::new(self.x, self.y);
        let button = PointerEventButton::Left;
        window.dispatch_event(WindowEvent::PointerMoved { position });
        window.dispatch_event(WindowEvent::PointerPressed { position, button });
        window.dispatch_event(WindowEvent::PointerReleased { position, button });
        stage.advance(16);
    }
}

impl Condition for Click {
    fn label(&self) -> String {
        self.label.into()
    }

    fn act(&self, stage: &Stage) -> Result<(), String> {
        self.send(stage);
        Ok(())
    }
}

/// Escape, then the button behind (which reopens the dialog).
struct EscapeAndReopen;

impl Condition for EscapeAndReopen {
    fn label(&self) -> String {
        "esc-reopen".into()
    }

    fn act(&self, stage: &Stage) -> Result<(), String> {
        Keys::new("", [Key::Escape]).act(stage)?;
        BEHIND.send(stage);
        Ok(())
    }
}

/// The "Behind" button at the window's top left.
const BEHIND: Click = Click {
    label: "click-behind",
    x: 20.0,
    y: 10.0,
};

#[test]
fn dialogs() {
    let workspace_root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..");
    let record = Record::default();
    let (tab, esc, ret) = (Key::Tab, Key::Escape, Key::Return);
    Hyohon::new(workspace_root)
        .library_paths(origiri_build::library_paths())
        .specimens("origiri-gallery/tests/fixtures/dialogs")
        .probes([
            Keys::new("esc", [esc.clone()]),
            Keys::new("ret", [ret.clone()]),
            Keys::new("tab", [tab.clone()]),
            Keys::new("tab3", [tab.clone(), tab.clone(), tab.clone()]),
            Keys::new("backtab", [Key::Backtab]),
            Keys::new("tab-ret", [tab, ret]),
        ])
        .probes([
            Click {
                label: "click-outside",
                x: 300.0,
                y: 290.0,
            },
            BEHIND,
        ])
        .probes([EscapeAndReopen])
        .observe(record.clone())
        .run()
        .assert_clean();

    let state = |open, log: &str, focused: &str| State {
        open,
        log: log.into(),
        focused: focused.into(),
    };
    let expected = [
        // Opens on the confirm button: Enter confirms.
        ("Confirm", state(true, "", "OK")),
        ("Confirm@ret", state(false, "confirmed", "")),
        // Escape always reports the cancel.
        ("Confirm@esc", state(false, "cancelled", "")),
        // Tab cycles through the dialog's buttons only.
        ("Confirm@tab", state(true, "", "Cancel")),
        ("Confirm@tab3", state(true, "", "Cancel")),
        ("Confirm@backtab", state(true, "", "Cancel")),
        ("Confirm@tab-ret", state(false, "cancelled", "")),
        // Modal: clicks outside neither close it nor reach the window.
        ("Confirm@click-outside", state(true, "", "OK")),
        ("Confirm@click-behind", state(true, "", "OK")),
        ("Confirm@esc-reopen", state(true, "cancelled behind", "OK")),
        // A destructive action opens on Cancel: a stray Enter cancels.
        ("Destructive", state(true, "", "Cancel")),
        ("Destructive@ret", state(false, "cancelled", "")),
        ("Destructive@esc", state(false, "cancelled", "")),
        ("Destructive@tab-ret", state(false, "confirmed", "")),
        (
            "Destructive@esc-reopen",
            state(true, "cancelled behind", "Cancel"),
        ),
        // The prompt opens on its text field: Enter confirms the value.
        ("Prompt", state(true, "", "TextEntry::input")),
        ("Prompt@ret", state(false, "confirmed(abc)", "")),
        ("Prompt@esc", state(false, "cancelled", "")),
        ("Prompt@tab3", state(true, "", "TextEntry::input")),
        ("Prompt@click-outside", state(true, "", "TextEntry::input")),
        (
            "Prompt@esc-reopen",
            state(true, "cancelled behind", "TextEntry::input"),
        ),
    ];
    let seen = record.0.lock().unwrap();
    let mismatches: Vec<_> = expected
        .iter()
        .filter(|(key, want)| seen.get(*key) != Some(want))
        .map(|(key, want)| format!("{key}: want {want:?}, got {:?}", seen.get(*key)))
        .collect();
    assert!(mismatches.is_empty(), "\n{}", mismatches.join("\n"));
}
