use crate::stats::{summarize, Metrics};
use mozzie_native::FrameBatch;

pub const LABEL: &str = "measured on this system, this run";

#[derive(Debug, Clone, Copy)]
pub struct Comparison {
    pub before: Metrics,
    pub after: Metrics,
    pub average_delta: f64,
    pub low_delta: f64,
}

/// Capture a single swap chain for 60 seconds from its first eligible Present.
/// A frame at or beyond the deadline proves the ETW stream reached the end.
pub struct Capture {
    chain: u64,
    frequency: u64,
    earliest: u64,
    dropped: u64,
    times: Vec<u64>,
    invalid: bool,
}
impl Capture {
    pub fn new(chain: u64, frequency: u64, earliest: u64, dropped: u64) -> Self {
        Self {
            chain,
            frequency,
            earliest,
            dropped,
            times: Vec::new(),
            invalid: false,
        }
    }
    pub fn ingest(&mut self, batch: &FrameBatch) -> Result<Option<Metrics>, &'static str> {
        if self.invalid
            || self.frequency == 0
            || self.frequency != batch.frequency
            || self.dropped != batch.dropped
        {
            self.invalid = true;
            return Err("Timing data lost or clock changed. Restart this capture.");
        }
        let mut ticks: Vec<_> = batch
            .frames
            .iter()
            .filter(|f| f.swap_chain == self.chain && f.start_ticks >= self.earliest)
            .map(|f| f.start_ticks)
            .collect();
        ticks.sort_unstable();
        for t in ticks {
            if self.times.last().is_some_and(|last| t <= *last) {
                continue;
            }
            if let Some(&first) = self.times.first() {
                let duration = self.frequency.saturating_mul(60);
                if t - first >= duration {
                    let count = self.times.len();
                    if t - first == duration {
                        self.times.push(t);
                    }
                    let intervals: Vec<_> = self
                        .times
                        .windows(2)
                        .map(|w| (w[1] - w[0]) as f64 * 1000.0 / self.frequency as f64)
                        .collect();
                    self.invalid = true;
                    let mut metrics =
                        summarize(&intervals).ok_or("Insufficient frames for a benchmark.")?;
                    metrics.average_fps = count as f64 / 60.0;
                    return Ok(Some(metrics));
                }
            }
            self.times.push(t);
        }
        Ok(None)
    }
}

/// The caller starts the second capture only after applying the approved profile.
pub struct Baseline(Metrics);
impl Baseline {
    pub fn finish(before: Metrics) -> Self {
        Self(before)
    }
    pub fn compare(self, after: Metrics) -> Comparison {
        Comparison {
            before: self.0,
            after,
            average_delta: after.average_fps - self.0.average_fps,
            low_delta: after.low_1 - self.0.low_1,
        }
    }
}

#[test]
fn two_measured_runs() {
    let run = |step: u64| {
        let mut capture = Capture::new(1, 1000, 1, 0);
        let mut batch = FrameBatch {
            frequency: 1000,
            dropped: 0,
            frames: (0..60000 / step)
                .map(|i| mozzie_native::Present {
                    swap_chain: 1,
                    start_ticks: 1 + i * step,
                    end_ticks: 2 + i * step,
                    thread: 1,
                })
                .collect(),
        };
        assert!(capture.ingest(&batch).unwrap().is_none());
        batch.frames = vec![mozzie_native::Present {
            swap_chain: 1,
            start_ticks: 60001,
            end_ticks: 60002,
            thread: 1,
        }];
        capture.ingest(&batch).unwrap().unwrap()
    };
    let comparison = Baseline::finish(run(20)).compare(run(10));
    assert_eq!(comparison.average_delta, 50.0);
    assert_eq!(comparison.low_delta, 50.0);
}
