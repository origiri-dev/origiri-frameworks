use std::collections::HashMap;
use std::sync::Mutex;

use super::{Findings, Observation};
use crate::condition::Condition;
use crate::frame::Frame;
use crate::interaction::{Interaction, pointer_target};

/// A press must reach a `TouchArea`. On frames of the
/// [`Interaction::Pressed`] probe (a press at the center of the first
/// pointer target), when an enabled `TouchArea` lies under that point, some
/// `TouchArea` must now be pressed.
///
/// A `TextInput` under the point that took focus counts too: it handles the
/// pointer itself (placing the cursor), above a field's background
/// `TouchArea`. So does a press that changed what is shown: the element it hit
/// may be gone (a button that unfolds the panel it stands for).
///
/// When none is, something above took the press. The classic case is a
/// `FocusScope` laid over (or inside) the `TouchArea` with
/// `focus-on-click` left on: it takes focus on the first press and
/// consumes it, so every click needs two.
#[derive(Default)]
pub struct PressReaches {
    /// What each frame without a probe shows, by its key.
    at_rest: Mutex<HashMap<String, Shown>>,
}

/// The visible elements of a frame: label and place.
type Shown = Vec<(String, (f32, f32, f32, f32))>;

fn shown(frame: &Frame<'_>) -> Shown {
    frame
        .elements
        .iter()
        .filter(|e| !e.is_empty())
        .map(|e| (e.label.clone(), e.visible_rect()))
        .collect()
}

impl Observation for PressReaches {
    fn rule(&self) -> &'static str {
        "press-reaches"
    }

    fn observe(&self, frame: &Frame<'_>, findings: &mut Findings<'_>) {
        if frame.probe.is_none() {
            self.at_rest
                .lock()
                .unwrap()
                .insert(frame.key.clone(), shown(frame));
            return;
        }
        if frame.probe.as_deref() != Some(Interaction::Pressed.label().as_str()) {
            return;
        }
        let Some(target) = pointer_target(&frame.elements) else {
            return;
        };
        let (px, py) = target.center();
        let under_point = |e: &&crate::ElementSnapshot| {
            let (x, y, w, h) = e.visible_rect();
            px >= x && px < x + w && py >= y && py < y + h
        };
        let reachable = frame
            .elements
            .iter()
            .filter(under_point)
            .any(|e| e.touch.is_some_and(|t| t.enabled));
        let pressed = frame
            .elements
            .iter()
            .any(|e| e.touch.is_some_and(|t| t.pressed));
        let text_input_took_it = frame
            .elements
            .iter()
            .filter(under_point)
            .any(|e| e.focused && e.is_a("TextInput"));
        let changed = self
            .at_rest
            .lock()
            .unwrap()
            .get(&frame.base_key)
            .is_some_and(|rest| *rest != shown(frame));
        if !reachable || pressed || text_input_took_it || changed {
            return;
        }
        let taken_by = frame
            .elements
            .iter()
            .find(|e| e.focused)
            .map(|e| format!("; `{}` took focus instead", e.label))
            .unwrap_or_default();
        findings.report(
            frame.key_for(&target.label),
            format!(
                "a press on `{}` at ({px}, {py}) reached no TouchArea{taken_by} (a FocusScope with `focus-on-click` over it swallows the first click)",
                target.label
            ),
        );
    }
}
