//! Conditions and the condition matrix.

use std::sync::Arc;

use crate::stage::Stage;

/// One condition a specimen is observed under (a theme, a width, a scale
/// factor, an interaction state, ...).
pub trait Condition: Send + Sync {
    /// Short label used in frame keys and golden file names. An empty label
    /// marks the neutral value of an axis and is omitted from keys.
    fn label(&self) -> String;

    /// Whether the condition is meant for the specimen named `specimen` at
    /// all; checked before anything is instantiated (cheaper than
    /// [`applies`](Self::applies), and leaves the clock untouched).
    fn selects(&self, _specimen: &str) -> bool {
        true
    }

    /// Runs before the window is shown: set globals, args, size, scale.
    fn prepare(&self, _stage: &mut Stage) -> Result<(), String> {
        Ok(())
    }

    /// Checked after the window is shown: `false` skips the frame (e.g. a
    /// hover probe on a specimen with nothing to hover).
    fn applies(&self, _stage: &Stage) -> bool {
        true
    }

    /// Runs after the window is shown and laid out: dispatch events.
    fn act(&self, _stage: &Stage) -> Result<(), String> {
        Ok(())
    }
}

/// The cartesian product of condition axes. An empty matrix yields exactly
/// one (empty) combination.
#[derive(Clone, Default)]
pub struct Matrix {
    axes: Vec<Vec<Arc<dyn Condition>>>,
}

impl Matrix {
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds an axis: every combination picks exactly one of `values`.
    pub fn axis<C: Condition + 'static>(mut self, values: impl IntoIterator<Item = C>) -> Self {
        let axis: Vec<Arc<dyn Condition>> = values
            .into_iter()
            .map(|c| Arc::new(c) as Arc<dyn Condition>)
            .collect();
        assert!(
            !axis.is_empty(),
            "a condition axis needs at least one value"
        );
        self.axes.push(axis);
        self
    }

    pub(crate) fn combinations(&self) -> Vec<Vec<Arc<dyn Condition>>> {
        let mut out: Vec<Vec<Arc<dyn Condition>>> = vec![Vec::new()];
        for axis in &self.axes {
            out = out
                .into_iter()
                .flat_map(|prefix| {
                    axis.iter().map(move |c| {
                        let mut next = prefix.clone();
                        next.push(c.clone());
                        next
                    })
                })
                .collect();
        }
        out
    }
}

/// A condition limited to specimens whose name starts with one of the given
/// prefixes (e.g. narrow widths for the widgets that must shrink): as a
/// probe, it is skipped for the others.
///
/// ```
/// use origiri_hyohon::{Only, Size};
///
/// let narrow = Only::specimens(["ToggleGroup", "ActionButton"], Size::Width(240.0));
/// ```
pub struct Only<C> {
    prefixes: Vec<String>,
    condition: C,
}

impl<C: Condition> Only<C> {
    pub fn specimens(prefixes: impl IntoIterator<Item = impl Into<String>>, condition: C) -> Self {
        Self {
            prefixes: prefixes.into_iter().map(Into::into).collect(),
            condition,
        }
    }
}

impl<C: Condition> Condition for Only<C> {
    fn label(&self) -> String {
        self.condition.label()
    }

    fn selects(&self, specimen: &str) -> bool {
        self.prefixes
            .iter()
            .any(|p| specimen.starts_with(p.as_str()))
            && self.condition.selects(specimen)
    }

    fn prepare(&self, stage: &mut Stage) -> Result<(), String> {
        self.condition.prepare(stage)
    }

    fn applies(&self, stage: &Stage) -> bool {
        self.condition.applies(stage)
    }

    fn act(&self, stage: &Stage) -> Result<(), String> {
        self.condition.act(stage)
    }
}

/// Window size override. `Size::Natural` keeps the specimen's preferred size.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Size {
    Natural,
    Width(f32),
    Height(f32),
    Exact(f32, f32),
}

impl Size {
    /// The natural size plus the given widths.
    pub fn natural_and(widths: impl IntoIterator<Item = f32>) -> Vec<Size> {
        std::iter::once(Size::Natural)
            .chain(widths.into_iter().map(Size::Width))
            .collect()
    }
}

impl Condition for Size {
    fn label(&self) -> String {
        match self {
            Size::Natural => String::new(),
            Size::Width(w) => format!("w{w}"),
            Size::Height(h) => format!("h{h}"),
            Size::Exact(w, h) => format!("{w}x{h}"),
        }
    }

    fn prepare(&self, stage: &mut Stage) -> Result<(), String> {
        match *self {
            Size::Natural => {}
            Size::Width(w) => stage.set_width(w),
            Size::Height(h) => stage.set_height(h),
            Size::Exact(w, h) => {
                stage.set_width(w);
                stage.set_height(h);
            }
        }
        Ok(())
    }
}

/// Device scale factor.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Scale(pub f32);

impl Scale {
    pub fn of(factors: impl IntoIterator<Item = f32>) -> Vec<Scale> {
        factors.into_iter().map(Scale).collect()
    }
}

impl Condition for Scale {
    fn label(&self) -> String {
        format!("x{}", self.0)
    }

    fn prepare(&self, stage: &mut Stage) -> Result<(), String> {
        stage.set_scale_factor(self.0);
        Ok(())
    }
}
