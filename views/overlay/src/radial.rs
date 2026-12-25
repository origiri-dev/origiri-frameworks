//! Pure OS-independent polar geometry, hit-testing, and SVG annular wedge path
//! generation for circular radial menus.

use std::f32::consts::{PI, TAU};

/// Margin in logical pixels around the outer radial wedge ring on each side of
/// the square overlay window (`window_size = outer_radius * 2 + margin * 2`).
pub const RADIAL_WINDOW_MARGIN: f32 = 10.0;

/// Default sector label-width threshold (in logical pixels) below which
/// icon-bearing sectors automatically collapse to compact icon-only mode.
pub const DEFAULT_COMPACT_LABEL_THRESHOLD: f32 = 64.0;

/// Default stroke/border thickness in logical pixels for the central hub circle
/// and its pointer-tracking directional rim arc.
pub const DEFAULT_HUB_RIM_WIDTH: f32 = 4.0;

/// Geometry of a circular radial menu in logical pixels.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RadialGeometry {
    pub window_size: f32,
    pub center_radius: f32,
    pub inner_wedge_radius: f32,
    pub outer_wedge_radius: f32,
    pub item_ring_radius: f32,
    pub sector_gap: f32,
}

impl Default for RadialGeometry {
    fn default() -> Self {
        Self {
            window_size: 360.0,
            center_radius: 44.0,
            inner_wedge_radius: 48.0,
            outer_wedge_radius: 170.0,
            item_ring_radius: 112.0,
            sector_gap: 4.0,
        }
    }
}

impl RadialGeometry {
    /// Builds [`RadialGeometry`] from explicit radii and inter-sector gap in
    /// logical pixels, deriving `item_ring_radius` and `window_size`.
    pub fn from_radii(
        center_radius: f32,
        inner_radius: f32,
        outer_radius: f32,
        sector_gap: f32,
    ) -> Self {
        let item_ring_radius = (inner_radius + outer_radius) * 0.5;
        let window_size = outer_radius * 2.0 + RADIAL_WINDOW_MARGIN * 2.0;
        Self {
            window_size,
            center_radius,
            inner_wedge_radius: inner_radius,
            outer_wedge_radius: outer_radius,
            item_ring_radius,
            sector_gap,
        }
    }

    /// Half of the square window size (center coordinate).
    pub fn half(&self) -> f32 {
        self.window_size * 0.5
    }

    /// Returns the sector index for pointer offset `(dx, dy)` from the center,
    /// or `None` if inside the center dead-zone or `count == 0`.
    ///
    /// Sector 0 is centered at 12 o'clock (top), increasing clockwise.
    pub fn sector_at(&self, dx: f32, dy: f32, count: usize) -> Option<usize> {
        if count == 0 {
            return None;
        }
        let dist_sq = dx * dx + dy * dy;
        if dist_sq <= self.center_radius * self.center_radius {
            return None;
        }
        let sector_angle = TAU / (count as f32);
        let mut angle = dx.atan2(-dy);
        if angle < 0.0 {
            angle += TAU;
        }
        let shifted = (angle + sector_angle * 0.5) % TAU;
        Some(((shifted / sector_angle).floor() as usize) % count)
    }

    /// Center `(x, y)` in logical pixels for item `index` out of `count`.
    pub fn item_center(&self, index: usize, count: usize) -> (f32, f32) {
        let half = self.half();
        if count == 0 {
            return (half, half);
        }
        let angle = (index as f32) * (TAU / (count as f32));
        (
            half + self.item_ring_radius * angle.sin(),
            half - self.item_ring_radius * angle.cos(),
        )
    }

    /// Maximum label box width in logical pixels that fits inside a sector
    /// without overlapping neighboring labels.
    pub fn item_label_width(&self, count: usize) -> f32 {
        let ring_thickness = (self.outer_wedge_radius - self.inner_wedge_radius).max(0.0);
        let max_width = (ring_thickness - 30.0).clamp(56.0, 120.0);
        if count <= 1 {
            return max_width;
        }
        let chord = 2.0 * self.item_ring_radius * (PI / (count as f32)).sin();
        (chord - self.sector_gap - 8.0).clamp(44.0, max_width)
    }

