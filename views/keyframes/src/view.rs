//! What is on screen, as plain values for the application to copy into the
//! Slint view's own types. Positions are logical pixels in the lanes.

use std::fmt::Write as _;

use origiri_timeline::{RangeBar, Tick};

use crate::editor::{KeyframeEditor, Mode, Row, all_tracks};
use crate::key::{Handle, Interpolation, Key, SAME_TIME, Track, TrackKind, fit_handle};

/// Keys this far outside the lanes are still drawn (half of one is visible).
const OVERHANG: f64 = 12.0;

/// A key is drawn as how it goes on: it stays, runs straight or curves.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeyShape {
    Hold,
    Linear,
    Bezier,
    Event,
    /// Several tracks' keys at one time, on a row that sums them up.
    Summary,
}

#[derive(Debug, Clone, PartialEq)]
pub struct RowView {
    /// Among all rows: what `click_row` and `toggle_row` take.
    pub index: usize,
    pub y: f64,
    pub label: String,
    pub depth: usize,
    pub folds: bool,
    pub folded: bool,
    pub selected: bool,
    /// The track's color; `None` for a row that sums up several.
    pub color: Option<usize>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct KeyView {
    pub x: f64,
    pub y: f64,
    pub shape: KeyShape,
    pub color: Option<usize>,
    pub selected: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct CurveView {
    /// An SVG path in lane pixels.
    pub path: String,
    pub color: usize,
}

#[derive(Debug, Clone, PartialEq)]
pub struct HandleView {
    pub x: f64,
    pub y: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ValueTick {
    pub y: f64,
    pub label: String,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MarqueeView {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct View {
    pub mode: Mode,
    pub ticks: Vec<Tick>,
    pub value_ticks: Vec<ValueTick>,
    pub rows: Vec<RowView>,
    pub keys: Vec<KeyView>,
    pub curves: Vec<CurveView>,
    pub handles: Vec<HandleView>,
    /// The lines from the keys to their handles, as one SVG path.
    pub handle_lines: String,
    pub marquee: Option<MarqueeView>,
    pub playhead: Option<f64>,
    /// Where the animation starts and ends.
    pub start: f64,
    pub end: f64,
    /// The ends of the selected keys, which stretch them.
    pub selected_span: Option<(f64, f64)>,
    pub range_bar: RangeBar,
}

impl KeyframeEditor {
    pub fn view(&self) -> View {
        let x = |time: f64| self.axis.x_of(time);
        let curves = self.mode == Mode::Curves;
        View {
            mode: self.mode,
            ticks: self.axis.ticks(),
            value_ticks: if curves {
                self.value_ticks()
            } else {
                Vec::new()
            },
            rows: self.row_views(),
            keys: if curves {
                self.curve_keys()
            } else {
                self.sheet_keys()
            },
            curves: if curves {
                self.curve_views()
            } else {
                Vec::new()
            },
            handles: self
                .handles()
                .into_iter()
                .map(|(key, _, handle)| {
                    let (x, y) = self.handle_position(key, handle);
                    HandleView { x, y }
                })
                .collect(),
            handle_lines: self.handle_lines(),
            marquee: self.marquee().map(|(x, y, width, height)| MarqueeView {
                x,
                y,
                width,
                height,
            }),
            playhead: self.playhead.map(x),
            start: x(0.0),
            end: x(self.axis.duration()),
            selected_span: self.selected_span().map(|(a, b)| (x(a), x(b))),
            range_bar: self.axis.range_bar(),
        }
    }

    fn visible_rows(&self) -> impl Iterator<Item = (usize, f64, Row)> {
        self.rows()
            .into_iter()
            .enumerate()
            .map(|(n, row)| (n, n as f64 * self.row_height - self.scroll_y, row))
            .filter(|(_, y, _)| *y + self.row_height > 0.0 && *y < self.height)
    }

    fn row_views(&self) -> Vec<RowView> {
        self.visible_rows()
            .map(|(index, y, row)| {
                let chosen = |t: &Track| self.tracks.is_selected(&t.id);
                let (label, depth, folds, color) = match row {
                    Row::All => ("All keys", 0, false, None),
                    Row::Group(g) => (self.groups[g].label.as_str(), 0, true, None),
                    Row::Track(g, t) => {
                        let track = &self.groups[g].tracks[t];
                        (track.label.as_str(), 1, false, Some(track.color))
                    }
                };
                RowView {
                    index,
                    y,
                    label: label.to_string(),
                    depth,
                    folds,
                    folded: matches!(row, Row::Group(g) if self.is_folded(&self.groups[g].id)),
                    selected: match row {
                        Row::All => all_tracks(&self.groups).all(chosen),
                        row => {
                            let tracks = self.tracks_of(row);
                            !tracks.is_empty() && tracks.iter().all(chosen)
                        }
                    },
                    color,
                }
            })
            .collect()
    }

    fn on_screen(&self, x: f64) -> bool {
        x >= -OVERHANG && x <= self.axis.width() + OVERHANG
    }

    fn sheet_keys(&self) -> Vec<KeyView> {
        let mut views = Vec::new();
        for (_, top, row) in self.visible_rows() {
            let y = top + self.row_height / 2.0;
            if let Row::Track(g, t) = row {
                let track = &self.groups[g].tracks[t];
                views.extend(track.keys.iter().map(|k| KeyView {
                    x: self.axis.x_of(k.time),
                    y,
                    shape: shape_of(track, k),
                    color: Some(track.color),
                    selected: self.keys.is_selected(&k.id),
                }));
                continue;
            }
            // One mark per time, selected when all its keys are.
            let mut keys: Vec<&Key> = self.keys_of(row).map(|(_, k)| k).collect();
            keys.sort_by(|a, b| a.time.total_cmp(&b.time));
            for same in keys.chunk_by(|a, b| b.time - a.time < SAME_TIME) {
                views.push(KeyView {
                    x: self.axis.x_of(same[0].time),
                    y,
                    shape: KeyShape::Summary,
                    color: None,
                    selected: same.iter().all(|k| self.keys.is_selected(&k.id)),
                });
            }
        }
        views.retain(|k| self.on_screen(k.x));
        // Selected keys are drawn last, over the ones they pass.
        views.sort_by_key(|k| k.selected);
        views
    }

    fn curve_keys(&self) -> Vec<KeyView> {
        let mut views: Vec<KeyView> = self
            .curve_tracks()
            .into_iter()
            .flat_map(|track| track.keys.iter().map(move |k| (track, k)))
            .map(|(track, k)| KeyView {
                x: self.axis.x_of(k.time),
                y: self.values.y_of(k.value),
                shape: shape_of(track, k),
                color: Some(track.color),
                selected: self.keys.is_selected(&k.id),
            })
            .filter(|k| self.on_screen(k.x) && k.y >= -OVERHANG && k.y <= self.height + OVERHANG)
            .collect();
        views.sort_by_key(|k| k.selected);
        views
    }

    fn value_ticks(&self) -> Vec<ValueTick> {
        self.values
            .lines(self.height)
            .into_iter()
            .map(|(value, digits)| ValueTick {
                y: self.values.y_of(value),
                // `+ 0.0` turns -0 into 0.
                label: format!("{:.digits$}", value + 0.0),
            })
            .collect()
    }

    /// A segment's four control points on screen.
    fn control_points(&self, a: &Key, b: &Key) -> [(f64, f64); 4] {
        let span = b.time - a.time;
        [
            self.handle_position(a, Handle::default()),
            self.handle_position(a, fit_handle(a.handle_out, span)),
            self.handle_position(b, fit_handle(b.handle_in, span)),
            self.handle_position(b, Handle::default()),
        ]
    }

    fn curve_views(&self) -> Vec<CurveView> {
        self.curve_tracks()
            .into_iter()
            .filter_map(|track| {
                let (first, last) = (track.keys.first()?, track.keys.last()?);
                let point = |k: &Key| self.handle_position(k, Handle::default());
                let mut path = String::new();
                // Held before the first key and after the last.
                let (x, y) = point(first);
                let _ = write!(path, "M {:.2} {y:.2} L {x:.2} {y:.2}", x.min(0.0));
                for pair in track.keys.windows(2) {
                    let (a, b) = (&pair[0], &pair[1]);
                    let [from, c1, c2, to] = self.control_points(a, b);
                    if to.0 < 0.0 || from.0 > self.axis.width() {
                        let _ = write!(path, " M {:.2} {:.2}", to.0, to.1);
                        continue;
                    }
                    let _ = match a.interpolation {
                        Interpolation::Hold => write!(
                            path,
                            " L {:.2} {:.2} L {:.2} {:.2}",
                            to.0, from.1, to.0, to.1
                        ),
                        Interpolation::Linear => write!(path, " L {:.2} {:.2}", to.0, to.1),
                        Interpolation::Bezier => write!(
                            path,
                            " C {:.2} {:.2} {:.2} {:.2} {:.2} {:.2}",
                            c1.0, c1.1, c2.0, c2.1, to.0, to.1
                        ),
                    };
                }
                let (x, y) = point(last);
                let _ = write!(path, " L {:.2} {y:.2}", x.max(self.axis.width()));
                Some(CurveView {
                    path,
                    color: track.color,
                })
            })
            .collect()
    }

    fn handle_lines(&self) -> String {
        let mut path = String::new();
        for (key, _, handle) in self.handles() {
            let (kx, ky) = self.handle_position(key, Handle::default());
            let (x, y) = self.handle_position(key, handle);
            let _ = write!(path, "M {kx:.2} {ky:.2} L {x:.2} {y:.2} ");
        }
        path
    }

    /// How far a point is from a track's curve, in pixels.
    pub(crate) fn curve_distance(&self, track: &Track, x: f64, y: f64) -> f64 {
        const STEPS: usize = 32;
        let mut points: Vec<(f64, f64)> = Vec::new();
        for (n, key) in track.keys.iter().enumerate() {
            let at = self.handle_position(key, Handle::default());
            if n == 0 {
                points.push((at.0.min(0.0), at.1));
            }
            points.push(at);
            let Some(next) = track.keys.get(n + 1) else {
                points.push((at.0.max(self.axis.width()), at.1));
                continue;
            };
            let p = self.control_points(key, next);
            match key.interpolation {
                Interpolation::Hold => points.push((p[3].0, p[0].1)),
                Interpolation::Linear => {}
                Interpolation::Bezier => points.extend((1..STEPS).map(|s| {
                    let u = s as f64 / STEPS as f64;
                    let v = 1.0 - u;
                    let w = [v * v * v, 3.0 * v * v * u, 3.0 * v * u * u, u * u * u];
                    let sum = |f: fn(&(f64, f64)) -> f64| {
                        w.iter().zip(&p).map(|(w, p)| w * f(p)).sum::<f64>()
                    };
                    (sum(|p| p.0), sum(|p| p.1))
                })),
            }
        }
        points
            .windows(2)
            .map(|pair| {
                let ((ax, ay), (bx, by)) = (pair[0], pair[1]);
                let (dx, dy) = (bx - ax, by - ay);
                let length = dx * dx + dy * dy;
                let along = if length > 0.0 {
                    (((x - ax) * dx + (y - ay) * dy) / length).clamp(0.0, 1.0)
                } else {
                    0.0
                };
                (ax + dx * along - x).hypot(ay + dy * along - y)
            })
            .fold(f64::MAX, f64::min)
    }
}

fn shape_of(track: &Track, key: &Key) -> KeyShape {
    match (track.kind, key.interpolation) {
        (TrackKind::Event, _) => KeyShape::Event,
        (_, Interpolation::Hold) => KeyShape::Hold,
        (_, Interpolation::Linear) => KeyShape::Linear,
        (_, Interpolation::Bezier) => KeyShape::Bezier,
    }
}
