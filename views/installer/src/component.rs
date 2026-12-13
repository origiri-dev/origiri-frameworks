//! Installable components, UI groups, and the dependency-aware [`Selection`].

use std::borrow::Borrow;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use crate::lang::Text;
use crate::spec::SpecError;

macro_rules! id_type {
    ($(#[$meta:meta])* $name:ident) => {
        $(#[$meta])*
        #[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
        pub struct $name(String);

        impl $name {
            pub fn new(id: impl Into<String>) -> Self {
                Self(id.into())
            }

            pub fn as_str(&self) -> &str {
                &self.0
            }
        }

        impl Borrow<str> for $name {
            fn borrow(&self) -> &str {
                &self.0
            }
        }

        impl From<&str> for $name {
            fn from(id: &str) -> Self {
                Self::new(id)
            }
        }

        impl fmt::Display for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str(&self.0)
            }
        }
    };
}

id_type!(
    /// Stable identifier of a [`Component`].
    ComponentId
);
id_type!(
    /// Stable identifier of a [`Group`].
    GroupId
);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// Always installed; cannot be switched off.
    Required,
    /// The user may switch it on or off; `default` is the initial state of a fresh install.
    Optional { default: bool },
}

/// One thing the user can install or leave out. Backend specifics (such as an
/// MSI feature name) are not part of it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Component {
    pub id: ComponentId,
    pub label: Text,
    pub description: Text,
    pub kind: Kind,
    /// Components that must be installed whenever this one is.
    pub requires: Vec<ComponentId>,
    /// Visual grouping on the components page. Has no effect on dependencies.
    pub group: Option<GroupId>,
    /// Sentence shown on the confirm page while this component is selected.
    pub confirm_note: Option<Text>,
}

impl Component {
    pub fn required(id: impl Into<String>, label: Text) -> Self {
        Self::new(id, label, Kind::Required)
    }

    pub fn optional(id: impl Into<String>, label: Text, default: bool) -> Self {
        Self::new(id, label, Kind::Optional { default })
    }

    fn new(id: impl Into<String>, label: Text, kind: Kind) -> Self {
        Self {
            id: ComponentId::new(id),
            label,
            description: Text::default(),
            kind,
            requires: Vec::new(),
            group: None,
            confirm_note: None,
        }
    }

    pub fn described(mut self, description: Text) -> Self {
        self.description = description;
        self
    }

    pub fn requiring(mut self, id: impl Into<String>) -> Self {
        self.requires.push(ComponentId::new(id));
        self
    }

    pub fn in_group(mut self, group: impl Into<String>) -> Self {
        self.group = Some(GroupId::new(group));
        self
    }

    pub fn noting(mut self, note: Text) -> Self {
        self.confirm_note = Some(note);
        self
    }

    pub fn is_required(&self) -> bool {
        matches!(self.kind, Kind::Required)
    }
}

/// A collapsible section on the components page.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Group {
    pub id: GroupId,
    pub label: Text,
    pub description: Text,
    pub badge: Option<Text>,
}

impl Group {
    pub fn new(id: impl Into<String>, label: Text) -> Self {
        Self {
            id: GroupId::new(id),
            label,
            description: Text::default(),
            badge: None,
        }
    }

    pub fn described(mut self, description: Text) -> Self {
        self.description = description;
        self
    }

    pub fn badged(mut self, badge: Text) -> Self {
        self.badge = Some(badge);
        self
    }
}

/// The components and groups of one application, in display order.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ComponentSet {
    pub components: Vec<Component>,
    pub groups: Vec<Group>,
}

impl ComponentSet {
    pub fn get(&self, id: &str) -> Option<&Component> {
        self.components.iter().find(|c| c.id.as_str() == id)
    }

    pub fn group(&self, id: &str) -> Option<&Group> {
        self.groups.iter().find(|g| g.id.as_str() == id)
    }

    /// `true` when the user has something to choose.
    pub fn has_optional(&self) -> bool {
        self.components.iter().any(|c| !c.is_required())
    }