    /// Returns `true` when sectors are narrower than `threshold` logical pixels
    /// and should collapse to compact icon-only presentation.
    pub fn is_compact(&self, count: usize, threshold: f32) -> bool {
        self.item_label_width(count) < threshold
    }

    /// Generates an SVG arc path along the centerline of the center circle's
    /// inner border (`center_radius - DEFAULT_HUB_RIM_WIDTH / 2`) centered on
    /// the pointer's exact direction `(dx, dy)` with angular span `360° / count`.
    ///
    /// Returns an empty string when `count == 0` or the pointer is inside the
    /// center dead-zone (`dx^2 + dy^2 <= center_radius^2`).
    pub fn indicator_arc_svg(&self, dx: f32, dy: f32, count: usize) -> String {
        if count == 0 || dx * dx + dy * dy <= self.center_radius * self.center_radius {
            return String::new();
        }
        let half = self.half();
        let arc_radius = (self.center_radius - DEFAULT_HUB_RIM_WIDTH * 0.5).max(1.0);
        hub_indicator_arc_svg(half, half, arc_radius, dx, dy, count)
    }

    /// Generates an SVG path string for the annular sector wedge of `index` out of `count`.
    pub fn sector_wedge_svg(&self, index: usize, count: usize) -> String {
        if count == 0 {
            return String::new();
        }
        let half = self.half();
        let r_in = self.inner_wedge_radius;
        let r_out = self.outer_wedge_radius;

        if count == 1 {
            return format!(
                "M {half:.2} {top_out:.2} A {r_out:.2} {r_out:.2} 0 1 1 {half:.2} {bot_out:.2} \
                 A {r_out:.2} {r_out:.2} 0 1 1 {half:.2} {top_out:.2} \
                 M {half:.2} {top_in:.2} A {r_in:.2} {r_in:.2} 0 1 0 {half:.2} {bot_in:.2} \
                 A {r_in:.2} {r_in:.2} 0 1 0 {half:.2} {top_in:.2} Z",
                top_out = half - r_out,
                bot_out = half + r_out,
                top_in = half - r_in,
                bot_in = half + r_in,
            );
        }

        let step = TAU / (count as f32);
        let center_angle = (index as f32) * step;
        // Leave a uniform physical gap between adjacent sectors so wedges and
        // selection strokes never overlap (or zero inset when sector_gap == 0).
        let (gap_out, gap_in) = if self.sector_gap <= 0.0 {
            (0.0, 0.0)
        } else {
            (
                (self.sector_gap / r_out).min(step * 0.15),
                (self.sector_gap / r_in).min(step * 0.25),
            )
        };
        let ao0 = center_angle - (step - gap_out) * 0.5;
        let ao1 = center_angle + (step - gap_out) * 0.5;
        let ai0 = center_angle - (step - gap_in) * 0.5;
        let ai1 = center_angle + (step - gap_in) * 0.5;
        let large_arc_out = usize::from((ao1 - ao0) > PI);
        let large_arc_in = usize::from((ai1 - ai0) > PI);

        let pt = |r: f32, a: f32| -> (f32, f32) { (half + r * a.sin(), half - r * a.cos()) };
        let (ox0, oy0) = pt(r_out, ao0);
        let (ox1, oy1) = pt(r_out, ao1);
        let (ix1, iy1) = pt(r_in, ai1);
        let (ix0, iy0) = pt(r_in, ai0);

        format!(
            "M {ox0:.2} {oy0:.2} A {r_out:.2} {r_out:.2} 0 {large_arc_out} 1 {ox1:.2} {oy1:.2} \
             L {ix1:.2} {iy1:.2} A {r_in:.2} {r_in:.2} 0 {large_arc_in} 0 {ix0:.2} {iy0:.2} Z"
        )
    }
}

