//! Editing key frames on a timeline: a headless model ([`KeyframeEditor`])
//! plus the Slint view that draws it (`@origiri-keyframes/keyframes.slint`),
//! as a dope sheet or as curves over one selection and one time axis.
//!
//! The application owns the key frames. It hands them over as [`Group`]s
//! ([`KeyframeEditor::set_groups`]), forwards the view's input, applies the
//! [`Request`]s that come back to its own data, and hands the result over
//! again. It alone evaluates tracks: the view draws the curves the handles
//! describe, it does not compute values.
//!
//! Like `origiri-explorer`, this crate has no `slint` dependency: Slint's
//! generated types belong to the consuming application's compilation unit.

/// Absolute path to this crate's Slint UI library directory (`@origiri-keyframes`).
pub const UI_DIR: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/ui");

mod editor;
mod key;
mod value_axis;
mod view;

pub use editor::{Button, KeyframeEditor, Mode, Modifiers, Request, SelectedKeys, TrackEdit};
pub use key::{
    Group, Handle, HandleMode, Interpolation, Key, SAME_TIME, Track, TrackKind, fit_handle, settle,
};
pub use view::{CurveView, HandleView, KeyShape, KeyView, MarqueeView, RowView, ValueTick, View};
