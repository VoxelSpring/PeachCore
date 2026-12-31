//! Wall-clock frame intervals. This records pacing and presentation, not GPU time.
use std::time::Duration;

#[derive(Default)]
pub(crate) struct Performance {
    last: Option<Duration>,
    samples: Vec<f64>,
    elapsed: f64,
}

impl Performance {
    pub fn reset(&mut self) {
        *self = Self::default();
    }
    pub fn presented(&mut self, now: Duration) -> Option<(f64, f64)> {
        let Some(last) = self.last.replace(now) else {
            return None;
        };
        let ms = now.saturating_sub(last).as_secs_f64() * 1000.;
        self.samples.push(ms);
        self.elapsed += ms;
        if self.elapsed < 1000. {
            return None;
        }
        let fps = self.samples.len() as f64 * 1000. / self.elapsed;
        self.samples.sort_by(f64::total_cmp);
        let p95 = self.samples
            [((self.samples.len() as f64 * 0.95).ceil() as usize - 1).min(self.samples.len() - 1)];
        self.samples.clear();
        self.elapsed = 0.;
        Some((fps, p95))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn measures_presented_intervals_and_discards_pause_time() {
        let mut stats = Performance::default();
        assert!(stats.presented(Duration::ZERO).is_none());
        for frame in 1..120 {
            assert!(
                stats
                    .presented(Duration::from_nanos(frame * 1_000_000_000 / 120))
                    .is_none()
            );
        }
        let (fps, p95) = stats.presented(Duration::from_secs(1)).unwrap();
        assert!((fps - 120.).abs() < 0.001 && (p95 - 1000. / 120.).abs() < 0.001);
        stats.reset();
        assert!(stats.presented(Duration::from_secs(100)).is_none());
    }
}
