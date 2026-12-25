//! What every timeline editor shares: the time axis (`TimeAxis`) and Slint
//! parts drawn against it (`@origiri-timeline/timeline.slint`: ruler, grid
//! lines, playhead, track headers, range bar).
//!
//! It knows nothing about what sits on the tracks. Editors of particular
//! items (key frames: `origiri-keyframes`) build their rows from these parts
//! and hold their items themselves, as points or as intervals of time.
//!
//! Like `origiri-explorer`, this crate has no `slint` dependency: Slint's
//! generated types belong to the consuming application's compilation unit.

/// Absolute path to this crate's Slint UI library directory (`@origiri-timeline`).
pub const UI_DIR: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/ui");

mod axis;

pub use axis::{RangeBar, Tick, TimeAxis, format_time};
