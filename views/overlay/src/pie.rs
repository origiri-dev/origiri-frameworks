//! Pure OS-independent polar geometry and hit-testing for radial pie menus
//! where independent pill cards orbit a small central hub without overlapping.

use std::f32::consts::TAU;

/// Margin in logical pixels around the outermost pie card edges on each side
/// of the canvas.
pub const PIE_CANVAS_MARGIN: f32 = 16.0;

/// Default minimum gap in logical pixels enforced between neighboring pie cards.
pub const DEFAULT_PIE_ITEM_GAP: f32 = 8.0;

/// Geometry of a radial pie menu in logical pixels.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PieGeometry {
    pub center_radius: f32,
    pub orbit_radius: f32,
    pub item_width: f32,
    pub item_height: f32,
    pub item_gap: f32,
    pub canvas_width: f32,
    pub canvas_height: f32,
}

impl Default for PieGeometry {
    fn default() -> Self {
        Self::new(28.0, 84.0, 128.0, 34.0)
    }
}

impl PieGeometry {
    /// Builds [`PieGeometry`] from hub radius, inner-edge orbit radius, and card
    /// dimensions in logical pixels, using [`DEFAULT_PIE_ITEM_GAP`] and deriving
    /// baseline `canvas_width` and `canvas_height`.
    pub fn new(center_radius: f32, orbit_radius: f32, item_width: f32, item_height: f32) -> Self {
        let canvas_width = (orbit_radius + item_width + PIE_CANVAS_MARGIN) * 2.0;
        let canvas_height = (orbit_radius + item_height + PIE_CANVAS_MARGIN) * 2.0;
        Self {
            center_radius,
            orbit_radius,
            item_width,
            item_height,
            item_gap: DEFAULT_PIE_ITEM_GAP,
            canvas_width,
            canvas_height,
        }
    }

    /// Returns a copy of this geometry with a custom minimum `item_gap` in
    /// logical pixels.
    pub fn with_gap(mut self, gap: f32) -> Self {
        self.item_gap = gap.max(0.0);
        self
    }

    /// Center `(x, y)` of the baseline canvas in logical pixels.
    pub fn center(&self) -> (f32, f32) {
        (self.canvas_width * 0.5, self.canvas_height * 0.5)
    }

    /// Returns the sector index for pointer offset `(dx, dy)` from the center,
    /// or `None` if inside the central hub dead-zone or `count == 0`.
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

    /// Computes deterministic, non-overlapping `(dx, dy)` card center offsets
    /// from the canvas center for `count` items placed clockwise from 12 o'clock.
    ///
    /// Each card starts with inner-edge alignment along `orbit_radius`, then a
    /// single-pass vertical separation ensures every pair of cards maintains at
    /// least `item_gap` clearance.
    pub fn item_offsets(&self, count: usize) -> Vec<(f32, f32)> {
        if count == 0 {
            return Vec::new();
        }
        let half_w = self.item_width * 0.5;
        let half_h = self.item_height * 0.5;
        let min_y_step = self.item_height + self.item_gap;
        let step = TAU / (count as f32);

        let mut offsets = Vec::with_capacity(count);
        let mut right_upper = Vec::new();
        let mut right_lower = Vec::new();
        let mut right_equator = Vec::new();
        let mut left_upper = Vec::new();
        let mut left_lower = Vec::new();
        let mut left_equator = Vec::new();
        let mut pure_top = Vec::new();
        let mut pure_bottom = Vec::new();

        for i in 0..count {
            let angle = (i as f32) * step;
            let ux = angle.sin();
            let uy = -angle.cos();
            let ax = self.orbit_radius * ux;
            let ay = self.orbit_radius * uy;
            let x_off = if ux > 1e-3 {
                half_w
            } else if ux < -1e-3 {
                -half_w
            } else {
                0.0
            };
            let y_off = half_h * uy;
            let dx = ax + x_off;
            let dy = ay + y_off;
            offsets.push((dx, dy));

            if ux > 1e-3 {
                if dy.abs() <= 1e-3 {
                    right_equator.push(i);
                } else if dy < 0.0 {
                    right_upper.push(i);
                } else {
                    right_lower.push(i);
                }
            } else if ux < -1e-3 {
                if dy.abs() <= 1e-3 {
                    left_equator.push(i);
                } else if dy < 0.0 {
                    left_upper.push(i);
                } else {
                    left_lower.push(i);
                }
            } else if uy < 0.0 {
                pure_top.push(i);
            } else if uy > 0.0 {
                pure_bottom.push(i);
            }
        }

        separate_side(
            &mut offsets,
            &mut right_upper,
            &mut right_lower,
            &right_equator,
            min_y_step,
        );
        separate_side(
            &mut offsets,
            &mut left_upper,
            &mut left_lower,
            &left_equator,
            min_y_step,
        );

        let x_overlap_limit = self.item_width + self.item_gap;
        for &top_idx in &pure_top {
            let mut dy_top = offsets[top_idx].1;
            for (j, &(other_dx, other_dy)) in offsets.iter().enumerate() {
                if j != top_idx && other_dx.abs() < x_overlap_limit && other_dy <= 1e-3 {
                    dy_top = dy_top.min(other_dy - min_y_step);
                }
            }
            offsets[top_idx].1 = dy_top;
        }
        for &bot_idx in &pure_bottom {
            let mut dy_bot = offsets[bot_idx].1;
            for (j, &(other_dx, other_dy)) in offsets.iter().enumerate() {
                if j != bot_idx && other_dx.abs() < x_overlap_limit && other_dy >= -1e-3 {
                    dy_bot = dy_bot.max(other_dy + min_y_step);
                }
            }
            offsets[bot_idx].1 = dy_bot;
        }

        offsets
    }

