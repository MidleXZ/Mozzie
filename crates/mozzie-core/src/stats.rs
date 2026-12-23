use mozzie_native::FrameBatch;
use std::collections::VecDeque;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Metrics {
    pub average_fps: f64,
    pub low_1: f64,
    pub low_01: f64,
    pub intervals: usize,
}

/// Lows are the reciprocal of the mean duration of the slowest fraction.
pub fn summarize(ms: &[f64]) -> Option<Metrics> {
    if ms.is_empty() || ms.iter().any(|v| !v.is_finite() || *v <= 0.0) {
        return None;
    }
    let mut sorted = ms.to_vec();
    sorted.sort_unstable_by(|a, b| b.total_cmp(a));
    let fps = |n: usize| 1000.0 * n as f64 / sorted[..n].iter().sum::<f64>();
    let n = ms.len();
    Some(Metrics {
        average_fps: fps(n),
        low_1: fps(n.div_ceil(100)),
        low_01: fps(n.div_ceil(1000)),
        intervals: n,
    })
}

/// One window per swap chain. All timestamps are raw QPC ticks.
#[derive(Default)]
pub struct Window {
    ticks: VecDeque<u64>,
    frequency: u64,
    dropped: u64,
    chain: Option<u64>,
}

impl Window {
    pub fn ingest(&mut self, batch: &FrameBatch, chain: u64) {
        if batch.frequency == 0
            || self.frequency != batch.frequency
            || self.dropped != batch.dropped
            || self.chain != Some(chain)
        {
            self.ticks.clear();
        }
        self.frequency = batch.frequency;
        self.chain = Some(chain);
        self.dropped = batch.dropped;
        if self.frequency == 0 {
            return;
        }
        let mut starts: Vec<_> = batch
            .frames
            .iter()
            .filter(|p| p.swap_chain == chain)
            .map(|p| p.start_ticks)
            .collect();
        starts.sort_unstable();
        for t in starts {
            if self.ticks.back().is_none_or(|last| t > *last) {
                self.ticks.push_back(t);
            }
        }
        if let Some(&now) = self.ticks.back() {
            self.expire(now);
        }
    }
    pub fn expire(&mut self, now: u64) {
        let cutoff = now.saturating_sub(self.frequency.saturating_mul(60));
        while self.ticks.front().is_some_and(|t| *t < cutoff) {
            self.ticks.pop_front();
        }
    }
    pub fn frame_times_ms(&self) -> Vec<f64> {
        self.ticks
            .iter()
            .zip(self.ticks.iter().skip(1))
            .map(|(a, b)| (b - a) as f64 * 1000.0 / self.frequency as f64)
            .collect()
    }
    pub fn metrics(&self) -> Option<Metrics> {
        summarize(&self.frame_times_ms())
    }
}

#[test]
fn known_lows() {
    let mut values = vec![10.0; 1000];
    values[0] = 100.0;
    values[1..10].fill(20.0);
    let m = summarize(&values).unwrap();
    assert_eq!(m.low_01, 10.0);
    assert!((m.low_1 - 1000.0 / 28.0).abs() < 1e-9);
    assert!((m.average_fps - 1_000_000.0 / 10180.0).abs() < 1e-9);
    assert!(summarize(&[f64::NAN]).is_none());
}

#[test]
fn isolates_chains_and_drops_gaps() {
    let mut window = Window::default();
    let mut batch = FrameBatch {
        frequency: 1000,
        dropped: 0,
        frames: vec![],
    };
    for (swap_chain, start_ticks) in [(1, 1), (2, 7), (1, 11), (1, 21)] {
        batch.frames.push(mozzie_native::Present {
            swap_chain,
            start_ticks,
            end_ticks: start_ticks,
            thread: 1,
        });
    }
    window.ingest(&batch, 1);
    assert_eq!(window.frame_times_ms(), [10.0, 10.0]);
    window.expire(60012);
    assert!(window.metrics().is_none());
    batch.frames.clear();
    batch.dropped = 1;
    window.ingest(&batch, 1);
    assert!(window.ticks.is_empty());
}
