//! A live two-point drag gesture: content-space `start` (fixed for the
//! gesture's duration) and `current` (updated on every `on_drag` call).
//! Shared shape for two otherwise-unrelated interactions -- box-select's
//! rubber-band rectangle and the Blender-style cut-line -- since both are
//! "the user is dragging out a line/box from a fixed origin, and the paint
//! item needs to read back where it currently is" with no other state.
//! Each store (`node_graph_store`/`board_store`) keeps its own `Option<
//! DragGesture>` for each of the two purposes; this type only holds the
//! two points, not *which* gesture is active (the owning `DragMode` in
//! `cxxqt_object.rs` already knows that).

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DragGesture {
    pub start: [f32; 2],
    pub current: [f32; 2],
}

impl DragGesture {
    /// Starts a new gesture with both `start` and `current` at `at`.
    pub fn new(at: [f32; 2]) -> Self {
        Self {
            start: at,
            current: at,
        }
    }

    /// Moves `current` by `delta` (incremental, content-space px) and
    /// returns the segment travelled by this call (`(old_current,
    /// new_current)`) -- what a cut-line gesture needs to test against
    /// connection curves for this frame only, not the whole gesture so far.
    pub fn advance(&mut self, delta: [f32; 2]) -> ([f32; 2], [f32; 2]) {
        let old_current = self.current;
        self.current[0] += delta[0];
        self.current[1] += delta[1];
        (old_current, self.current)
    }

    /// `start`/`current` normalized into `(min, max)` corners, for
    /// box-select's rectangle-intersection query and for drawing the
    /// selection rectangle regardless of which direction it was dragged.
    pub fn rect(&self) -> ([f32; 2], [f32; 2]) {
        (
            [
                self.start[0].min(self.current[0]),
                self.start[1].min(self.current[1]),
            ],
            [
                self.start[0].max(self.current[0]),
                self.start[1].max(self.current[1]),
            ],
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_new_gesture_starts_and_ends_at_the_same_point() {
        let g = DragGesture::new([3.0, 4.0]);
        assert_eq!((g.start, g.current), ([3.0, 4.0], [3.0, 4.0]));
    }

    #[test]
    fn advance_returns_only_the_segment_travelled_this_call() {
        let mut g = DragGesture::new([0.0, 0.0]);
        assert_eq!(g.advance([10.0, 0.0]), ([0.0, 0.0], [10.0, 0.0]));
        assert_eq!(g.advance([0.0, 5.0]), ([10.0, 0.0], [10.0, 5.0]));
        assert_eq!(g.current, [10.0, 5.0]);
        assert_eq!(g.start, [0.0, 0.0]);
    }

    #[test]
    fn rect_is_normalized_whichever_way_it_was_dragged() {
        let mut g = DragGesture::new([10.0, 10.0]);
        g.advance([-4.0, -6.0]);
        assert_eq!(g.rect(), ([6.0, 4.0], [10.0, 10.0]));
    }
}
