//! The horizontal time axis: which part of the time is on screen, and the
//! frames it is divided into. Times are in seconds, positions in logical
//! pixels from the left edge of the lanes.

/// The least distance between two labels, and between two grid lines.
const LABEL_SPACING: f64 = 64.0;
const LINE_SPACING: f64 = 8.0;
/// One frame never gets wider than this.
const MAX_FRAME_WIDTH: f64 = 96.0;
/// Empty space kept around the content when it is fitted into the view.
const FIT_MARGIN: f64 = 16.0;

/// A vertical line of the grid.
#[derive(Debug, Clone, PartialEq)]
pub struct Tick {
    pub x: f64,
    pub time: f64,
    /// Shown on the ruler; empty for a minor line.
    pub label: String,
}

/// The visible part of the scrollable time, as fractions of the bar.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RangeBar {
    pub start: f64,
    pub size: f64,
}

/// The visible range of time and its frame rate.
#[derive(Debug, Clone, PartialEq)]
pub struct TimeAxis {
    fps: f64,
    /// Where the content ends. Times past it can still be scrolled to.
    duration: f64,
    width: f64,
    /// The time at x = 0. Negative while the margin before zero shows.
    start: f64,
    px_per_second: f64,
    /// The content is refitted as the width and duration change, until the
    /// user zooms or scrolls.
    fitted: bool,
}

impl Default for TimeAxis {
    fn default() -> Self {
        Self {
            fps: 60.0,
            duration: 1.0,
            width: 0.0,
            start: 0.0,
            px_per_second: 100.0,
            fitted: true,
        }
    }
}

impl TimeAxis {
    pub fn fps(&self) -> f64 {
        self.fps
    }

    pub fn duration(&self) -> f64 {
        self.duration
    }

    pub fn width(&self) -> f64 {
        self.width
    }

    pub fn px_per_second(&self) -> f64 {
        self.px_per_second
    }

    pub fn set_content(&mut self, duration: f64, fps: f64) {
        let duration = duration.max(0.0);
        let fps = if fps > 0.0 { fps } else { 60.0 };
        if (duration, fps) == (self.duration, self.fps) {
            return;
        }
        (self.duration, self.fps) = (duration, fps);
        self.settle();
    }

    pub fn set_width(&mut self, width: f64) {
        if width != self.width {
            self.width = width.max(0.0);
            self.settle();
        }
    }

    pub fn x_of(&self, time: f64) -> f64 {
        (time - self.start) * self.px_per_second
    }

    pub fn time_at(&self, x: f64) -> f64 {
        self.start + x / self.px_per_second
    }

    /// The first and last visible time.
    pub fn visible(&self) -> (f64, f64) {
        (self.start, self.time_at(self.width))
    }

    /// Shows the whole content, and keeps showing it.
    pub fn fit(&mut self) {
        self.fitted = true;
        self.settle();
    }

    /// Zooms by `factor`, keeping the time at `x` where it is.
    pub fn zoom_at(&mut self, x: f64, factor: f64) {
        let time = self.time_at(x);
        self.fitted = false;
        self.px_per_second = self.clamp_scale(self.px_per_second * factor);
        self.start = time - x / self.px_per_second;
        self.clamp_start();
    }

    /// Scrolls so that what was at x is at x - `dx`.
    pub fn scroll(&mut self, dx: f64) {
        self.fitted = false;
        self.start += dx / self.px_per_second;
        self.clamp_start();
    }

    /// Scrolls the least that makes `time` visible.
    pub fn reveal(&mut self, time: f64) {
        let x = self.x_of(time);
        if x < 0.0 {
            self.scroll(x);
        } else if x > self.width {
            self.scroll(x - self.width);
        }
    }

    /// The nearest frame's time.
    pub fn snap(&self, time: f64) -> f64 {
        (time * self.fps).round() / self.fps
    }

    /// The visible part of what can be scrolled to.
    pub fn range_bar(&self) -> RangeBar {
        let (from, to) = self.scrollable();
        let (start, end) = self.visible();
        let span = (to - from).max(f64::EPSILON);
        RangeBar {
            start: ((start - from) / span).clamp(0.0, 1.0),
            size: ((end - start) / span).clamp(0.0, 1.0),
        }
    }