    /// Checks ids, references, cycles and the required/optional rule.
    pub fn validate(&self) -> Result<(), SpecError> {
        let mut seen = BTreeSet::new();
        for c in &self.components {
            if !seen.insert(c.id.as_str()) {
                return Err(SpecError::DuplicateComponent(c.id.to_string()));
            }
            if !c.label.has_en() {
                return Err(SpecError::MissingEnglish(format!(
                    "component `{}` label",
                    c.id
                )));
            }
        }
        let mut groups = BTreeSet::new();
        for g in &self.groups {
            if !groups.insert(g.id.as_str()) {
                return Err(SpecError::DuplicateGroup(g.id.to_string()));
            }
            if !g.label.has_en() {
                return Err(SpecError::MissingEnglish(format!("group `{}` label", g.id)));
            }
        }
        for c in &self.components {
            if let Some(group) = &c.group
                && !groups.contains(group.as_str())
            {
                return Err(SpecError::UnknownGroup {
                    component: c.id.to_string(),
                    group: group.to_string(),
                });
            }
            for dep in &c.requires {
                let Some(target) = self.get(dep.as_str()) else {
                    return Err(SpecError::UnknownDependency {
                        component: c.id.to_string(),
                        requires: dep.to_string(),
                    });
                };
                if c.is_required() && !target.is_required() {
                    return Err(SpecError::RequiredNeedsOptional {
                        component: c.id.to_string(),
                        requires: dep.to_string(),
                    });
                }
            }
        }
        self.check_acyclic()
    }

    fn check_acyclic(&self) -> Result<(), SpecError> {
        // Iterative DFS with three colors.
        #[derive(Clone, Copy, PartialEq)]
        enum Mark {
            Visiting,
            Done,
        }
        let mut marks: BTreeMap<&str, Mark> = BTreeMap::new();
        for start in &self.components {
            if marks.contains_key(start.id.as_str()) {
                continue;
            }
            let mut stack: Vec<(&Component, usize)> = vec![(start, 0)];
            marks.insert(start.id.as_str(), Mark::Visiting);
            while let Some((node, next)) = stack.pop() {
                if let Some(dep) = node.requires.get(next) {
                    stack.push((node, next + 1));
                    let Some(target) = self.get(dep.as_str()) else {
                        continue;
                    };
                    match marks.get(target.id.as_str()) {
                        Some(Mark::Visiting) => {
                            return Err(SpecError::DependencyCycle(target.id.to_string()));
                        }
                        Some(Mark::Done) => {}
                        None => {
                            marks.insert(target.id.as_str(), Mark::Visiting);
                            stack.push((target, 0));
                        }
                    }
                } else {
                    marks.insert(node.id.as_str(), Mark::Done);
                }
            }
        }
        Ok(())
    }

    fn requirements_of(&self, id: &str) -> Vec<&Component> {
        let mut out: Vec<&Component> = Vec::new();
        let mut todo = vec![id];
        while let Some(current) = todo.pop() {
            let Some(c) = self.get(current) else { continue };
            if out.iter().any(|seen| seen.id == c.id) {
                continue;
            }
            out.push(c);
            todo.extend(c.requires.iter().map(ComponentId::as_str));
        }
        out
    }

    fn dependents_of(&self, id: &str) -> Vec<&Component> {
        let mut out: Vec<&Component> = Vec::new();
        let mut todo = vec![id];
        while let Some(current) = todo.pop() {
            for c in &self.components {
                if c.requires.iter().any(|r| r.as_str() == current)
                    && !out.iter().any(|seen| seen.id == c.id)
                {
                    out.push(c);
                    todo.push(c.id.as_str());
                }
            }
        }
        out
    }
}

/// The components chosen to be installed. Required components are always in it, and
/// every selected component's requirements are selected too.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Selection {
    ids: BTreeSet<ComponentId>,
}

impl Selection {
    /// The initial selection of a fresh install.
    pub fn defaults(set: &ComponentSet) -> Self {
        let mut selection = Self::default();
        for c in &set.components {
            if matches!(c.kind, Kind::Required | Kind::Optional { default: true }) {
                selection.select(set, c.id.as_str());
            }
        }
        selection
    }

