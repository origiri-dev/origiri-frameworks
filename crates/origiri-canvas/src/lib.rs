//! Shared 2D infinite-canvas primitives: camera/LOD, spatial grid, pointer gestures,
//! wheel momentum, and geometry helpers.

pub mod camera;
pub mod geometry;
pub mod gesture;
pub mod image_calc;
pub mod momentum;
pub mod side;
pub mod spatial;

pub use camera::{Camera, LodLevel};
pub use geometry::{cubic_bezier_point, rect_intersects, screen_to_content, segments_intersect};
pub use gesture::DragGesture;
pub use image_calc::calc_image_card_height;
pub use momentum::WheelMomentum;
pub use side::Side;
pub use spatial::{Bounded, Rect, SpatialGrid};
