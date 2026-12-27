//! The upright rectangle of a window or a pinned picture, taken by its border.

use glam::Vec2;

use crate::Edge;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rect {
    pub min: Vec2,
    pub max: Vec2,
}

impl Rect {
    pub fn new(x: f32, y: f32, width: f32, height: f32) -> Self {
        let min = Vec2::new(x, y);
        Self {
            min,
            max: min + Vec2::new(width, height),
        }
    }

    pub fn size(self) -> Vec2 {
        self.max - self.min
    }
}

/// How large a rectangle can be made. Where they contradict each other, the
/// least size wins.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Limits {
    pub least: Vec2,
    pub most: Vec2,
    /// Its width by its height, if that stays.
    pub ratio: Option<f32>,
    /// What it does not leave.
    pub area: Option<Rect>,
}

/// The edge or corner at a point of a window of `size`, if it is on the border.
/// Along `corner` pixels from a corner both edges are taken.
pub fn edge_at(at: Vec2, size: Vec2, border: f32, corner: f32) -> Option<Edge> {
    if at.cmplt(Vec2::ZERO).any() || at.cmpgt(size).any() || size.min_element() <= 0.0 {
        return None;
    }
    // Something is left between them in a small one.
    let border = border.min(size.min_element() / 4.0);
    let corner = Vec2::splat(corner.max(border)).min(size / 3.0);
    let far = size - at;
    if at.min(far).min_element() > border {
        return None;
    }
    let side = |near: bool, far: bool| i32::from(far) - i32::from(near);
    let (left, right) = (at.x <= corner.x, far.x <= corner.x);
    let (top, bottom) = (at.y <= corner.y, far.y <= corner.y);
    let edge = match (side(left, right), side(top, bottom)) {
        (-1, -1) => Edge::TopLeft,
        (1, -1) => Edge::TopRight,
        (-1, 1) => Edge::BottomLeft,
        (1, 1) => Edge::BottomRight,
        _ if at.y <= border => Edge::Top,
        _ if far.y <= border => Edge::Bottom,
        _ if at.x <= border => Edge::Left,
        _ => Edge::Right,
    };
    Some(edge)
}

