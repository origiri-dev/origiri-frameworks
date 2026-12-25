//! Edge-case args: extra frames that push each specimen arg to the values
//! layouts tend to break on (empty, long, CJK text; negated flags; extreme
//! numbers; empty and long models).
//!
//! The window is sized with the default args first, then the edge value is
//! set: the widget gets the extreme content in a slot of the width it was
//! laid out for, the way a real layout hands a long label to a fixed-width
//! cell. The height then follows the content, as layouts (or a scrolling
//! parent) let it: a label that should elide overflows sideways and is
//! reported; text that wraps just gets taller.
//!
//! Edge-case frames feed invariant observations (overflow, diagnostics,
//! determinism, ...) but are not golden snapshots: they exist to find
//! breakage, not to pin appearance.

use slint::{Model, ModelRc, VecModel};
use slint_interpreter::{ComponentDefinition, Value, ValueType};

use crate::platform;
use crate::specimen::Arg;

/// Which edge-case values to try per arg type.
#[derive(Debug, Clone)]
pub struct EdgeCases {
    /// Strings: always tried empty, plus each of these.
    pub texts: Vec<(String, String)>,
    /// Numbers (`int`, `float`, `length`, ...): each value not equal to the
    /// default.
    pub numbers: Vec<f64>,
    /// Models: tried empty, and with the default rows repeated this often.
    pub model_repeat: usize,
    /// Edge cases outside a widget's contract, skipped: `(specimen prefix,
    /// key segment)`, e.g. `("ToggleGroup", "items=x10")` for a segmented
    /// control documented to hold a handful of options. See
    /// [`EdgeCases::unsupported`].
    pub unsupported: Vec<(String, String)>,
}

impl Default for EdgeCases {
    fn default() -> Self {
        Self {
            texts: vec![
                (
                    "long".to_string(),
                    "An unusually long label that keeps going well past any sensible width"
                        .to_string(),
                ),
                (
                    "cjk".to_string(),
                    "日本語のとても長いラベルテキストの例".to_string(),
                ),
            ],
            numbers: vec![-1.0, 0.0, 9999.0],
            model_repeat: 10,
            unsupported: Vec::new(),
        }
    }
}

/// The public description of an edge-case frame.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EdgeCaseInfo {
    pub arg: String,
    /// Short value label, e.g. `empty`, `long`, `false`, `-1`, `x10`.
    pub label: String,
}

impl EdgeCaseInfo {
    /// The frame-key segment, `arg=label`.
    pub fn key_segment(&self) -> String {
        format!("{}={}", self.arg, self.label)
    }
}

/// An edge case with its value (thread-bound: models are `Rc`).
pub(crate) struct EdgeCase {
    pub info: EdgeCaseInfo,
    pub value: Value,
}

impl EdgeCases {
    /// Declares an edge case the widget does not support (state the reason
    /// in its docs): no frame is made for it in specimens whose name starts
    /// with `specimen`. `segment` is the frame-key segment, `arg=label`.
    pub fn unsupported(mut self, specimen: impl Into<String>, segment: impl Into<String>) -> Self {
        self.unsupported.push((specimen.into(), segment.into()));
        self
    }

    fn is_unsupported(&self, specimen: &str, info: &EdgeCaseInfo) -> bool {
        let segment = info.key_segment();
        self.unsupported
            .iter()
            .any(|(prefix, s)| specimen.starts_with(prefix.as_str()) && *s == segment)
    }

    /// Edge cases for every arg of a specimen, reading defaults from a
    /// throwaway instance. Must run on the specimen's worker thread.
    pub(crate) fn for_specimen(
        &self,
        specimen: &str,
        definition: &ComponentDefinition,
        args: &[Arg],
    ) -> Result<Vec<EdgeCase>, String> {
        if args.is_empty() {
            return Ok(Vec::new());
        }
        let probe = definition
            .create()
            .map_err(|e| format!("cannot instantiate for edge cases: {e}"))?;
        // Creating an instance may create a window adapter; drop it.
        let _ = platform::take_created_window();

        let mut out = Vec::new();
        for arg in args {
            let Ok(default) = probe.get_property(&arg.name) else {
                continue;
            };
            let mut push = |label: &str, value: Value| {
                let info = EdgeCaseInfo {
                    arg: arg.name.clone(),
                    label: label.to_string(),
                };
                if value != default && !self.is_unsupported(specimen, &info) {
                    out.push(EdgeCase { info, value });
                }
            };
            match arg.ty {
                ValueType::String => {
                    push("empty", Value::String(Default::default()));
                    for (label, text) in &self.texts {
                        push(label, Value::String(text.as_str().into()));
                    }
                }
                ValueType::Bool => {
                    if let Value::Bool(b) = default {
                        push(&(!b).to_string(), Value::Bool(!b));
                    }
                }
                ValueType::Number => {
                    for &n in &self.numbers {
                        push(&format_number(n), Value::Number(n));
                    }
                }
                ValueType::Model => {
                    if let Value::Model(model) = &default {
                        let rows: Vec<Value> = model.iter().collect();
                        push(
                            "empty",
                            Value::Model(ModelRc::new(VecModel::<Value>::default())),
                        );
                        if !rows.is_empty() && self.model_repeat > 1 {
                            let many: Vec<Value> = std::iter::repeat_n(rows, self.model_repeat)
                                .flatten()
                                .collect();
                            push(
                                &format!("x{}", self.model_repeat),
                                Value::Model(ModelRc::new(VecModel::from(many))),
                            );
                        }
                    }
                }
                _ => {}
            }
        }
        Ok(out)
    }
}

fn format_number(n: f64) -> String {
    if n.fract() == 0.0 {
        format!("{}", n as i64)
    } else {
        format!("{n}")
    }
}
