//! The bar of a pane or a tabs group: what it is operated by, on the window's
//! ground outside of its frame. It has the pane's name or the tabs, and at its
//! end the buttons that are the same for every pane.
//!
//! - It is above the pane, or at its left.
//! - It can be left out, unless it is all there is to operate the pane by: in a
//!   window with nothing else, or while the pane is maximized.
//! - A folded pane is only its bar, which lies across the split it is in. Its
//!   content shows over the others while the user looks at it.

use serde::{Deserialize, Serialize};

/// What the tabs of a bar show.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum BarLabels {
    /// Their icons and their labels.
    #[default]
    All,
    Labels,
    Icons,
    /// Their icons, and beside the current one's its label.
    Current,
}

/// How the user set the bar of a pane or group.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct PaneBar {
    pub hidden: bool,
    pub folded: bool,
    /// At the left of the pane instead of above it, while that is open.
    pub left: bool,
    /// It has nothing to fold it by.
    pub stays_open: bool,
    pub labels: BarLabels,
    /// How far the folded pane's content reaches out from the bar, once the
    /// user changed that.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub overlay_size: Option<f32>,
}

impl PaneBar {
    pub fn is_default(&self) -> bool {
        *self == Self::default()
    }

    pub fn is_folded(&self) -> bool {
        self.folded && !self.stays_open
    }
}
