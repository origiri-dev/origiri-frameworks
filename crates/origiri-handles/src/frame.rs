//! A box with handles around something on a canvas.
//!
//! A box is a *frame*: the transform that takes the unit square, (0, 0) its
//! upper left corner, to where the box is. So it can be turned and mirrored.

use std::f32::consts::PI;

use glam::{Affine2, Mat2, Vec2};

use crate::{Cursor, Edge};

const MIDDLE: Vec2 = Vec2::splat(0.5);
/// What a drag turns by when it goes in steps.
const TURN_STEP: f32 = PI / 12.0;

/// Which way the box's axes go: also those of a flat box, which has a side of
/// no length.
fn directions(frame: Affine2) -> Mat2 {
    let (x, y) = (frame.matrix2.x_axis, frame.matrix2.y_axis);
    let across = x.try_normalize();
    let down = y.try_normalize();
    let across = across.unwrap_or(down.map_or(Vec2::X, |down| -down.perp()));
    Mat2::from_cols(across, down.unwrap_or(across.perp()))
}

/// What of the box is taken.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Handle {
    /// The box itself.
    Move,
    Size(Edge),
    Turn,
}

/// Measures on the screen, in pixels.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Measures {
    /// How near to its middle a handle is taken: further with a pen than with a
    /// mouse. Where two are in reach it is the nearer one.
    pub reach: f32,
    /// Across a handle. A box too small to hold them apart has them around it.
    pub size: f32,
    /// How far above the box the handle is that turns it.
    pub turn_distance: f32,
}

/// Where the handles of a box are on the screen.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Layout {
    /// The box the handles are on: that around the thing, or a larger one where
    /// that is too small to hold them apart.
    pub frame: Affine2,
    measures: Measures,
}

impl Layout {
    /// `frame` is on the screen: the view's transform times the box's own.
    pub fn new(frame: Affine2, measures: Measures) -> Self {
        let least = measures.size * 4.0;
        let grown = |axis: Vec2, otherwise: Vec2| {
            let length = axis.length();
            if length >= least {
                axis
            } else {
                axis.try_normalize().unwrap_or(otherwise) * least
            }
        };
        let (x, y) = (frame.matrix2.x_axis, frame.matrix2.y_axis);
        let wide = grown(x, y.perp().try_normalize().map_or(Vec2::X, |v| -v));
        let high = grown(y, wide.perp().normalize());
        let middle = frame.transform_point2(MIDDLE);
        let origin = middle - (wide + high) / 2.0;
        Self {
            frame: Affine2::from_cols(wide, high, origin),
            measures,
        }
    }

    pub fn corners(&self) -> [Vec2; 4] {
        [Vec2::ZERO, Vec2::X, Vec2::ONE, Vec2::Y].map(|at| self.frame.transform_point2(at))
    }

    /// The middle of a handle; of the box for [`Handle::Move`].
    pub fn at(&self, handle: Handle) -> Vec2 {
        match handle {
            Handle::Move => self.frame.transform_point2(MIDDLE),
            Handle::Size(edge) => self.frame.transform_point2(edge.share()),
            Handle::Turn => {
                let up = -self.frame.matrix2.y_axis.normalize();
                self.at(Handle::Size(Edge::Top)) + up * self.measures.turn_distance
            }
        }
    }

    /// What is under a point of the screen.
    pub fn hit(&self, point: Vec2) -> Option<Handle> {
        let share = self.frame.inverse().transform_point2(point);
        // The middle third is there to move it, however small the box is and
        // however far the handles reach.
        if (share - MIDDLE).abs().max_element() < 1.0 / 6.0 {
            return Some(Handle::Move);
        }
        let distance = |handle: Handle| self.at(handle).distance(point);
        let handles = Edge::ALL
            .map(Handle::Size)
            .into_iter()
            .chain([Handle::Turn]);
        let nearest = handles.min_by(|a, b| distance(*a).total_cmp(&distance(*b)));
        if let Some(handle) = nearest.filter(|h| distance(*h) <= self.measures.reach) {
            return Some(handle);
        }
        let inside = share.cmpge(Vec2::ZERO).all() && share.cmple(Vec2::ONE).all();
        inside.then_some(Handle::Move)
    }