/// Builds an SVG arc path on a circle of `(cx, cy, radius)` centered on the
/// pointer direction `(dx, dy)` with angular sweep `TAU / count`.
///
/// Returns an empty string when `count == 0`, `radius <= 0.0`, or `(dx, dy)` is
/// the zero vector.
pub fn hub_indicator_arc_svg(
    cx: f32,
    cy: f32,
    radius: f32,
    dx: f32,
    dy: f32,
    count: usize,
) -> String {
    if count == 0 || radius <= 0.0 || (dx == 0.0 && dy == 0.0) {
        return String::new();
    }
    if count == 1 {
        return format!(
            "M {cx:.2} {top:.2} A {radius:.2} {radius:.2} 0 1 1 {cx:.2} {bot:.2} \
             A {radius:.2} {radius:.2} 0 1 1 {cx:.2} {top:.2}",
            top = cy - radius,
            bot = cy + radius,
        );
    }
    let angle = dx.atan2(-dy);
    let half_sweep = (TAU / (count as f32)) * 0.5;
    let a0 = angle - half_sweep;
    let a1 = angle + half_sweep;
    let x0 = cx + radius * a0.sin();
    let y0 = cy - radius * a0.cos();
    let x1 = cx + radius * a1.sin();
    let y1 = cy - radius * a1.cos();
    let large_arc = usize::from((a1 - a0) > PI);
    format!("M {x0:.2} {y0:.2} A {radius:.2} {radius:.2} 0 {large_arc} 1 {x1:.2} {y1:.2}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn from_radii_computes_derived_dimensions_and_dead_zone() {
        let geom = RadialGeometry::from_radii(64.0, 72.0, 220.0, 10.0);
        assert_eq!(geom.center_radius, 64.0);
        assert_eq!(geom.inner_wedge_radius, 72.0);
        assert_eq!(geom.outer_wedge_radius, 220.0);
        assert_eq!(geom.sector_gap, 10.0);
        assert_eq!(geom.item_ring_radius, 146.0);
        assert_eq!(geom.window_size, 220.0 * 2.0 + RADIAL_WINDOW_MARGIN * 2.0);
        assert_eq!(geom.half(), 230.0);

        // Custom center dead-zone radius applies to hit-testing.
        assert_eq!(geom.sector_at(0.0, -64.0, 4), None);
        assert_eq!(geom.sector_at(0.0, -65.0, 4), Some(0));
        assert_eq!(geom.sector_at(64.0, 0.0, 4), None);
        assert_eq!(geom.sector_at(65.0, 0.0, 4), Some(1));
    }

    #[test]
    fn sector_at_respects_dead_zone_and_maps_clockwise_from_top() {
        let geom = RadialGeometry::default();
        assert_eq!(geom.sector_at(0.0, -100.0, 0), None);
        assert_eq!(geom.sector_at(0.0, 0.0, 4), None);
        assert_eq!(geom.sector_at(20.0, -20.0, 4), None);
        assert_eq!(geom.sector_at(0.0, -44.0, 4), None);
        assert_eq!(geom.sector_at(0.0, -45.0, 4), Some(0));

        assert_eq!(geom.sector_at(0.0, -100.0, 4), Some(0));
        assert_eq!(geom.sector_at(100.0, 0.0, 4), Some(1));
        assert_eq!(geom.sector_at(0.0, 100.0, 4), Some(2));
        assert_eq!(geom.sector_at(-100.0, 0.0, 4), Some(3));
    }

    #[test]
    fn item_center_places_cardinal_sectors_around_ring() {
        let geom = RadialGeometry::default();
        let half = geom.half();
        assert_eq!(geom.item_center(0, 0), (half, half));

        let approx = |a: (f32, f32), b: (f32, f32)| {
            assert!(
                (a.0 - b.0).abs() < 1e-3 && (a.1 - b.1).abs() < 1e-3,
                "{a:?} != {b:?}"
            );
        };
        approx(geom.item_center(0, 4), (half, half - geom.item_ring_radius));
        approx(geom.item_center(1, 4), (half + geom.item_ring_radius, half));
        approx(geom.item_center(2, 4), (half, half + geom.item_ring_radius));
        approx(geom.item_center(3, 4), (half - geom.item_ring_radius, half));
    }

    #[test]
    fn item_label_width_clamps_for_sparse_and_dense_wheels() {
        let geom = RadialGeometry::default();
        assert_eq!(geom.item_label_width(1), 92.0);
        assert_eq!(geom.item_label_width(4), 92.0);
        assert!(geom.item_label_width(8) < 85.0);
        assert!(geom.item_label_width(12) >= 44.0);
    }

    #[test]
    fn sector_wedge_svg_builds_valid_paths_and_respects_gap() {
        let geom = RadialGeometry::default();
        assert!(geom.sector_wedge_svg(0, 0).is_empty());

        let p4 = geom.sector_wedge_svg(0, 4);
        assert!(p4.starts_with("M "));
        assert!(p4.contains(" A 170.00 170.00 0 0 1 "));
        assert!(p4.ends_with(" Z"));

        let p1 = geom.sector_wedge_svg(0, 1);
        assert!(p1.contains(" A 170.00 170.00 0 1 1 "));
        assert!(p1.ends_with(" Z"));

        let g_zero = RadialGeometry::from_radii(40.0, 50.0, 150.0, 0.0);
        let g_wide = RadialGeometry::from_radii(40.0, 50.0, 150.0, 16.0);

        let p_zero = g_zero.sector_wedge_svg(0, 4);
        let p_wide = g_wide.sector_wedge_svg(0, 4);
        assert!(p_zero.contains(" A 150.00 150.00 0 0 1 "));
        assert!(p_zero.contains(" A 50.00 50.00 0 0 0 "));
        assert_ne!(p_zero, p_wide);

        // With sector_gap == 0 and 4 sectors, sector 0 starts at -45 deg (top-left).
        let half = g_zero.half();
        let expected_ox0 = half + 150.0 * (-PI / 4.0).sin();
        let expected_oy0 = half - 150.0 * (-PI / 4.0).cos();
        let expected_prefix = format!("M {expected_ox0:.2} {expected_oy0:.2} ");
        assert!(
            p_zero.starts_with(&expected_prefix),
            "expected zero-gap path to start with '{expected_prefix}', got '{p_zero}'"
        );
    }

    #[test]
    fn is_compact_triggers_for_narrow_rings_and_dense_wheels() {
        let wide = RadialGeometry::default();
        assert!(!wide.is_compact(4, DEFAULT_COMPACT_LABEL_THRESHOLD));

        // Dense wheel with many sectors collapses below threshold.
        assert!(wide.is_compact(10, DEFAULT_COMPACT_LABEL_THRESHOLD));

        // Compact wheel with narrow ring collapses even with fewer sectors.
        let narrow = RadialGeometry::from_radii(32.0, 36.0, 96.0, 4.0);
        assert!(narrow.is_compact(6, DEFAULT_COMPACT_LABEL_THRESHOLD));
    }

    #[test]
    fn indicator_arc_svg_tracks_pointer_angle_outside_dead_zone() {
        let geom = RadialGeometry::default();
        assert!(geom.indicator_arc_svg(0.0, 0.0, 4).is_empty());
        assert!(geom.indicator_arc_svg(0.0, -44.0, 4).is_empty());
        assert!(geom.indicator_arc_svg(0.0, -100.0, 0).is_empty());

        let north = geom.indicator_arc_svg(0.0, -100.0, 4);
        let slightly_east = geom.indicator_arc_svg(20.0, -100.0, 4);
        assert!(north.starts_with("M "));
        assert!(north.contains(" A 42.00 42.00 0 0 1 "));
        // Arc follows continuous pointer angle even within the same sector.
        assert_ne!(north, slightly_east);
    }
}
