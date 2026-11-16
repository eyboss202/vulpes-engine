//! Frame statistics for the performance overlay: frame times over a
//! rolling window and the CPU time spent in named sections of a frame
//! (physics, recording the scene render). No UI types.

use std::collections::VecDeque;

/// Number of frames the statistics cover.
pub const WINDOW: usize = 240;

/// Rolling frame statistics.
#[derive(Debug, Clone, Default)]
pub struct FrameStats {
    frames: VecDeque<f32>,
    sections: Vec<(&'static str, VecDeque<f32>)>,
}

/// Summary of a series of durations, in seconds.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Summary {
    /// Number of samples.
    pub samples: usize,
    /// Mean duration.
    pub average: f32,
    /// Longest duration.
    pub worst: f32,
}

impl Summary {
    fn of<'a>(values: impl ExactSizeIterator<Item = &'a f32>) -> Option<Summary> {
        let samples = values.len();
        if samples == 0 {
            return None;
        }
        let (sum, worst) = values.fold((0.0, 0.0f32), |(s, w), v| (s + v, w.max(*v)));
        Some(Summary {
            samples,
            average: sum / samples as f32,
            worst,
        })
    }

    /// Frames per second matching the average duration (0 for a zero
    /// average).
    pub fn rate(&self) -> f32 {
        if self.average > 0.0 {
            1.0 / self.average
        } else {
            0.0
        }
    }
}

fn push(series: &mut VecDeque<f32>, seconds: f32) {
    if !seconds.is_finite() || seconds < 0.0 {
        return;
    }
    if series.len() == WINDOW {
        series.pop_front();
    }
    series.push_back(seconds);
}

impl FrameStats {
    /// Records the duration of one whole frame (time since the previous
    /// frame started). Negative and non-finite values are ignored.
    pub fn record_frame(&mut self, seconds: f32) {
        push(&mut self.frames, seconds);
    }

    /// Records the CPU time one frame spent in `section`. Sections appear
    /// in the order they are first recorded.
    pub fn record(&mut self, section: &'static str, seconds: f32) {
        let index = match self.sections.iter().position(|(n, _)| *n == section) {
            Some(i) => i,
            None => {
                self.sections.push((section, VecDeque::new()));
                self.sections.len() - 1
            }
        };
        push(&mut self.sections[index].1, seconds);
    }

    /// Summary of the recorded frame times; `None` before the first frame.
    pub fn frames(&self) -> Option<Summary> {
        Summary::of(self.frames.iter())
    }

    /// The recorded frame times, oldest first (for a graph).
    pub fn frame_times(&self) -> impl ExactSizeIterator<Item = f32> + '_ {
        self.frames.iter().copied()
    }

    /// Each section with the summary of its recorded times.
    pub fn sections(&self) -> impl Iterator<Item = (&'static str, Summary)> + '_ {
        self.sections
            .iter()
            .filter_map(|(name, s)| Summary::of(s.iter()).map(|sum| (*name, sum)))
    }

    /// Summary of one section; `None` if it was never recorded.
    #[cfg(test)]
    pub fn section(&self, name: &str) -> Option<Summary> {
        self.sections
            .iter()
            .find(|(n, _)| *n == name)
            .and_then(|(_, s)| Summary::of(s.iter()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn summarizes_frames_and_sections() {
        let mut s = FrameStats::default();
        assert!(s.frames().is_none());
        assert_eq!(s.sections().count(), 0);
        for dt in [0.010, 0.020, 0.030] {
            s.record_frame(dt);
        }
        s.record("physics", 0.002);
        s.record("render", 0.004);
        s.record("physics", 0.004);
        let f = s.frames().unwrap();
        assert_eq!(f.samples, 3);
        assert!((f.average - 0.020).abs() < 1e-6);
        assert!((f.worst - 0.030).abs() < 1e-6);
        assert!((f.rate() - 50.0).abs() < 1e-3);
        let names: Vec<_> = s.sections().map(|(n, _)| n).collect();
        assert_eq!(names, ["physics", "render"], "first-recorded order");
        let p = s.section("physics").unwrap();
        assert_eq!(p.samples, 2);
        assert!((p.average - 0.003).abs() < 1e-6);
        assert!(s.section("audio").is_none());
    }

    #[test]
    fn keeps_a_rolling_window_and_ignores_bad_values() {
        let mut s = FrameStats::default();
        for i in 0..WINDOW + 10 {
            s.record_frame(if i < 10 { 1.0 } else { 0.01 });
        }
        s.record_frame(f32::NAN);
        s.record_frame(-1.0);
        s.record_frame(f32::INFINITY);
        let f = s.frames().unwrap();
        assert_eq!(f.samples, WINDOW);
        assert!(
            (f.worst - 0.01).abs() < 1e-6,
            "the slow first frames fell out"
        );
        assert_eq!(s.frame_times().len(), WINDOW);

        let zero = Summary {
            samples: 1,
            average: 0.0,
            worst: 0.0,
        };
        assert_eq!(zero.rate(), 0.0);
    }
}