    /// Shows the part of the bar from `start` to `end` (fractions).
    pub fn set_range_bar(&mut self, start: f64, end: f64) {
        if self.width <= 0.0 || end <= start {
            return;
        }
        let (from, to) = self.scrollable();
        let span = to - from;
        self.fitted = false;
        self.px_per_second = self.clamp_scale(self.width / ((end - start) * span));
        self.start = from + start * span;
        self.clamp_start();
    }

    /// The grid lines on screen: as close as they fit, on whole frames, with
    /// labels on the ones far enough apart.
    pub fn ticks(&self) -> Vec<Tick> {
        if self.width <= 0.0 {
            return Vec::new();
        }
        let steps = self.steps();
        let fitting = |spacing: f64| {
            steps
                .iter()
                .copied()
                .find(|frames| self.frame_width() * *frames as f64 >= spacing)
                .unwrap_or(steps[steps.len() - 1])
        };
        let label_step = fitting(LABEL_SPACING);
        // Every label sits on a line, so the line step divides the label step.
        let line_step = steps
            .iter()
            .copied()
            .find(|s| label_step % s == 0 && self.frame_width() * *s as f64 >= LINE_SPACING)
            .unwrap_or(label_step);
        let (start, end) = self.visible();
        let first = (start.max(0.0) * self.fps / line_step as f64).ceil() as i64;
        let last = (end * self.fps / line_step as f64).floor() as i64;
        (first..=last)
            .map(|n| {
                let frame = n * line_step;
                let time = frame as f64 / self.fps;
                Tick {
                    x: self.x_of(time),
                    time,
                    label: if frame % label_step == 0 {
                        format_time(time, self.fps)
                    } else {
                        String::new()
                    },
                }
            })
            .collect()
    }

    fn frame_width(&self) -> f64 {
        self.px_per_second / self.fps
    }

    /// The distances grid lines can have, in frames: parts of a second that
    /// divide it evenly, then whole seconds and minutes.
    fn steps(&self) -> Vec<i64> {
        let second = self.fps.round().max(1.0) as i64;
        let mut steps: Vec<i64> = [1, 2, 5, 10, 15, 30]
            .into_iter()
            .filter(|n| *n < second && second % n == 0)
            .collect();
        steps.extend([1, 2, 5, 10, 30, 60, 120, 300, 600, 1800, 3600].map(|s| s * second));
        steps
    }

    fn margin(&self) -> f64 {
        FIT_MARGIN / self.px_per_second
    }

    fn fit_scale(&self) -> f64 {
        let width = (self.width - 2.0 * FIT_MARGIN).max(1.0);
        width / self.duration.max(1.0 / self.fps)
    }

    fn clamp_scale(&self, scale: f64) -> f64 {
        let max = MAX_FRAME_WIDTH * self.fps;
        // Zoomed out, the content still takes a quarter of the view.
        scale.clamp((self.fit_scale() / 4.0).min(max), max)
    }

    /// What can be scrolled to: the content with a margin, and whatever is
    /// on screen.
    fn scrollable(&self) -> (f64, f64) {
        let (start, end) = self.visible();
        let from = -self.margin();
        (from.min(start), (self.duration + self.margin()).max(end))
    }

    fn clamp_start(&mut self) {
        let last = (self.duration - self.width / self.px_per_second / 2.0).max(0.0);
        self.start = self.start.clamp(-self.margin(), last.max(-self.margin()));
    }

    fn settle(&mut self) {
        if self.width <= 0.0 {
            return;
        }
        if self.fitted {
            self.px_per_second = self.fit_scale().min(MAX_FRAME_WIDTH * self.fps);
            self.start = -self.margin();
        } else {
            self.px_per_second = self.clamp_scale(self.px_per_second);
            self.clamp_start();
        }
    }
}

