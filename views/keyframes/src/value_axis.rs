//! The vertical axis of the curves: values up, pixels down.

const MARGIN: f64 = 24.0;
const LINE_SPACING: f64 = 36.0;

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct ValueAxis {
    /// The value at y = 0.
    top: f64,
    px_per_unit: f64,
}

impl Default for ValueAxis {
    fn default() -> Self {
        Self {
            top: 1.0,
            px_per_unit: 100.0,
        }
    }
}

impl ValueAxis {
    pub fn y_of(&self, value: f64) -> f64 {
        (self.top - value) * self.px_per_unit
    }

    pub fn value_at(&self, y: f64) -> f64 {
        self.top - y / self.px_per_unit
    }

    /// Shows `low` to `high` in `height` pixels.
    pub fn fit(&mut self, low: f64, high: f64, height: f64) {
        let middle = (low + high) / 2.0;
        // Equal values still get a scale: a tenth of their size around them.
        let least = (middle.abs() * 0.1).max(1e-3);
        let span = (high - low).max(least);
        self.px_per_unit = (height - 2.0 * MARGIN).max(1.0) / span;
        self.top = middle + height / 2.0 / self.px_per_unit;
    }

    pub fn scroll(&mut self, dy: f64) {
        self.top -= dy / self.px_per_unit;
    }

    pub fn zoom_at(&mut self, y: f64, factor: f64) {
        let value = self.value_at(y);
        self.px_per_unit = (self.px_per_unit * factor).clamp(1e-6, 1e9);
        self.top = value + y / self.px_per_unit;
    }

    /// Round values as lines: `(value, digits after the point)`.
    pub fn lines(&self, height: f64) -> Vec<(f64, usize)> {
        let least = LINE_SPACING / self.px_per_unit;
        let magnitude = 10f64.powf(least.log10().floor());
        let step = [1.0, 2.0, 5.0, 10.0]
            .map(|m| m * magnitude)
            .into_iter()
            .find(|step| *step >= least)
            .unwrap_or(10.0 * magnitude);
        let digits = (-step.log10().floor()).max(0.0) as usize;
        let first = (self.value_at(height) / step).ceil() as i64;
        let last = (self.top / step).floor() as i64;
        (first..=last).map(|n| (n as f64 * step, digits)).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fitting_centers_the_range() {
        let mut axis = ValueAxis::default();
        axis.fit(0.0, 10.0, 148.0);
        assert!((axis.y_of(10.0) - 24.0).abs() < 1e-9);
        assert!((axis.y_of(0.0) - 124.0).abs() < 1e-9);
        axis.fit(1.0, 1.0, 148.0);
        assert!((axis.y_of(1.0) - 74.0).abs() < 1e-9);
    }

    #[test]
    fn lines_are_round_and_apart() {
        let mut axis = ValueAxis::default();
        for (low, high) in [(0.0, 0.03), (-40.0, 0.0), (0.1, 1.0), (0.0, 5000.0)] {
            axis.fit(low, high, 200.0);
            let lines = axis.lines(200.0);
            assert!(lines.len() >= 2, "{low}..{high}");
            for pair in lines.windows(2) {
                assert!((pair[1].0 - pair[0].0) * axis.px_per_unit >= LINE_SPACING - 1e-6);
            }
        }
    }
}
