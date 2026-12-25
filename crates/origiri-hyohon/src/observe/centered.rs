use super::{Findings, Observation, Suite};
use crate::element::ElementSnapshot;
use crate::frame::Frame;
use std::sync::atomic::{AtomicUsize, Ordering};

/// Declared vertical centering: in every frame, each element matching an
/// item selector that sits within an element matching its container
/// selector must be vertically centered in it (within `tolerance`), and,
/// when an inset is given, keep clear of the container's border.
///
/// A selector matches an element's qualified id (`IoErrorBanner::close-btn`)
/// or its type, inherited types included (`ActionButton`). "Within" means
/// horizontally inside the container and overlapping it vertically, so an
/// item that drifted out of the container is still checked. A declaration
/// that matched no pair in the whole run is reported (a mistyped selector,
/// or a specimen that no longer shows the parts).
///
/// ```
/// use origiri_hyohon::observe::Centered;
///
/// let centered = Centered::default()
///     .within("ToolBar", ["ActionButton", "Text"])
///     .within_inset("Chip", 1.0, ["Chip::label"]);
/// ```
pub struct Centered {
    /// Allowed difference between the top and bottom gaps, logical px.
    pub tolerance: f32,
    rules: Vec<Rule>,
}

struct Rule {
    container: String,
    items: Vec<String>,
    inset: f32,
    /// Pairs checked so far.
    matched: AtomicUsize,
}

impl Default for Centered {
    fn default() -> Self {
        Self {
            tolerance: 1.0,
            rules: Vec::new(),
        }
    }
}

impl Centered {
    /// `items` are vertically centered in `container`.
    pub fn within(
        self,
        container: impl Into<String>,
        items: impl IntoIterator<Item = impl Into<String>>,
    ) -> Self {
        self.within_inset(container, 0.0, items)
    }

    /// Like [`within`](Self::within), and the items stay `inset` logical
    /// px clear of the container's top and bottom edges (its border).
    pub fn within_inset(
        mut self,
        container: impl Into<String>,
        inset: f32,
        items: impl IntoIterator<Item = impl Into<String>>,
    ) -> Self {
        self.rules.push(Rule {
            container: container.into(),
            items: items.into_iter().map(Into::into).collect(),
            inset,
            matched: AtomicUsize::new(0),
        });
        self
    }
}

fn shown(element: &ElementSnapshot) -> bool {
    !element.is_empty() && element.opacity > 0.0
}

impl Observation for Centered {
    fn rule(&self) -> &'static str {
        "centered"
    }

    fn observe(&self, frame: &Frame<'_>, findings: &mut Findings<'_>) {
        const EPS: f32 = 0.01;
        for rule in &self.rules {
            let containers = frame
                .elements
                .iter()
                .filter(|e| shown(e) && e.matches(&rule.container));
            for container in containers {
                let items = frame.elements.iter().filter(|e| {
                    !std::ptr::eq(*e, container)
                        && e.in_popup == container.in_popup
                        && shown(e)
                        && rule.items.iter().any(|s| e.matches(s))
                        && e.x >= container.x - EPS
                        && e.right() <= container.right() + EPS
                        && e.y < container.bottom()
                        && e.bottom() > container.y
                });
                for item in items {
                    rule.matched.fetch_add(1, Ordering::Relaxed);
                    let top = item.y - container.y;
                    let bottom = container.bottom() - item.bottom();
                    let mut problems = Vec::new();
                    if (top - bottom).abs() > self.tolerance {
                        problems.push(format!(
                            "not vertically centered (top gap {top}, bottom gap {bottom})"
                        ));
                    }
                    if rule.inset > 0.0 && (top < rule.inset - EPS || bottom < rule.inset - EPS) {
                        problems.push(format!(
                            "within the {}px border (top gap {top}, bottom gap {bottom})",
                            rule.inset
                        ));
                    }
                    if !problems.is_empty() {
                        findings.report(
                            frame.key_for(&format!("{} > {}", container.label, item.label)),
                            format!(
                                "`{}` in `{}`: {}",
                                item.label,
                                container.label,
                                problems.join("; ")
                            ),
                        );
                    }
                }
            }
        }
    }

    fn finish(&mut self, suite: &Suite<'_>, findings: &mut Findings<'_>) {
        if suite.filtered {
            return;
        }
        for rule in self
            .rules
            .iter()
            .filter(|r| r.matched.load(Ordering::Relaxed) == 0)
        {
            let items = rule.items.join(", ");
            findings.report(
                format!("unmatched/{} > {items}", rule.container),
                format!(
                    "no frame shows any of `{items}` within `{}`",
                    rule.container
                ),
            );
        }
    }
}
