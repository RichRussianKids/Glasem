//! Time-scale mono speech in short overlapping blocks. The timeline is always
//! measured in original samples, including after a speed change or a seek.
use rodio::Source;
use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
};
use std::time::Duration;

const RATE: usize = 48_000;
const HOP: usize = 960;
const SEARCH: usize = 400;
const SPEEDS: [usize; 6] = [100, 125, 150, 175, 200, 75];
const LABELS: [&str; 6] = ["1×", "1.25×", "1.5×", "1.75×", "2×", "0.75×"];

#[derive(Default)]
pub struct Control {
    index: AtomicUsize,
    source_pos: AtomicUsize,
}
impl Control {
    pub fn cycle(&self, reverse: bool) {
        let i = self.index.load(Ordering::Relaxed);
        self.index.store(
            (i + if reverse { SPEEDS.len() - 1 } else { 1 }) % SPEEDS.len(),
            Ordering::Relaxed,
        );
    }
    pub fn label(&self) -> &'static str {
        LABELS[self.index.load(Ordering::Relaxed)]
    }
    pub fn position(&self) -> Duration {
        Duration::from_secs_f64(self.source_pos.load(Ordering::Relaxed) as f64 / RATE as f64)
    }
}
pub struct Speech {
    input: Vec<f32>,
    ctl: Arc<Control>,
    frame: [f32; HOP],
    next: usize,
    end: usize,
    at: usize,
    tail: Option<usize>,
}
impl Speech {
    pub fn new(input: Vec<f32>) -> (Self, Arc<Control>) {
        let ctl = Arc::new(Control::default());
        let speech = Self {
            input,
            ctl: ctl.clone(),
            frame: [0.; HOP],
            next: 0,
            end: 0,
            at: 0,
            tail: None,
        };
        (speech, ctl)
    }
    fn block(&mut self) -> bool {
        if self.at >= self.input.len() {
            return false;
        }
        let speed = SPEEDS[self.ctl.index.load(Ordering::Relaxed)];
        let left = self.input.len() - self.at;
        let size = (left * 100).div_ceil(speed).min(HOP);
        let mut start = self.at;
        let old = self.tail.filter(|t| *t + HOP <= self.input.len());
        // When playing at 1x read the original waveform with no processing.
        if speed != 100
            && left >= 2 * HOP
            && let Some(prev) = old
        {
            start = best_match(&self.input, prev, self.at);
        }
        let count = size.min(self.input.len() - start);
        self.frame[..count].copy_from_slice(&self.input[start..start + count]);
        if let Some(prev) = old
            && prev != start
        {
            for i in 0..count {
                let w = (i + 1) as f32 / HOP as f32;
                self.frame[i] = self.input[prev + i] * (1. - w) + self.frame[i] * w;
            }
        }
        self.tail = Some(start + HOP);
        self.next = 0;
        self.end = count;
        self.at = (self.at + HOP * speed / 100).min(self.input.len());
        self.ctl.source_pos.store(self.at, Ordering::Relaxed);
        true
    }
}
// Find a matching phase near the nominal source position. Subsample the
// correlation, then refine only a small neighborhood. No audio-thread allocation.
fn best_match(wav: &[f32], previous: usize, at: usize) -> usize {
    let lo = at.saturating_sub(SEARCH);
    let hi = (at + SEARCH).min(wav.len() - HOP);
    let (mut best, mut best_score) = (at, 0.0);
    let mut consider = |candidate: usize| {
        let (mut sum, mut energy) = (0.0, 1e-8);
        for i in (0..HOP).step_by(6) {
            let v = wav[candidate + i];
            sum += wav[previous + i] * v;
            energy += v * v;
        }
        let distance = at.abs_diff(candidate) as f32 / SEARCH as f32;
        let score = sum / energy.sqrt() * (1. - 0.03 * distance);
        if score > best_score {
            best_score = score;
            best = candidate;
        }
        best
    };
    let mut coarse = consider(at);
    for p in (lo..=hi).step_by(8) {
        coarse = consider(p);
    }
    let mut refined = coarse;
    for p in coarse.saturating_sub(7).max(lo)..=(coarse + 7).min(hi) {
        refined = consider(p);
    }
    refined
}
impl Iterator for Speech {
    type Item = f32;
    fn next(&mut self) -> Option<f32> {
        if self.next == self.end && !self.block() {
            return None;
        }
        self.next += 1;
        Some(self.frame[self.next - 1])
    }
}
impl Source for Speech {
    fn current_span_len(&self) -> Option<usize> {
        None
    }
    fn channels(&self) -> u16 {
        1
    }
    fn sample_rate(&self) -> u32 {
        RATE as u32
    }
    fn total_duration(&self) -> Option<Duration> {
        Some(Duration::from_secs_f64(
            self.input.len() as f64 / RATE as f64,
        ))
    }
    fn try_seek(&mut self, position: Duration) -> Result<(), rodio::source::SeekError> {
        self.at = ((position.as_secs_f64() * RATE as f64).round() as usize).min(self.input.len());
        self.next = 0;
        self.end = 0;
        self.tail = None;
        self.ctl.source_pos.store(self.at, Ordering::Relaxed);
        Ok(())
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn original_timeline_and_seek() {
        let input: Vec<_> = (0..2 * RATE).map(|p| p as f32 / RATE as f32).collect();
        let (mut audio, control) = Speech::new(input.clone());
        assert_eq!(audio.by_ref().take(4000).collect::<Vec<_>>(), input[..4000]);
        control.cycle(true);
        assert_eq!(control.label(), "0.75×");
        audio.try_seek(Duration::from_secs(1)).unwrap();
        assert_eq!(control.position(), Duration::from_secs(1));
        assert_eq!(audio.next(), Some(1.));
        audio.try_seek(Duration::MAX).unwrap();
        assert_eq!(audio.next(), None);
        assert_eq!(control.position(), Duration::from_secs(2));
    }
    #[test]
    fn voice_remains_at_the_same_pitch() {
        let input: Vec<_> = (0..RATE * 2)
            .map(|n| (std::f32::consts::TAU * 173. * n as f32 / RATE as f32).sin())
            .collect();
        for (index, speed) in SPEEDS.iter().enumerate() {
            let (audio, control) = Speech::new(input.clone());
            for _ in 0..index {
                control.cycle(false);
            }
            let samples: Vec<_> = audio.collect();
            let cycles = samples
                .windows(2)
                .filter(|p| p[0] <= 0. && p[1] > 0.)
                .count();
            let hz = cycles as f32 * RATE as f32 / samples.len() as f32;
            assert!(samples.len().abs_diff(input.len() * 100 / speed) <= HOP);
            assert!((hz - 173.).abs() < 3.0, "{speed}% -> {hz}");
            assert_eq!(control.position(), Duration::from_secs(2));
        }
    }
}
