//! Taking things by their edges, corners and handles: what is under the
//! pointer, and what a drag of it does. No UI toolkit, and nothing is drawn.
//!
//! - [`Layout`] and [`Drag`]: a box with handles around something on a canvas,
//!   which may be turned and seen through any view.
//! - [`edge_at`] and [`resize`]: the upright rectangle of a window or a pinned
//!   picture, taken by its border.
//!
//! How handles look is `origiri_theme::HandleTokens`.

mod frame;
mod window;

pub use frame::{Change, Drag, Handle, Layout, Measures, Modifiers};
pub use window::{Limits, Rect, edge_at, resize};

use glam::Vec2;

/// An edge or a corner of a box, y down.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Edge {
    Top,
    Bottom,
    Left,
    Right,
    TopLeft,
    TopRight,
    BottomLeft,
    BottomRight,
}

impl Edge {
    pub const ALL: [Self; 8] = [
        Self::TopLeft,
        Self::Top,
        Self::TopRight,
        Self::Right,
        Self::BottomRight,
        Self::Bottom,
        Self::BottomLeft,
        Self::Left,
    ];

    /// Out of the box: -1, 0 or 1 on each axis.
    pub fn outward(self) -> Vec2 {
        let (x, y) = match self {
            Self::Top => (0.0, -1.0),
            Self::Bottom => (0.0, 1.0),
            Self::Left => (-1.0, 0.0),
            Self::Right => (1.0, 0.0),
            Self::TopLeft => (-1.0, -1.0),
            Self::TopRight => (1.0, -1.0),
            Self::BottomLeft => (-1.0, 1.0),
            Self::BottomRight => (1.0, 1.0),
        };
        Vec2::new(x, y)
    }

    /// Where it is, as shares of the box: 0, a half or 1 on each axis.
    pub fn share(self) -> Vec2 {
        (self.outward() + 1.0) / 2.0
    }

    pub fn is_corner(self) -> bool {
        self.outward().abs() == Vec2::ONE
    }

    /// The pointer over it, on an upright box.
    pub fn cursor(self) -> Cursor {
        Cursor::along(self.outward())
    }
}

/// What the pointer looks like over a handle.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Cursor {
    Move,
    Turn,
    /// Left and right.
    Horizontal,
    /// Up and down.
    Vertical,
    /// Upper left and lower right.
    Falling,
    /// Lower left and upper right.
    Rising,
}

impl Cursor {
    /// For what is dragged in a direction on the screen: the nearest there is.
    fn along(direction: Vec2) -> Self {
        let eighths = (direction.to_angle() / std::f32::consts::FRAC_PI_4).round() as i32;
        match eighths.rem_euclid(4) {
            0 => Self::Horizontal,
            1 => Self::Falling,
            2 => Self::Vertical,
            _ => Self::Rising,
        }
    }
}