/// `time` as seconds and frames, `1:05` (minutes before that when there are
/// any, `2:01:05`). Between two frames, the nearest one.
pub fn format_time(time: f64, fps: f64) -> String {
    let per_second = fps.round().max(1.0) as i64;
    let frames = (time.max(0.0) * fps).round() as i64;
    let (seconds, frame) = (frames / per_second, frames % per_second);
    let digits = (per_second - 1).to_string().len();
    if seconds >= 60 {
        format!("{}:{:02}:{frame:0digits$}", seconds / 60, seconds % 60)
    } else {
        format!("{seconds}:{frame:0digits$}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn axis(duration: f64, width: f64) -> TimeAxis {
        let mut axis = TimeAxis::default();
        axis.set_content(duration, 60.0);
        axis.set_width(width);
        axis
    }

    fn close(a: f64, b: f64) -> bool {
        (a - b).abs() < 1e-9
    }

    #[test]
    fn it_fits_the_content_until_the_user_zooms() {
        let mut axis = axis(2.0, 432.0);
        assert!(close(axis.x_of(0.0), 16.0));
        assert!(close(axis.x_of(2.0), 416.0));
        axis.set_content(4.0, 60.0);
        assert!(close(axis.x_of(4.0), 416.0));

        axis.zoom_at(100.0, 2.0);
        let scale = axis.px_per_second();
        axis.set_content(5.0, 60.0);
        assert_eq!(axis.px_per_second(), scale);
        axis.fit();
        assert!(close(axis.x_of(5.0), 416.0));
    }

    #[test]
    fn zooming_keeps_the_time_under_the_pointer() {
        let mut axis = axis(10.0, 800.0);
        let time = axis.time_at(300.0);
        axis.zoom_at(300.0, 3.0);
        assert!(close(axis.time_at(300.0), time));
    }

    #[test]
    fn scrolling_stops_at_the_start_and_keeps_the_content_in_view() {
        let mut axis = axis(10.0, 800.0);
        axis.zoom_at(0.0, 4.0);
        axis.scroll(-1e6);
        assert!(close(axis.x_of(0.0), 16.0));
        axis.scroll(1e6);
        assert!(close(axis.x_of(10.0), 400.0));
    }

    #[test]
    fn reveal_scrolls_only_when_needed() {
        let mut axis = axis(10.0, 800.0);
        axis.zoom_at(0.0, 4.0);
        let before = axis.clone();
        axis.reveal(1.0);
        assert_eq!(axis, before);
        axis.reveal(5.0);
        assert!(close(axis.x_of(5.0), 800.0));
    }

    #[test]
    fn snapping_lands_on_frames() {
        let axis = axis(1.0, 100.0);
        assert!(close(axis.snap(0.51), 31.0 / 60.0));
        assert!(close(axis.snap(1.0 / 60.0), 1.0 / 60.0));
    }

    #[test]
    fn ticks_stay_apart_on_frames_with_labels_on_lines() {
        for (duration, width) in [(0.2, 900.0), (2.0, 432.0), (90.0, 700.0), (3.0, 60.0)] {
            let axis = axis(duration, width);
            let ticks = axis.ticks();
            assert!(ticks.iter().any(|t| !t.label.is_empty()), "{duration}");
            for pair in ticks.windows(2) {
                assert!(pair[1].x - pair[0].x >= LINE_SPACING - 1e-6);
            }
            let labels: Vec<_> = ticks.iter().filter(|t| !t.label.is_empty()).collect();
            for pair in labels.windows(2) {
                assert!(pair[1].x - pair[0].x >= LABEL_SPACING - 1e-6);
            }
            for tick in ticks {
                assert!(close(axis.snap(tick.time), tick.time));
                assert!(tick.time >= 0.0);
            }
        }
    }

    #[test]
    fn the_range_bar_shows_and_sets_the_visible_part() {
        let mut axis = axis(10.0, 800.0);
        assert!(close(axis.range_bar().size, 1.0));
        axis.set_range_bar(0.25, 0.75);
        let bar = axis.range_bar();
        assert!((bar.start - 0.25).abs() < 0.02, "{bar:?}");
        assert!((bar.size - 0.5).abs() < 0.02, "{bar:?}");
    }

    #[test]
    fn times_read_as_seconds_and_frames() {
        assert_eq!(format_time(0.0, 60.0), "0:00");
        assert_eq!(format_time(1.0 + 5.0 / 60.0, 60.0), "1:05");
        assert_eq!(format_time(121.5, 24.0), "2:01:12");
        assert_eq!(format_time(0.999_999, 60.0), "1:00");
        assert_eq!(format_time(0.5, 8.0), "0:4");
    }
}
