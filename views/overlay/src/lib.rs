//! Pure OS-independent polar geometry, hit-testing, SVG wedge path
//! generation, and Slint overlay components (`@origiri-overlay/radial_menu.slint`,
//! `@origiri-overlay/pie_menu.slint`, `@origiri-overlay/radial_palette.slint`).
//!
//! Following the same pattern as `origiri-keyboard`, this crate has no `slint`
//! dependency and does not run `slint-build` itself: Slint's generated types
//! belong to the consuming application's compilation unit. Instead, `build.rs`
//! exports `ui/` via `links = "origiri_overlay"` (`DEP_ORIGIRI_OVERLAY_UI_DIR`),
//! which `origiri-build::configure()` registers as the `@origiri-overlay`
//! import library path.

/// Absolute path to this crate's Slint UI library directory (`@origiri-overlay`).
pub const UI_DIR: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/ui");

pub mod palette;
pub mod pie;
pub mod radial;
pub mod session;

pub use palette::{PALETTE_CANVAS_MARGIN, PaletteGeometry, PaletteSlotPosition};
pub use pie::{DEFAULT_PIE_ITEM_GAP, PIE_CANVAS_MARGIN, PieGeometry};
pub use radial::{
    DEFAULT_COMPACT_LABEL_THRESHOLD, DEFAULT_HUB_RIM_WIDTH, RADIAL_WINDOW_MARGIN, RadialGeometry,
    hub_indicator_arc_svg,
};
pub use session::{MenuMode, MenuSession, Outcome};
