//! Wheel-zoom momentum: an inertial zoom model shared by pan/zoom
//! canvas views (node-graph, board, etc.). A wheel notch adds an impulse to a
//! velocity accumulator (with acceleration for rapid same-direction
//! scrolling) rather than jumping the zoom level directly; a per-frame
//! `tick` then applies exponential decay and updates zoom/pan smoothly.
//!
//! This struct only owns the momentum bookkeeping itself (acceleration/
//! velocity/timing) -- it does *not* own `zoom`/`pan_x`/`pan_y`; each view keeps
//! its own. Callers pass the current zoom/pan into `tick` and apply the returned
//! new values.

use std::time::{Duration, Instant};

const ACCEL_WINDOW: Duration = Duration::from_millis(250);
const ACCEL_GROWTH: f64 = 1.15;
const MAX_ACCEL: f64 = 4.0;

const VELOCITY_GAIN: f64 = 9.0;
const MAX_VELOCITY: f64 = 8.0;
const VELOCITY_HALF_LIFE: f64 = 0.08;
const VELOCITY_EPS: f64 = 0.02;
const MAX_TICK_DT: f64 = 0.1;

pub const MIN_ZOOM: f64 = 0.05;
pub const MAX_ZOOM: f64 = 20.0;

#[derive(Debug)]
pub struct WheelMomentum {
    last_wheel_at: Option<Instant>,
    last_wheel_dir: f64,
    accel: f64,
    velocity: f64,
    last_tick_at: Option<Instant>,
}

impl Default for WheelMomentum {
    fn default() -> Self {
        Self {
            last_wheel_at: None,
            last_wheel_dir: 0.0,
            accel: 1.0,
            velocity: 0.0,
            last_tick_at: None,
        }
    }
}

impl WheelMomentum {
    /// Registers one wheel-input impulse. Returns `false` (a no-op) for
    /// `delta == 0.0`; the caller should only flip its own `momentum_active`
    /// flag to `true` when this returns `true`.
    pub fn on_wheel(&mut self, delta: f64) -> bool {
        if delta == 0.0 {
            return false;
        }

        let direction = delta.signum();
        let now = Instant::now();
        let accel = match self.last_wheel_at {
            Some(last)
                if now.duration_since(last) <= ACCEL_WINDOW && self.last_wheel_dir == direction =>
            {
                (self.accel * ACCEL_GROWTH).min(MAX_ACCEL)
            }
            _ => 1.0,
        };
        self.accel = accel;
        self.last_wheel_at = Some(now);
        self.last_wheel_dir = direction;

        let factor = (1.0 + delta * 0.001 * accel).clamp(0.1, 10.0);
        let impulse = factor.ln() * VELOCITY_GAIN;
        self.velocity = (self.velocity + impulse).clamp(-MAX_VELOCITY, MAX_VELOCITY);
        true
    }

    /// Advances momentum by one frame and, if any time has actually passed
    /// since the last call, returns the new `(zoom, pan_x, pan_y)` derived
    /// from `old_zoom`/`old_pan`, zooming around content point `center`
    /// (the same convention `NodeGraphState`/`BoardState`'s `tick_momentum`
    /// qinvokable already use: keep whatever content point is at `center`
    /// fixed on screen while zooming). Returns `None` when there's nothing
    /// to apply this call.
    ///
    /// Call `is_active()` afterward to know whether to keep the driving
    /// `Timer` running (see `NodeGraphView.qml`/`BoardView.qml`).
    pub fn tick(
        &mut self,
        old_zoom: f64,
        old_pan: [f64; 2],
        center: [f64; 2],
    ) -> Option<(f64, f64, f64)> {
        let now = Instant::now();
        let dt = self
            .last_tick_at
            .map_or(0.0, |last| (now - last).as_secs_f64())
            .min(MAX_TICK_DT);
        self.last_tick_at = Some(now);

        let result = if dt > 0.0 {
            let new_zoom = (old_zoom * (self.velocity * dt).exp()).clamp(MIN_ZOOM, MAX_ZOOM);
            let ratio = new_zoom / old_zoom;
            let new_pan_x = center[0] - (center[0] - old_pan[0]) * ratio;
            let new_pan_y = center[1] - (center[1] - old_pan[1]) * ratio;
            Some((new_zoom, new_pan_x, new_pan_y))
        } else {
            None
        };

        self.velocity *= 0.5_f64.powf(dt / VELOCITY_HALF_LIFE);
        if self.velocity.abs() < VELOCITY_EPS {
            self.velocity = 0.0;
            // Reset rather than leaving a stale timestamp, so the *next*
            // on_wheel/tick pair (after momentum has fully settled) doesn't
            // see a huge dt on its first tick.
            self.last_tick_at = None;
        }

        result
    }

    pub fn is_active(&self) -> bool {
        self.velocity != 0.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_zero_wheel_delta_is_ignored() {
        let mut m = WheelMomentum::default();
        assert!(!m.on_wheel(0.0));
        assert!(!m.is_active());
    }

    #[test]
    fn a_wheel_impulse_activates_momentum_in_its_direction() {
        let mut m = WheelMomentum::default();
        assert!(m.on_wheel(120.0));
        assert!(m.is_active());
        // The first tick has no elapsed time yet, so it only starts the clock.
        assert_eq!(m.tick(1.0, [0.0, 0.0], [0.0, 0.0]), None);
        std::thread::sleep(Duration::from_millis(20));
        let (zoom, _, _) = m
            .tick(1.0, [0.0, 0.0], [0.0, 0.0])
            .expect("time has passed");
        assert!(zoom > 1.0, "a positive delta zooms in, got {zoom}");
    }

    #[test]
    fn zooming_keeps_the_centre_point_fixed_on_screen() {
        let mut m = WheelMomentum::default();
        m.on_wheel(-120.0);
        m.tick(2.0, [10.0, 20.0], [100.0, 50.0]);
        std::thread::sleep(Duration::from_millis(20));
        let (zoom, px, py) = m.tick(2.0, [10.0, 20.0], [100.0, 50.0]).unwrap();
        // content point under `center` before: (100-10)/2, (50-20)/2; after: the same.
        let before = ((100.0 - 10.0) / 2.0, (50.0 - 20.0) / 2.0);
        let after = ((100.0 - px) / zoom, (50.0 - py) / zoom);
        assert!((before.0 - after.0).abs() < 1e-9 && (before.1 - after.1).abs() < 1e-9);
    }

    #[test]
    fn the_zoom_is_clamped_to_its_limits() {
        let mut m = WheelMomentum::default();
        for _ in 0..50 {
            m.on_wheel(10_000.0);
        }
        m.tick(MAX_ZOOM, [0.0, 0.0], [0.0, 0.0]);
        std::thread::sleep(Duration::from_millis(50));
        let (zoom, _, _) = m.tick(MAX_ZOOM, [0.0, 0.0], [0.0, 0.0]).unwrap();
        assert!(zoom <= MAX_ZOOM);
    }
}