/// `start` with `edge` dragged by `by`: the opposite side stays where it is.
pub fn resize(start: Rect, edge: Edge, by: Vec2, limits: &Limits) -> Rect {
    let outward = edge.outward();
    let was = start.size();
    // What it has room for on the sides that move. With a ratio an edge moves
    // the lower or right one of the others too.
    let moves = |outward: f32| {
        if outward == 0.0 && limits.ratio.is_some() {
            1.0
        } else {
            outward
        }
    };
    let side = Vec2::new(moves(outward.x), moves(outward.y));
    let most = limits.area.map_or(limits.most, |area| {
        let room = |side: f32, before: f32, after: f32| match side {
            s if s < 0.0 => before,
            s if s > 0.0 => after,
            _ => f32::INFINITY,
        };
        let (before, after) = (start.max - area.min, area.max - start.min);
        let room = Vec2::new(
            room(side.x, before.x, after.x),
            room(side.y, before.y, after.y),
        );
        limits.most.min(room)
    });
    let wanted = was + by * outward;
    let size = match limits.ratio {
        None => {
            let on_axis = |outward: f32, was: f32, wanted: f32, least: f32, most: f32| match outward
            {
                0.0 => was,
                _ => wanted.min(most).max(least),
            };
            Vec2::new(
                on_axis(outward.x, was.x, wanted.x, limits.least.x, most.x),
                on_axis(outward.y, was.y, wanted.y, limits.least.y, most.y),
            )
        }
        Some(ratio) => {
            let ratio = ratio.max(1e-3);
            // The point nearest to the pointer on the diagonal; an edge says
            // it alone.
            let width = match (outward.x != 0.0, outward.y != 0.0) {
                (true, false) => wanted.x,
                (false, _) => wanted.y * ratio,
                (true, true) => (wanted.x * ratio + wanted.y) * ratio / (ratio * ratio + 1.0),
            };
            let least = limits.least.x.max(limits.least.y * ratio);
            let most = most.x.min(most.y * ratio);
            let width = width.min(most).max(least);
            Vec2::new(width, width / ratio)
        }
    };
    let min = Vec2::new(
        if side.x < 0.0 {
            start.max.x - size.x
        } else {
            start.min.x
        },
        if side.y < 0.0 {
            start.max.y - size.y
        } else {
            start.min.y
        },
    );
    Rect {
        min,
        max: min + size,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FREE: Limits = Limits {
        least: Vec2::splat(64.0),
        most: Vec2::splat(4000.0),
        ratio: None,
        area: None,
    };

    fn start() -> Rect {
        Rect::new(100.0, 100.0, 200.0, 100.0)
    }

    #[test]
    fn the_border_is_taken_and_the_inside_is_not() {
        let at = |x: f32, y: f32| edge_at(Vec2::new(x, y), Vec2::new(200.0, 100.0), 6.0, 16.0);
        assert_eq!(at(1.0, 1.0), Some(Edge::TopLeft));
        assert_eq!(at(12.0, 1.0), Some(Edge::TopLeft));
        assert_eq!(at(100.0, 1.0), Some(Edge::Top));
        assert_eq!(at(199.0, 50.0), Some(Edge::Right));
        assert_eq!(at(199.0, 90.0), Some(Edge::BottomRight));
        assert_eq!(at(1.0, 99.0), Some(Edge::BottomLeft));
        assert_eq!(at(100.0, 99.0), Some(Edge::Bottom));
        assert_eq!(at(3.0, 50.0), Some(Edge::Left));
        assert_eq!(at(12.0, 12.0), None);
        assert_eq!(at(-1.0, 50.0), None);
        assert_eq!(
            edge_at(Vec2::splat(6.0), Vec2::splat(12.0), 6.0, 16.0),
            None
        );
    }

    #[test]
    fn the_opposite_side_stays_even_at_the_least_size() {
        for edge in Edge::ALL {
            for by in [
                Vec2::new(30.0, 20.0),
                Vec2::splat(-900.0),
                Vec2::splat(900.0),
            ] {
                for ratio in [None, Some(2.0)] {
                    let made = resize(start(), edge, by, &Limits { ratio, ..FREE });
                    let out = edge.outward();
                    if out.x != 0.0 {
                        let stays = |r: Rect| if out.x < 0.0 { r.max.x } else { r.min.x };
                        assert!((stays(made) - stays(start())).abs() < 0.01, "{edge:?} {by}");
                    }
                    if out.y != 0.0 {
                        let stays = |r: Rect| if out.y < 0.0 { r.max.y } else { r.min.y };
                        assert!((stays(made) - stays(start())).abs() < 0.01, "{edge:?} {by}");
                    }
                    assert!(made.size().cmpge(Vec2::splat(63.99)).all(), "{edge:?} {by}");
                    if ratio.is_some() {
                        assert!((made.size().x / made.size().y - 2.0).abs() < 1e-3);
                    }
                }
            }
        }
    }

    #[test]
    fn it_stays_in_its_area() {
        let area = Some(Rect::new(0.0, 0.0, 400.0, 300.0));
        for ratio in [None, Some(2.0)] {
            for edge in Edge::ALL {
                let by = edge.outward() * 900.0;
                let made = resize(
                    start(),
                    edge,
                    by,
                    &Limits {
                        area,
                        ratio,
                        ..FREE
                    },
                );
                assert!(
                    made.min.cmpge(Vec2::splat(-0.01)).all(),
                    "{edge:?} {made:?}"
                );
                assert!(
                    made.max.cmple(Vec2::new(400.01, 300.01)).all(),
                    "{edge:?} {made:?}"
                );
            }
        }
    }
}
