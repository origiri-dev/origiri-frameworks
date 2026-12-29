//! Uniform-grid spatial index for fast viewport culling and hit-testing over thousands of items.

use std::collections::HashMap;

const CELL_SIZE: f32 = 256.0;

/// World-space bounding box for items indexed in [`SpatialGrid`].
pub trait Bounded {
    fn bounds(&self) -> Rect;
}

/// Axis-aligned rectangle in world coordinates.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Rect {
    pub const fn new(x: f32, y: f32, w: f32, h: f32) -> Self {
        Self { x, y, w, h }
    }

    pub fn from_points(a: [f32; 2], b: [f32; 2]) -> Self {
        let min_x = a[0].min(b[0]);
        let min_y = a[1].min(b[1]);
        let max_x = a[0].max(b[0]);
        let max_y = a[1].max(b[1]);
        Self::new(min_x, min_y, max_x - min_x, max_y - min_y)
    }

    pub fn expand(self, margin: f32) -> Self {
        Self::new(
            self.x - margin,
            self.y - margin,
            self.w + margin * 2.0,
            self.h + margin * 2.0,
        )
    }

    pub fn contains(self, pt: [f32; 2]) -> bool {
        pt[0] >= self.x && pt[0] <= self.x + self.w && pt[1] >= self.y && pt[1] <= self.y + self.h
    }

    pub fn intersects(self, other: Self) -> bool {
        self.x < other.x + other.w
            && self.x + self.w > other.x
            && self.y < other.y + other.h
            && self.y + self.h > other.y
    }
}

impl Bounded for Rect {
    fn bounds(&self) -> Rect {
        *self
    }
}

/// Uniform-grid spatial index storing indices into an item slice.
#[derive(Debug, Default)]
pub struct SpatialGrid {
    cells: HashMap<(i32, i32), Vec<usize>>,
}

impl SpatialGrid {
    pub fn new() -> Self {
        Self::default()
    }

    /// Rebuilds the spatial grid from `items`, expanding each item's bounds by `padding`.
    pub fn rebuild<T: Bounded>(&mut self, items: &[T], padding: f32) {
        self.cells.clear();
        for (idx, item) in items.iter().enumerate() {
            let rect = item.bounds().expand(padding);
            let (min_cx, min_cy, max_cx, max_cy) = cell_range(rect);
            for cy in min_cy..=max_cy {
                for cx in min_cx..=max_cx {
                    self.cells.entry((cx, cy)).or_default().push(idx);
                }
            }
        }
    }

    /// Returns unique item indices (in ascending order) whose bounds intersect `rect`.
    pub fn query_rect<T: Bounded>(&self, rect: Rect, items: &[T]) -> Vec<usize> {
        let mut seen = vec![false; items.len()];
        let mut out = Vec::new();
        let (min_cx, min_cy, max_cx, max_cy) = cell_range(rect);
        for cy in min_cy..=max_cy {
            for cx in min_cx..=max_cx {
                if let Some(bucket) = self.cells.get(&(cx, cy)) {
                    for &idx in bucket {
                        if !seen[idx] {
                            seen[idx] = true;
                            if items[idx].bounds().intersects(rect) {
                                out.push(idx);
                            }
                        }
                    }
                }
            }
        }
        out.sort_unstable();
        out
    }

    /// Returns unique item indices (in ascending order) whose bounds + `margin` contain `pt`.
    pub fn query_point<T: Bounded>(&self, pt: [f32; 2], margin: f32, items: &[T]) -> Vec<usize> {
        let query = Rect::new(pt[0] - margin, pt[1] - margin, margin * 2.0, margin * 2.0);
        let mut seen = vec![false; items.len()];
        let mut out = Vec::new();
        let (min_cx, min_cy, max_cx, max_cy) = cell_range(query);
        for cy in min_cy..=max_cy {
            for cx in min_cx..=max_cx {
                if let Some(bucket) = self.cells.get(&(cx, cy)) {
                    for &idx in bucket {
                        if !seen[idx] {
                            seen[idx] = true;
                            if items[idx].bounds().expand(margin).contains(pt) {
                                out.push(idx);
                            }
                        }
                    }
                }
            }
        }
        out.sort_unstable();
        out
    }
}

fn cell_range(rect: Rect) -> (i32, i32, i32, i32) {
    let min_cx = (rect.x / CELL_SIZE).floor() as i32;
    let min_cy = (rect.y / CELL_SIZE).floor() as i32;
    let max_cx = ((rect.x + rect.w) / CELL_SIZE).floor() as i32;
    let max_cy = ((rect.y + rect.h) / CELL_SIZE).floor() as i32;
    (min_cx, min_cy, max_cx, max_cy)
}