    /// Tight canvas `(width, height)` in logical pixels that fits all `count`
    /// non-overlapping cards plus [`PIE_CANVAS_MARGIN`] on each side, and at
    /// least `center_radius + PIE_CANVAS_MARGIN` around the hub.
    pub fn canvas_size_for(&self, count: usize) -> (f32, f32) {
        let half_w = self.item_width * 0.5;
        let half_h = self.item_height * 0.5;
        let mut max_x = self.center_radius;
        let mut max_y = self.center_radius;
        for (dx, dy) in self.item_offsets(count) {
            max_x = max_x.max(dx.abs() + half_w);
            max_y = max_y.max(dy.abs() + half_h);
        }
        (
            (max_x + PIE_CANVAS_MARGIN) * 2.0,
            (max_y + PIE_CANVAS_MARGIN) * 2.0,
        )
    }

    /// Non-overlapping card centers `(x, y)` in logical pixels within
    /// [`Self::canvas_size_for`]`(count)`.
    pub fn item_centers(&self, count: usize) -> Vec<(f32, f32)> {
        let (cw, ch) = self.canvas_size_for(count);
        let (cx, cy) = (cw * 0.5, ch * 0.5);
        self.item_offsets(count)
            .into_iter()
            .map(|(dx, dy)| (cx + dx, cy + dy))
            .collect()
    }

    /// Center `(x, y)` in logical pixels for pie item `index` out of `count`,
    /// within [`Self::canvas_size_for`]`(count)`.
    pub fn item_center(&self, index: usize, count: usize) -> (f32, f32) {
        self.item_centers(count)
            .get(index)
            .copied()
            .unwrap_or_else(|| self.center())
    }

    /// Position `(x, y)` in logical pixels for the directional indicator dot
    /// on the central hub rim (`radius = (center_radius - 6.0).max(0.0)`)
    /// pointing toward `index` out of `count`, relative to
    /// [`Self::canvas_size_for`]`(count)`.
    pub fn indicator_dot_for(&self, index: usize, count: usize) -> (f32, f32) {
        let (cw, ch) = self.canvas_size_for(count);
        let (cx, cy) = (cw * 0.5, ch * 0.5);
        if count == 0 {
            return (cx, cy);
        }
        let r = (self.center_radius - 6.0).max(0.0);
        let angle = (index as f32) * (TAU / (count as f32));
        (cx + r * angle.sin(), cy - r * angle.cos())
    }

    /// Position `(x, y)` in logical pixels for the directional indicator dot
    /// on the central hub rim relative to [`Self::center`].
    pub fn indicator_dot(&self, index: usize, count: usize) -> (f32, f32) {
        let (cx, cy) = self.center();
        if count == 0 {
            return (cx, cy);
        }
        let r = (self.center_radius - 6.0).max(0.0);
        let angle = (index as f32) * (TAU / (count as f32));
        (cx + r * angle.sin(), cy - r * angle.cos())
    }