    pub fn cursor(&self, handle: Handle) -> Cursor {
        match handle {
            Handle::Move => Cursor::Move,
            Handle::Turn => Cursor::Turn,
            // Across the edge, not to the middle: a flat box has its corners
            // nearly beside each other.
            Handle::Size(edge) => {
                let outward = edge.outward();
                let axis = |axis: Vec2| axis.normalize();
                let (x, y) = (self.frame.matrix2.x_axis, self.frame.matrix2.y_axis);
                Cursor::along(axis(x) * outward.x + axis(y) * outward.y)
            }
        }
    }
}

/// How the user asks a drag to differ.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Modifiers {
    /// Keep the proportions; turn to whole steps; move along one axis.
    pub even: bool,
    /// Size from the middle, which stays where it is.
    pub around: bool,
}

/// What a drag did to the box since it began.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Change {
    /// Along the box's own axes.
    pub scale: Vec2,
    /// In radians, around the middle.
    pub turn: f32,
    /// How far the middle went.
    pub moved: Vec2,
}

impl Change {
    /// What it does to everything in the box, which was at `start`.
    pub fn transform(&self, start: Affine2) -> Affine2 {
        let middle = start.transform_point2(MIDDLE);
        let axes = directions(start);
        let sized = axes * Mat2::from_diagonal(self.scale) * axes.inverse();
        Affine2::from_translation(middle + self.moved)
            * Affine2::from_angle(self.turn)
            * Affine2::from_mat2(sized)
            * Affine2::from_translation(-middle)
    }

    /// The box now.
    pub fn frame(&self, start: Affine2) -> Affine2 {
        self.transform(start) * start
    }
}

/// A drag of a handle, in the coordinates of what is changed.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Drag {
    pub handle: Handle,
    /// The box when it began.
    pub start: Affine2,
    /// Where the pointer was then.
    pub from: Vec2,
    /// The least the box can be made on each of its axes.
    pub least: f32,
}

impl Drag {
    pub fn to(&self, at: Vec2, modifiers: Modifiers) -> Change {
        let mut change = Change {
            scale: Vec2::ONE,
            turn: 0.0,
            moved: Vec2::ZERO,
        };
        match self.handle {
            Handle::Move => {
                let by = at - self.from;
                let along_x = by.x.abs() >= by.y.abs();
                change.moved = match (modifiers.even, along_x) {
                    (false, _) => by,
                    (true, true) => Vec2::new(by.x, 0.0),
                    (true, false) => Vec2::new(0.0, by.y),
                };
            }
            Handle::Turn => {
                let middle = self.start.transform_point2(MIDDLE);
                let (was, now) = (self.from - middle, at - middle);
                if was.length() > 1e-3 && now.length() > 1e-3 {
                    change.turn = was.angle_to(now);
                }
                if modifiers.even {
                    // To where the box is upright, not to steps from where it was.
                    let start = self.start.matrix2.x_axis.to_angle();
                    change.turn = ((start + change.turn) / TURN_STEP).round() * TURN_STEP - start;
                }
            }
            Handle::Size(edge) => {
                let (scale, anchor) = self.size(edge, at, modifiers);
                change.scale = scale;
                // The anchor stays: the middle goes by what lies between.
                let away = (MIDDLE - anchor) * (scale - 1.0);
                change.moved = self.start.transform_vector2(away);
            }
        }
        change
    }

