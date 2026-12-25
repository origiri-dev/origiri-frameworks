//! Tracks and their keys, and the rules that keep a track's keys in order.

/// Keys of one track closer than this (seconds) are at the same time.
pub const SAME_TIME: f64 = 1e-4;

/// How a track gets from one key to the next.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Interpolation {
    /// It stays, then jumps.
    Hold,
    Linear,
    /// Along the cubic curve over this key's out handle and the next key's
    /// in handle.
    Bezier,
}

/// How a key's two handles move.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum HandleMode {
    /// Computed from the neighboring keys: smooth, without overshoot.
    Auto,
    /// One straight line through the key.
    Aligned,
    Free,
}

/// A curve handle as an offset from its key, in seconds and in the track's
/// unit: `time` is zero or less for the in handle, zero or more for the out
/// handle.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Handle {
    pub time: f64,
    pub value: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Key {
    /// Unique among all keys of all tracks, and the same for as long as the
    /// key exists: selections and edits refer to it.
    pub id: String,
    /// Seconds.
    pub time: f64,
    pub value: f64,
    /// To the next key.
    pub interpolation: Interpolation,
    pub handles: HandleMode,
    pub handle_in: Handle,
    pub handle_out: Handle,
}

impl Key {
    /// A key with straight segments and automatic handles.
    pub fn new(id: impl Into<String>, time: f64, value: f64) -> Self {
        Self {
            id: id.into(),
            time,
            value,
            interpolation: Interpolation::Linear,
            handles: HandleMode::Auto,
            handle_in: Handle::default(),
            handle_out: Handle::default(),
        }
    }
}

/// What a track's keys hold.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TrackKind {
    /// Numbers: keys and handles move in time and value.
    Number,
    /// Something without a single number (an array, a color). Each segment
    /// runs from one key (progress 0) to the next (1). Its keys' `value`s
    /// count them (0, 1, 2...), so the same handles describe the progress.
    Progress,
    /// Moments without a value.
    Event,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Track {
    pub id: String,
    pub label: String,
    pub kind: TrackKind,
    /// Which of the view's track colors draws it.
    pub color: usize,
    /// In time order.
    pub keys: Vec<Key>,
}

/// Tracks shown together under a header that folds (the animated object).
#[derive(Debug, Clone, PartialEq)]
pub struct Group {
    pub id: String,
    pub label: String,
    pub tracks: Vec<Track>,
}

/// Puts a changed track's keys in order and recomputes what follows from
/// their places: the automatic handles of a number track, and a progress
/// track's values and the reach of its handles.
///
/// `shape` is the track to take the progress curves from: each belongs to
/// the key it starts at and stretches with its segment. It is `track` itself
/// (cloned) when only handles changed, or the track before keys moved.
///
/// Every application that adds or removes keys itself calls this too.
pub fn settle(track: &mut Track, shape: &Track) {
    track.keys.sort_by(|a, b| a.time.total_cmp(&b.time));
    match track.kind {
        TrackKind::Number => update_auto_handles(&mut track.keys),
        TrackKind::Progress => restore_progress(&mut track.keys, &shape.keys),
        TrackKind::Event => {}
    }
}

fn restore_progress(keys: &mut [Key], shape: &[Key]) {
    // CSS-style control points (x1, y1, x2, y2) by the key a segment starts at.
    let ease_of = |id: &str| -> [f64; 4] {
        shape
            .windows(2)
            .find(|pair| pair[0].id == id)
            .and_then(|pair| {
                let dt = pair[1].time - pair[0].time;
                (dt > 0.0).then(|| {
                    let (out, into) = (pair[0].handle_out, pair[1].handle_in);
                    [
                        out.time / dt,
                        out.value,
                        1.0 + into.time / dt,
                        1.0 + into.value,
                    ]
                })
            })
            .unwrap_or([0.42, 0.0, 0.58, 1.0])
    };
    for n in 0..keys.len() {
        keys[n].value = n as f64;
        keys[n].handles = HandleMode::Free;
        if n + 1 < keys.len() {
            let dt = keys[n + 1].time - keys[n].time;
            let [x1, y1, x2, y2] = ease_of(&keys[n].id);
            keys[n].handle_out = Handle {
                time: x1 * dt,
                value: y1,
            };
            keys[n + 1].handle_in = Handle {
                time: (x2 - 1.0) * dt,
                value: y2 - 1.0,
            };
        }
    }
}