    /// A selection of exactly `ids` plus whatever is required and implied.
    pub fn of<'a>(set: &ComponentSet, ids: impl IntoIterator<Item = &'a str>) -> Self {
        let mut selection = Self::default();
        for c in set.components.iter().filter(|c| c.is_required()) {
            selection.select(set, c.id.as_str());
        }
        for id in ids {
            selection.select(set, id);
        }
        selection
    }

    pub fn contains(&self, id: &str) -> bool {
        self.ids.contains(id)
    }

    pub fn iter(&self) -> impl Iterator<Item = &ComponentId> {
        self.ids.iter()
    }

    /// Selects `id` and everything it requires. Unknown ids are ignored.
    pub fn select(&mut self, set: &ComponentSet, id: &str) {
        for c in set.requirements_of(id) {
            self.ids.insert(c.id.clone());
        }
    }

    /// Deselects `id` and everything that requires it. Required components stay.
    pub fn deselect(&mut self, set: &ComponentSet, id: &str) {
        let Some(target) = set.get(id) else { return };
        if target.is_required() {
            return;
        }
        self.ids.remove(id);
        for c in set.dependents_of(id) {
            if !c.is_required() {
                self.ids.remove(c.id.as_str());
            }
        }
    }

    pub fn set(&mut self, set: &ComponentSet, id: &str, enabled: bool) {
        if enabled {
            self.select(set, id);
        } else {
            self.deselect(set, id);
        }
    }

    /// Components selected here but not in `previous`, in set order.
    pub fn added_since<'a>(&self, previous: &Self, set: &'a ComponentSet) -> Vec<&'a Component> {
        set.components
            .iter()
            .filter(|c| self.contains(c.id.as_str()) && !previous.contains(c.id.as_str()))
            .collect()
    }

    /// Components selected in `previous` but not here, in set order.
    pub fn removed_since<'a>(&self, previous: &Self, set: &'a ComponentSet) -> Vec<&'a Component> {
        set.components
            .iter()
            .filter(|c| !self.contains(c.id.as_str()) && previous.contains(c.id.as_str()))
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn t(s: &str) -> Text {
        Text::en(s)
    }

    fn sample() -> ComponentSet {
        ComponentSet {
            components: vec![
                Component::required("core", t("Core")),
                Component::optional("gui", t("GUI"), true),
                Component::optional("lan", t("LAN"), false).in_group("net"),
                Component::optional("clip", t("Clipboard"), false)
                    .requiring("lan")
                    .in_group("net"),
                Component::optional("drop", t("Drop"), false)
                    .requiring("lan")
                    .in_group("net"),
            ],
            groups: vec![Group::new("net", t("Network"))],
        }
    }

    #[test]
    fn defaults_include_required_and_default_on() {
        let set = sample();
        let sel = Selection::defaults(&set);
        assert!(sel.contains("core") && sel.contains("gui"));
        assert!(!sel.contains("lan") && !sel.contains("clip"));
    }

    #[test]
    fn enabling_pulls_requirements_and_disabling_cascades() {
        let set = sample();
        let mut sel = Selection::defaults(&set);
        sel.select(&set, "clip");
        assert!(sel.contains("lan") && sel.contains("clip"));
        sel.select(&set, "drop");
        sel.deselect(&set, "lan");
        assert!(!sel.contains("lan") && !sel.contains("clip") && !sel.contains("drop"));
        assert!(sel.contains("core"), "required is never removed");
        sel.deselect(&set, "core");
        assert!(sel.contains("core"));
    }

    #[test]
    fn diff_is_reported_in_set_order() {
        let set = sample();
        let before = Selection::of(&set, ["gui", "clip"]);
        let after = Selection::of(&set, ["drop"]);
        let added: Vec<_> = after
            .added_since(&before, &set)
            .iter()
            .map(|c| c.id.as_str())
            .collect();
        let removed: Vec<_> = after
            .removed_since(&before, &set)
            .iter()
            .map(|c| c.id.as_str())
            .collect();
        assert_eq!(added, ["drop"]);
        assert_eq!(removed, ["gui", "clip"]);
    }

    #[test]
    fn validation_rejects_bad_sets() {
        assert_eq!(sample().validate(), Ok(()));

        let mut dup = sample();
        dup.components
            .push(Component::optional("gui", t("again"), false));
        assert_eq!(
            dup.validate(),
            Err(SpecError::DuplicateComponent("gui".into()))
        );

        let mut unknown = sample();
        unknown
            .components
            .push(Component::optional("x", t("X"), false).requiring("nope"));
        assert!(matches!(
            unknown.validate(),
            Err(SpecError::UnknownDependency { .. })
        ));

        let mut group = sample();
        group
            .components
            .push(Component::optional("y", t("Y"), false).in_group("nope"));
        assert!(matches!(
            group.validate(),
            Err(SpecError::UnknownGroup { .. })
        ));

        let mut cycle = sample();
        cycle
            .components
            .push(Component::optional("a", t("A"), false).requiring("b"));
        cycle
            .components
            .push(Component::optional("b", t("B"), false).requiring("a"));
        assert!(matches!(
            cycle.validate(),
            Err(SpecError::DependencyCycle(_))
        ));

        let mut req = sample();
        req.components
            .push(Component::required("r", t("R")).requiring("gui"));
        assert!(matches!(
            req.validate(),
            Err(SpecError::RequiredNeedsOptional { .. })
        ));

        let mut no_en = sample();
        no_en
            .components
            .push(Component::optional("z", Text::default(), false));
        assert!(matches!(
            no_en.validate(),
            Err(SpecError::MissingEnglish(_))
        ));
    }
}
