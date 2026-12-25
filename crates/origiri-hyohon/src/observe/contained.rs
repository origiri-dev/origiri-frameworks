use super::{Findings, Observation, Suite};
use crate::frame::Frame;
use std::sync::atomic::{AtomicUsize, Ordering};

/// Declared containment: in every frame, each element matching an item
/// selector that shares a row with an element matching its container
/// selector (overlaps it vertically) stays inside the container, less a
/// padding. The element's full rect counts, not what a clip leaves
/// visible: a toolbar that clips hides an item spilling past its edge
/// instead of showing it.
///
/// Selectors match a qualified id or a type (see
/// [`ElementSnapshot::matches`](crate::ElementSnapshot::matches)). A
/// declaration that matched nothing in the whole run is reported.
///
/// ```
/// use origiri_hyohon::observe::Contained;
///
/// let contained = Contained::default()
///     .within_padding("ToolBar", 8.0, 4.0, ["ActionButton", "Text"]);
/// ```
#[derive(Default)]
pub struct Contained {
    rules: Vec<Rule>,
}

struct Rule {
    container: String,
    items: Vec<String>,
    horizontal: f32,
    vertical: f32,
    matched: AtomicUsize,
}

impl Contained {
    /// `items` stay inside `container`.
    pub fn within(
        self,
        container: impl Into<String>,
        items: impl IntoIterator<Item = impl Into<String>>,
    ) -> Self {
        self.within_padding(container, 0.0, 0.0, items)
    }

    /// `items` stay inside `container` less `horizontal` px on the left and
    /// right and `vertical` px on the top and bottom (its padding).
    pub fn within_padding(
        mut self,
        container: impl Into<String>,
        horizontal: f32,
        vertical: f32,
        items: impl IntoIterator<Item = impl Into<String>>,
    ) -> Self {
        self.rules.push(Rule {
            container: container.into(),
            items: items.into_iter().map(Into::into).collect(),
            horizontal,
            vertical,
            matched: AtomicUsize::new(0),
        });
        self
    }
}

impl Observation for Contained {
    fn rule(&self) -> &'static str {
        "contained"
    }

    fn observe(&self, frame: &Frame<'_>, findings: &mut Findings<'_>) {
        const EPS: f32 = 0.5;
        let shown = |e: &&crate::ElementSnapshot| !e.is_empty() && e.opacity > 0.0;
        for rule in &self.rules {
            let containers = frame
                .elements
                .iter()
                .filter(shown)
                .filter(|e| e.matches(&rule.container));
            for container in containers {
                let (left, right) = (
                    container.x + rule.horizontal,
                    container.right() - rule.horizontal,
                );
                let (top, bottom) = (
                    container.y + rule.vertical,
                    container.bottom() - rule.vertical,
                );
                let items = frame.elements.iter().filter(shown).filter(|e| {
                    !std::ptr::eq(*e, container)
                        && e.in_popup == container.in_popup
                        && rule.items.iter().any(|s| e.matches(s))
                        && e.y < container.bottom()
                        && e.bottom() > container.y
                });
                for item in items {
                    rule.matched.fetch_add(1, Ordering::Relaxed);
                    let outside = item.x < left - EPS
                        || item.right() > right + EPS
                        || item.y < top - EPS
                        || item.bottom() > bottom + EPS;
                    if outside {
                        findings.report(
                            frame.key_for(&format!("{} > {}", container.label, item.label)),
                            format!(
                                "`{}` at ({}, {}) {}x{} leaves `{}`'s content box ({left}..{right}, {top}..{bottom})",
                                item.label, item.x, item.y, item.width, item.height, container.label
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
                format!("no frame shows any of `{items}` with `{}`", rule.container),
            );
        }
    }
}