/// Handles a third of the way to each neighbor, on a slope that follows both
/// neighbors but is flat at a peak and never steep enough to pass a
/// neighbor's value (Fritsch and Carlson's monotone cubic).
fn update_auto_handles(keys: &mut [Key]) {
    let slope_between = |a: &Key, b: &Key| {
        let dt = b.time - a.time;
        if dt > 0.0 {
            (b.value - a.value) / dt
        } else {
            0.0
        }
    };
    for n in 0..keys.len() {
        if keys[n].handles != HandleMode::Auto {
            continue;
        }
        let before = n.checked_sub(1).map(|p| slope_between(&keys[p], &keys[n]));
        let after = keys.get(n + 1).map(|next| slope_between(&keys[n], next));
        let slope = match (before, after) {
            (Some(a), Some(b)) if a * b > 0.0 => {
                let across =
                    (keys[n + 1].value - keys[n - 1].value) / (keys[n + 1].time - keys[n - 1].time);
                let limit = 3.0 * a.abs().min(b.abs());
                across.clamp(-limit, limit)
            }
            _ => 0.0,
        };
        let reach = |time: f64| Handle {
            time,
            value: slope * time,
        };
        let into = n
            .checked_sub(1)
            .map_or(0.0, |p| keys[p].time - keys[n].time);
        let out = keys.get(n + 1).map_or(0.0, |next| next.time - keys[n].time);
        keys[n].handle_in = reach(into / 3.0);
        keys[n].handle_out = reach(out / 3.0);
    }
}

/// `handle` as a segment `span` seconds long uses it: kept inside the
/// segment with its slope unchanged, so the curve never runs back in time.
/// Whatever evaluates the tracks applies the same rule.
pub fn fit_handle(handle: Handle, span: f64) -> Handle {
    let reach = handle.time.abs();
    if reach > span && reach > 0.0 {
        let scale = span / reach;
        Handle {
            time: handle.time * scale,
            value: handle.value * scale,
        }
    } else {
        handle
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn track(kind: TrackKind, keys: &[(f64, f64)]) -> Track {
        Track {
            id: "t".into(),
            label: "t".into(),
            kind,
            color: 0,
            keys: keys
                .iter()
                .enumerate()
                .map(|(n, (time, value))| Key::new(format!("k{n}"), *time, *value))
                .collect(),
        }
    }

    fn settled(mut track: Track) -> Track {
        let shape = track.clone();
        settle(&mut track, &shape);
        track
    }

    #[test]
    fn automatic_handles_are_flat_at_peaks_and_ends() {
        let t = settled(track(
            TrackKind::Number,
            &[(0.0, 0.0), (1.0, 10.0), (2.0, 0.0)],
        ));
        for key in &t.keys {
            assert_eq!(key.handle_in.value, 0.0);
            assert_eq!(key.handle_out.value, 0.0);
        }
        assert_eq!(t.keys[1].handle_out.time, 1.0 / 3.0);
        assert_eq!(t.keys[1].handle_in.time, -1.0 / 3.0);
    }

    #[test]
    fn automatic_handles_never_pass_a_neighbors_value() {
        // Nearly flat, then steep: the plain average slope would overshoot.
        let t = settled(track(
            TrackKind::Number,
            &[(0.0, 0.0), (1.0, 0.1), (2.0, 100.0)],
        ));
        let mid = &t.keys[1];
        assert!(mid.value + mid.handle_in.value >= -1e-9);
        assert!(mid.handle_out.value > 0.0);
    }

    #[test]
    fn progress_curves_stretch_with_their_segment_and_follow_their_key() {
        let mut t = settled(track(
            TrackKind::Progress,
            &[(0.0, 9.0), (1.0, 9.0), (2.0, 9.0)],
        ));
        assert_eq!(
            t.keys.iter().map(|k| k.value).collect::<Vec<_>>(),
            [0.0, 1.0, 2.0]
        );
        t.keys[0].handle_out = Handle {
            time: 0.25,
            value: 0.5,
        };
        let before = t.clone();
        t.keys[1].time = 0.4;
        settle(&mut t, &before);
        assert!((t.keys[0].handle_out.time - 0.1).abs() < 1e-12);
        assert_eq!(t.keys[0].handle_out.value, 0.5);

        // Past the last key: k1's curve still starts at k0's old one's side.
        t.keys[0].time = 3.0;
        settle(&mut t, &before);
        assert_eq!(t.keys[2].id, "k0");
        assert_eq!(t.keys[2].value, 2.0);
    }

    #[test]
    fn a_long_handle_is_fitted_along_its_slope() {
        let long = Handle {
            time: -4.0,
            value: 8.0,
        };
        assert_eq!(
            fit_handle(long, 1.0),
            Handle {
                time: -1.0,
                value: 2.0
            }
        );
        assert_eq!(fit_handle(long, 5.0), long);
    }
}