    /// Generates an SVG arc path along the centerline of the central hub's
    /// inner border (`center_radius - DEFAULT_HUB_RIM_WIDTH / 2`) centered on
    /// the pointer's exact direction `(dx, dy)` with angular span `360° / count`,
    /// relative to [`Self::canvas_size_for`]`(count)`.
    ///
    /// Returns an empty string when `count == 0` or the pointer is inside the
    /// hub dead-zone (`dx^2 + dy^2 <= center_radius^2`).
    pub fn indicator_arc_svg_for(&self, dx: f32, dy: f32, count: usize) -> String {
        if count == 0 || dx * dx + dy * dy <= self.center_radius * self.center_radius {
            return String::new();
        }
        let (cw, ch) = self.canvas_size_for(count);
        let arc_radius = (self.center_radius - crate::radial::DEFAULT_HUB_RIM_WIDTH * 0.5).max(1.0);
        crate::radial::hub_indicator_arc_svg(cw * 0.5, ch * 0.5, arc_radius, dx, dy, count)
    }
}

/// Performs deterministic single-pass vertical separation on one side (left or
/// right) of the pie menu, expanding outward from the horizontal equator.
fn separate_side(
    offsets: &mut [(f32, f32)],
    upper: &mut [usize],
    lower: &mut [usize],
    equator: &[usize],
    min_y_step: f32,
) {
    upper.sort_by(|&a, &b| offsets[a].1.abs().total_cmp(&offsets[b].1.abs()));
    lower.sort_by(|&a, &b| offsets[a].1.abs().total_cmp(&offsets[b].1.abs()));

    // When no item sits on the equator, ensure the innermost upper and lower
    // items themselves are separated by at least `min_y_step`.
    if equator.is_empty() {
        if let (Some(&u0), Some(&l0)) = (upper.first(), lower.first()) {
            let gap = offsets[l0].1 - offsets[u0].1;
            if gap < min_y_step {
                let mid = (offsets[u0].1 + offsets[l0].1) * 0.5;
                offsets[u0].1 = mid - min_y_step * 0.5;
                offsets[l0].1 = mid + min_y_step * 0.5;
            }
        }
    }

    let mut prev_upper_y = equator.first().map(|&idx| offsets[idx].1);
    for &idx in upper.iter() {
        if let Some(prev_y) = prev_upper_y {
            offsets[idx].1 = offsets[idx].1.min(prev_y - min_y_step);
        }
        prev_upper_y = Some(offsets[idx].1);
    }

    let mut prev_lower_y = equator.first().map(|&idx| offsets[idx].1);
    for &idx in lower.iter() {
        if let Some(prev_y) = prev_lower_y {
            offsets[idx].1 = offsets[idx].1.max(prev_y + min_y_step);
        }
        prev_lower_y = Some(offsets[idx].1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn new_computes_canvas_dimensions_and_default_gap() {
        let geom = PieGeometry::new(28.0, 84.0, 128.0, 34.0);
        assert_eq!(geom, PieGeometry::default());
        assert_eq!(geom.item_gap, DEFAULT_PIE_ITEM_GAP);
        assert_eq!(geom.canvas_width, (84.0 + 128.0 + PIE_CANVAS_MARGIN) * 2.0);
        assert_eq!(geom.canvas_height, (84.0 + 34.0 + PIE_CANVAS_MARGIN) * 2.0);
        assert_eq!(geom.center(), (228.0, 134.0));
        assert_eq!(geom.with_gap(12.0).item_gap, 12.0);
    }

    #[test]
    fn sector_at_respects_dead_zone_and_clockwise_order() {
        let geom = PieGeometry::default();
        assert_eq!(geom.sector_at(0.0, -100.0, 0), None);
        assert_eq!(geom.sector_at(0.0, 0.0, 4), None);
        assert_eq!(geom.sector_at(0.0, -28.0, 4), None);
        assert_eq!(geom.sector_at(0.0, -29.0, 4), Some(0));

        assert_eq!(geom.sector_at(0.0, -100.0, 4), Some(0));
        assert_eq!(geom.sector_at(100.0, 0.0, 4), Some(1));
        assert_eq!(geom.sector_at(0.0, 100.0, 4), Some(2));
        assert_eq!(geom.sector_at(-100.0, 0.0, 4), Some(3));
    }

    #[test]
    fn item_center_places_cards_clockwise_from_top() {
        let geom = PieGeometry::default();
        assert_eq!(geom.item_center(0, 0), geom.center());

        let (cw, ch) = geom.canvas_size_for(4);
        let (cx, cy) = (cw * 0.5, ch * 0.5);
        let approx = |a: (f32, f32), b: (f32, f32)| {
            assert!(
                (a.0 - b.0).abs() < 1e-3 && (a.1 - b.1).abs() < 1e-3,
                "{a:?} != {b:?}"
            );
        };
        let half_w = geom.item_width * 0.5;
        let half_h = geom.item_height * 0.5;
        approx(
            geom.item_center(0, 4),
            (cx, cy - geom.orbit_radius - half_h),
        );
        approx(
            geom.item_center(1, 4),
            (cx + geom.orbit_radius + half_w, cy),
        );
        approx(
            geom.item_center(2, 4),
            (cx, cy + geom.orbit_radius + half_h),
        );
        approx(
            geom.item_center(3, 4),
            (cx - geom.orbit_radius - half_w, cy),
        );

        // Diagonal right-side item (45 deg) anchors its left edge on the orbit circle.
        let (cw8, _) = geom.canvas_size_for(8);
        let cx8 = cw8 * 0.5;
        let (ne_x, _) = geom.item_center(1, 8);
        let expected_left = cx8 + geom.orbit_radius * (TAU / 8.0).sin();
        assert!(((ne_x - half_w) - expected_left).abs() < 1e-3);
    }

    #[test]
    fn indicator_dot_for_sits_on_hub_rim_toward_sector() {
        let geom = PieGeometry::default();
        let (cw, ch) = geom.canvas_size_for(4);
        let (cx, cy) = (cw * 0.5, ch * 0.5);
        let r = geom.center_radius - 6.0;

        let approx = |a: (f32, f32), b: (f32, f32)| {
            assert!(
                (a.0 - b.0).abs() < 1e-3 && (a.1 - b.1).abs() < 1e-3,
                "{a:?} != {b:?}"
            );
        };
        approx(geom.indicator_dot_for(0, 4), (cx, cy - r));
        approx(geom.indicator_dot_for(1, 4), (cx + r, cy));
        approx(geom.indicator_dot_for(2, 4), (cx, cy + r));
        approx(geom.indicator_dot_for(3, 4), (cx - r, cy));
    }

    #[test]
    fn item_centers_never_overlap_even_at_tight_orbit() {
        let geom = PieGeometry::new(28.0, 40.0, 128.0, 34.0).with_gap(8.0);
        let min_x = geom.item_width + geom.item_gap - 1e-3;
        let min_y = geom.item_height + geom.item_gap - 1e-3;

        for count in [4, 6, 8, 10] {
            let centers = geom.item_centers(count);
            assert_eq!(centers.len(), count);
            let (cw, ch) = geom.canvas_size_for(count);
            let half_w = geom.item_width * 0.5;
            let half_h = geom.item_height * 0.5;

            for &(x, y) in &centers {
                assert!(x - half_w >= PIE_CANVAS_MARGIN - 1e-3);
                assert!(x + half_w <= cw - PIE_CANVAS_MARGIN + 1e-3);
                assert!(y - half_h >= PIE_CANVAS_MARGIN - 1e-3);
                assert!(y + half_h <= ch - PIE_CANVAS_MARGIN + 1e-3);
            }

            for i in 0..count {
                for j in (i + 1)..count {
                    let dx = (centers[i].0 - centers[j].0).abs();
                    let dy = (centers[i].1 - centers[j].1).abs();
                    assert!(
                        dx >= min_x || dy >= min_y,
                        "overlap for count={count} between {i} ({:?}) and {j} ({:?}): dx={dx}, dy={dy}",
                        centers[i],
                        centers[j]
                    );
                }
            }
        }
    }
}
