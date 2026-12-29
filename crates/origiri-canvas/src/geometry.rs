//! Small, purely-numeric helpers shared by every pan/zoom canvas view's
//! domain store (`node_graph_store.rs`, `board_store.rs`): the screen<->
//! content coordinate transform and the cubic-bezier point evaluator used
//! for both drawing and hit-testing connection curves. Deliberately
//! contains no domain concepts (nodes/sockets, cards/connectors) -- each
//! crate's own store module still owns *which* points to feed in (e.g. a
//! connection's control points), only the underlying math is shared here.

/// Inverse of `screen = pan + zoom * content`: converts a screen-space
/// point (a view's own Rectangle-local pixels, pan/zoom not yet applied)
/// into the content space domain positions (`Node::x`/`y`, `Card::x`/`y`)
/// live in.
pub fn screen_to_content(screen: [f64; 2], zoom: f64, pan: [f64; 2]) -> [f32; 2] {
    [
        ((screen[0] - pan[0]) / zoom) as f32,
        ((screen[1] - pan[1]) / zoom) as f32,
    ]
}

/// A point (`t` in 0..1) along the cubic bezier curve defined by control
/// points `p0..p3`. Callers derive `p1`/`p2` themselves (e.g. a horizontal
/// or vertical handle offset from `p0`/`p3`) since that derivation is where
/// node-graph's and board's curves actually differ -- this function is only
/// the shared Bernstein-polynomial evaluation both crates' paint items
/// (`node_graph_paint_item.cpp`/`board_paint_item.cpp`) and hit-testing
/// (`hit_test_connection`) need to agree on.
pub fn cubic_bezier_point(
    p0: [f32; 2],
    p1: [f32; 2],
    p2: [f32; 2],
    p3: [f32; 2],
    t: f32,
) -> [f32; 2] {
    let mt = 1.0 - t;
    let x = mt * mt * mt * p0[0]
        + 3.0 * mt * mt * t * p1[0]
        + 3.0 * mt * t * t * p2[0]
        + t * t * t * p3[0];
    let y = mt * mt * mt * p0[1]
        + 3.0 * mt * mt * t * p1[1]
        + 3.0 * mt * t * t * p2[1]
        + t * t * t * p3[1];
    [x, y]
}

/// Whether two 2D line segments (`a1`-`a2` and `b1`-`b2`) intersect,
/// including touching at an endpoint. Used by the Blender-style "cut
/// links" gesture (`node_graph_store`/`board_store`'s `advance_cut_line`)
/// to test the freshly-dragged segment of the cut line against a
/// connection curve's sampled polyline segments.
///
/// Standard orientation-based segment intersection test: two segments
/// intersect iff each one's endpoints straddle the other segment's line
/// (the general case), or -- for the degenerate collinear case -- one
/// segment's bounding box contains an endpoint of the other.
pub fn segments_intersect(a1: [f32; 2], a2: [f32; 2], b1: [f32; 2], b2: [f32; 2]) -> bool {
    fn orientation(p: [f32; 2], q: [f32; 2], r: [f32; 2]) -> f32 {
        (q[0] - p[0]) * (r[1] - p[1]) - (q[1] - p[1]) * (r[0] - p[0])
    }

    fn on_segment(p: [f32; 2], q: [f32; 2], r: [f32; 2]) -> bool {
        r[0] >= p[0].min(q[0])
            && r[0] <= p[0].max(q[0])
            && r[1] >= p[1].min(q[1])
            && r[1] <= p[1].max(q[1])
    }

    let o1 = orientation(a1, a2, b1);
    let o2 = orientation(a1, a2, b2);
    let o3 = orientation(b1, b2, a1);
    let o4 = orientation(b1, b2, a2);

    if (o1 > 0.0) != (o2 > 0.0) && (o3 > 0.0) != (o4 > 0.0) {
        return true;
    }

    (o1 == 0.0 && on_segment(a1, a2, b1))
        || (o2 == 0.0 && on_segment(a1, a2, b2))
        || (o3 == 0.0 && on_segment(b1, b2, a1))
        || (o4 == 0.0 && on_segment(b1, b2, a2))
}

/// Whether axis-aligned rects `(a_min, a_max)` and `(b_min, b_max)`
/// overlap (touching at an edge counts). Used by box-select
/// (`finalize_selection_box`) to test the selection rectangle against
/// each node's/card's bounding box.
pub fn rect_intersects(a_min: [f32; 2], a_max: [f32; 2], b_min: [f32; 2], b_max: [f32; 2]) -> bool {
    a_min[0] <= b_max[0] && a_max[0] >= b_min[0] && a_min[1] <= b_max[1] && a_max[1] >= b_min[1]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn screen_to_content_inverts_pan_and_zoom() {
        // screen = pan + zoom * content  =>  content = (screen - pan) / zoom
        assert_eq!(
            screen_to_content([120.0, 70.0], 2.0, [20.0, 10.0]),
            [50.0, 30.0]
        );
        assert_eq!(screen_to_content([5.0, 5.0], 1.0, [0.0, 0.0]), [5.0, 5.0]);
    }

    #[test]
    fn bezier_hits_its_endpoints_and_midpoint() {
        let (p0, p1, p2, p3) = ([0.0, 0.0], [0.0, 10.0], [10.0, 10.0], [10.0, 0.0]);
        assert_eq!(cubic_bezier_point(p0, p1, p2, p3, 0.0), p0);
        assert_eq!(cubic_bezier_point(p0, p1, p2, p3, 1.0), p3);
        let mid = cubic_bezier_point(p0, p1, p2, p3, 0.5);
        assert!(
            (mid[0] - 5.0).abs() < 1e-5 && (mid[1] - 7.5).abs() < 1e-5,
            "{mid:?}"
        );
    }

    #[test]
    fn crossing_segments_intersect_and_parallel_ones_do_not() {
        assert!(segments_intersect(
            [0.0, 0.0],
            [10.0, 10.0],
            [0.0, 10.0],
            [10.0, 0.0]
        ));
        assert!(!segments_intersect(
            [0.0, 0.0],
            [10.0, 0.0],
            [0.0, 1.0],
            [10.0, 1.0]
        ));
        assert!(!segments_intersect(
            [0.0, 0.0],
            [1.0, 1.0],
            [5.0, 5.0],
            [6.0, 7.0]
        ));
    }

    #[test]
    fn touching_endpoints_and_collinear_overlap_count_as_intersecting() {
        assert!(segments_intersect(
            [0.0, 0.0],
            [5.0, 5.0],
            [5.0, 5.0],
            [9.0, 1.0]
        ));
        assert!(segments_intersect(
            [0.0, 0.0],
            [10.0, 0.0],
            [5.0, 0.0],
            [15.0, 0.0]
        ));
        assert!(!segments_intersect(
            [0.0, 0.0],
            [4.0, 0.0],
            [5.0, 0.0],
            [9.0, 0.0]
        ));
    }

    #[test]
    fn rects_overlap_when_they_share_area_or_an_edge() {
        assert!(rect_intersects(
            [0.0, 0.0],
            [10.0, 10.0],
            [5.0, 5.0],
            [15.0, 15.0]
        ));
        assert!(rect_intersects(
            [0.0, 0.0],
            [10.0, 10.0],
            [10.0, 0.0],
            [20.0, 10.0]
        ));
        assert!(!rect_intersects(
            [0.0, 0.0],
            [10.0, 10.0],
            [11.0, 0.0],
            [20.0, 10.0]
        ));
    }
}