    /// How much larger the box is on each axis, and which of its points stays.
    fn size(&self, edge: Edge, at: Vec2, modifiers: Modifiers) -> (Vec2, Vec2) {
        let anchor = match modifiers.around {
            true => MIDDLE,
            false => Vec2::ONE - edge.share(),
        };
        let axes = self.start.matrix2;
        let size = Vec2::new(axes.x_axis.length(), axes.y_axis.length());
        // From the anchor to the handle, before and now, along the box's axes.
        let from = (edge.share() - anchor) * size;
        if from == Vec2::ZERO {
            return (Vec2::ONE, anchor);
        }
        let to = from + directions(self.start).transpose() * (at - self.from);
        // An axis without a length stays without one, and holds back nothing.
        let least = |size: f32| if size > 0.0 { self.least / size } else { 0.0 };
        let least = Vec2::new(least(size.x), least(size.y));
        let scale = if modifiers.even {
            // The nearest point on the diagonal, so that it does not jump
            // from one axis to the other.
            let even = to.dot(from) / from.length_squared();
            Vec2::splat(even.max(least.max_element()))
        } else {
            let on_axis = |from: f32, to: f32, least: f32| match from == 0.0 {
                true => 1.0,
                false => (to / from).max(least),
            };
            Vec2::new(
                on_axis(from.x, to.x, least.x),
                on_axis(from.y, to.y, least.y),
            )
        };
        (scale, anchor)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MEASURES: Measures = Measures {
        reach: 12.0,
        size: 11.0,
        turn_distance: 26.0,
    };
    const PLAIN: Modifiers = Modifiers {
        even: false,
        around: false,
    };
    const EVEN: Modifiers = Modifiers {
        even: true,
        around: false,
    };
    const AROUND: Modifiers = Modifiers {
        even: false,
        around: true,
    };

    fn upright(x: f32, y: f32, width: f32, height: f32) -> Affine2 {
        Affine2::from_cols(Vec2::X * width, Vec2::Y * height, Vec2::new(x, y))
    }

    /// 200 by 100 around (200, 150), turned.
    fn turned(angle: f32) -> Affine2 {
        Affine2::from_translation(Vec2::new(200.0, 150.0))
            * Affine2::from_angle(angle)
            * upright(-100.0, -50.0, 200.0, 100.0)
    }

    fn drag(handle: Handle, start: Affine2, by: Vec2, modifiers: Modifiers) -> Affine2 {
        let from = Layout::new(start, MEASURES).at(handle);
        let drag = Drag {
            handle,
            start,
            from,
            least: 1.0,
        };
        drag.to(from + by, modifiers).frame(start)
    }

    fn near(a: Vec2, b: Vec2) -> bool {
        a.distance(b) < 0.01
    }

    #[test]
    fn every_handle_is_found_where_it_is_however_the_box_lies() {
        let mirrored = Affine2::from_scale(Vec2::new(-1.0, 1.0)) * turned(0.4);
        for frame in [turned(0.0), turned(0.7), turned(-2.5), mirrored] {
            let layout = Layout::new(frame, MEASURES);
            for handle in Edge::ALL
                .map(Handle::Size)
                .into_iter()
                .chain([Handle::Turn, Handle::Move])
            {
                assert_eq!(layout.hit(layout.at(handle)), Some(handle));
            }
            assert_eq!(
                layout.hit(layout.at(Handle::Move) + Vec2::splat(300.0)),
                None
            );
        }
    }

    #[test]
    fn the_handles_of_a_tiny_box_are_held_apart() {
        for frame in [
            upright(50.0, 50.0, 2.0, 100.0),
            upright(50.0, 50.0, 0.0, 0.0),
        ] {
            let layout = Layout::new(frame, MEASURES);
            let middle = frame.transform_point2(MIDDLE);
            assert!(near(layout.at(Handle::Move), middle));
            assert_eq!(layout.hit(middle), Some(Handle::Move));
            let [a, b, ..] = layout.corners();
            assert!(a.distance(b) >= 44.0 - 0.01);
            for edge in Edge::ALL {
                assert_eq!(
                    layout.hit(layout.at(Handle::Size(edge))),
                    Some(Handle::Size(edge))
                );
            }
        }
    }

    #[test]
    fn a_pen_reaches_further_and_the_box_stays_as_it_is() {
        let pen = Measures {
            reach: 16.0,
            ..MEASURES
        };
        for frame in [turned(0.3), upright(50.0, 50.0, 4.0, 4.0)] {
            let (mouse, pen) = (Layout::new(frame, MEASURES), Layout::new(frame, pen));
            assert_eq!(mouse.corners(), pen.corners());
            let corner = Handle::Size(Edge::TopLeft);
            let out = (mouse.at(corner) - mouse.at(Handle::Move)).normalize() * 14.0;
            assert_eq!(mouse.hit(mouse.at(corner) + out), None);
            assert_eq!(pen.hit(pen.at(corner) + out), Some(corner));
            assert_eq!(pen.hit(pen.at(Handle::Move)), Some(Handle::Move));
        }
    }

    #[test]
    fn the_pointer_shows_which_way_an_edge_goes_on_the_screen() {
        let cursor =
            |angle: f32, edge| Layout::new(turned(angle), MEASURES).cursor(Handle::Size(edge));
        assert_eq!(cursor(0.0, Edge::Right), Cursor::Horizontal);
        assert_eq!(cursor(0.0, Edge::Top), Cursor::Vertical);
        assert_eq!(cursor(0.0, Edge::TopLeft), Cursor::Falling);
        assert_eq!(cursor(0.0, Edge::TopRight), Cursor::Rising);
        assert_eq!(cursor(PI / 2.0, Edge::Right), Cursor::Vertical);
        assert_eq!(cursor(PI / 4.0, Edge::Right), Cursor::Falling);
        assert_eq!(cursor(PI / 2.0, Edge::TopLeft), Cursor::Rising);
    }

    #[test]
    fn sizing_keeps_the_opposite_side_where_it_is() {
        for angle in [0.0, 0.6, 3.0] {
            let start = turned(angle);
            let out = Vec2::from_angle(angle).rotate(Vec2::new(40.0, 25.0));
            let made = drag(Handle::Size(Edge::BottomRight), start, out, PLAIN);
            assert!(near(
                made.transform_point2(Vec2::ZERO),
                start.transform_point2(Vec2::ZERO)
            ));
            assert!(near(
                made.transform_point2(Vec2::ONE),
                start.transform_point2(Vec2::ONE) + out
            ));
            // An edge goes along one axis only.
            let made = drag(Handle::Size(Edge::Left), start, -out, PLAIN);
            for corner in [Vec2::X, Vec2::ONE] {
                assert!(near(
                    made.transform_point2(corner),
                    start.transform_point2(corner)
                ));
            }
            assert!((made.matrix2.x_axis.length() - 240.0).abs() < 0.01);
            assert!((made.matrix2.y_axis.length() - 100.0).abs() < 0.01);
        }
    }

    #[test]
    fn around_the_middle_both_sides_go() {
        let start = turned(0.0);
        let made = drag(
            Handle::Size(Edge::Right),
            start,
            Vec2::new(10.0, 0.0),
            AROUND,
        );
        assert!(near(made.transform_point2(MIDDLE), Vec2::new(200.0, 150.0)));
        assert!((made.matrix2.x_axis.x - 220.0).abs() < 0.01);
    }

    #[test]
    fn evenly_sized_it_keeps_its_proportions_without_jumping() {
        let start = turned(0.0);
        let mut last = 0.0;
        for step in -10..20 {
            let by = Vec2::new(step as f32 * 5.0, step as f32 * 1.0);
            let made = drag(Handle::Size(Edge::BottomRight), start, by, EVEN);
            let (wide, high) = (made.matrix2.x_axis.length(), made.matrix2.y_axis.length());
            assert!((wide / high - 2.0).abs() < 1e-3);
            assert!(wide > last && (last == 0.0 || wide - last < 10.0));
            last = wide;
        }
        let made = drag(
            Handle::Size(Edge::Right),
            start,
            Vec2::new(100.0, 0.0),
            EVEN,
        );
        assert!((made.matrix2.y_axis.length() - 150.0).abs() < 0.01);
    }

    #[test]
    fn a_flat_box_is_sized_along_its_length() {
        // A line: 200 long, without a height.
        let start = Affine2::from_angle(0.4) * upright(20.0, 30.0, 200.0, 0.0);
        let along = Vec2::from_angle(0.4);
        for (edge, modifiers) in [
            (Edge::Right, PLAIN),
            (Edge::BottomRight, PLAIN),
            (Edge::Right, EVEN),
        ] {
            let from = start.transform_point2(edge.share());
            let drag = Drag {
                handle: Handle::Size(edge),
                start,
                from,
                least: 1.0,
            };
            let change = drag.to(from + along * 50.0, modifiers);
            let end = change
                .transform(start)
                .transform_point2(start.transform_point2(Vec2::X));
            assert!(
                near(end, start.transform_point2(Vec2::X) + along * 50.0),
                "{edge:?} {end}"
            );
            assert!(near(change.frame(start).translation, start.translation));
        }
    }

    #[test]
    fn it_does_not_vanish_or_turn_inside_out() {
        for edge in Edge::ALL {
            for modifiers in [PLAIN, EVEN, AROUND] {
                let by = -edge.outward() * 5000.0;
                let made = drag(Handle::Size(edge), turned(0.0), by, modifiers);
                assert!(
                    made.matrix2.x_axis.x > 0.99 && made.matrix2.y_axis.y > 0.99,
                    "{edge:?}"
                );
            }
        }
    }

    #[test]
    fn it_turns_around_its_middle_and_in_steps_to_upright() {
        let start = turned(0.1);
        let middle = start.transform_point2(MIDDLE);
        let drag = |to: Vec2, modifiers| {
            let from = middle + Vec2::new(0.0, -80.0);
            let drag = Drag {
                handle: Handle::Turn,
                start,
                from,
                least: 1.0,
            };
            drag.to(to, modifiers).frame(start)
        };
        let made = drag(middle + Vec2::new(80.0, 0.0), PLAIN);
        assert!(near(made.transform_point2(MIDDLE), middle));
        assert!((made.matrix2.x_axis.to_angle() - 0.1 - PI / 2.0).abs() < 1e-3);
        let made = drag(middle + Vec2::new(2.0, -80.0), EVEN);
        assert!((made.matrix2.x_axis.to_angle() % TURN_STEP).abs() < 1e-3);
    }

    #[test]
    fn it_moves_and_evenly_along_one_axis() {
        let start = turned(0.5);
        let by = Vec2::new(30.0, -4.0);
        let made = drag(Handle::Move, start, by, PLAIN);
        assert!(near(made.translation, start.translation + by));
        let made = drag(Handle::Move, start, by, EVEN);
        assert!(near(
            made.translation,
            start.translation + Vec2::new(30.0, 0.0)
        ));
    }

    #[test]
    fn a_change_does_the_same_to_what_is_in_the_box() {
        let start = turned(0.8);
        let layout = Layout::new(start, MEASURES);
        let from = layout.at(Handle::Size(Edge::TopLeft));
        let drag = Drag {
            handle: Handle::Size(Edge::TopLeft),
            start,
            from,
            least: 1.0,
        };
        let change = drag.to(from + Vec2::new(-20.0, 13.0), PLAIN);
        let thing = start.transform_point2(Vec2::new(0.3, 0.9));
        let there = change.frame(start).transform_point2(Vec2::new(0.3, 0.9));
        assert!(near(change.transform(start).transform_point2(thing), there));
    }
}
