//! Render deadlines are independent of the fixed simulation clock.
use std::time::Duration;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum FrameRate {
    Fps60,
    #[default]
    Fps120,
}

impl FrameRate {
    pub fn fps(self) -> u32 {
        match self {
            Self::Fps60 => 60,
            Self::Fps120 => 120,
        }
    }
}

#[derive(Default)]
pub(crate) struct FramePacer {
    origin: Duration,
    next: u64,
    rate: FrameRate,
}

impl FramePacer {
    pub fn reset(&mut self, now: Duration, rate: FrameRate) {
        self.origin = now;
        self.next = 0;
        self.rate = rate;
    }

    pub fn deadline(&self) -> Duration {
        let hz = u64::from(self.rate.fps());
        self.origin
            + Duration::from_secs(self.next / hz)
            + Duration::from_nanos(((self.next % hz) * 1_000_000_000).div_ceil(hz))
    }

    pub fn ready(&self, now: Duration) -> bool {
        now >= self.deadline()
    }

    pub fn start(&mut self, now: Duration, rate: FrameRate) {
        if self.rate != rate {
            self.reset(now, rate);
        }
        // Keep the phase of the frame starts. Rendering time is not an added sleep,
        // and a slow frame skips expired deadlines instead of drawing a burst.
        let elapsed = now.saturating_sub(self.origin);
        self.next = (elapsed.as_nanos() * u128::from(rate.fps()) / 1_000_000_000)
            .min(u128::from(u64::MAX - 1)) as u64
            + 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn deadlines_keep_exact_phase_at_both_rates_without_render_time_drift() {
        for rate in [FrameRate::Fps60, FrameRate::Fps120] {
            let mut pacer = FramePacer::default();
            pacer.reset(Duration::ZERO, rate);
            for _ in 0..rate.fps() {
                let now = pacer.deadline();
                assert!(pacer.ready(now));
                pacer.start(now, rate);
                assert!(!pacer.ready(now + Duration::from_millis(3)));
            }
            assert_eq!(pacer.deadline(), Duration::from_secs(1));
        }
    }

    #[test]
    fn stalls_and_rate_changes_do_not_replay_expired_frames() {
        let mut pacer = FramePacer::default();
        pacer.start(Duration::from_millis(503), FrameRate::Fps120);
        assert_eq!(pacer.deadline(), Duration::from_nanos(508_333_334));
        pacer.reset(Duration::from_secs(10), FrameRate::Fps60);
        pacer.start(Duration::from_secs(10), FrameRate::Fps60);
        assert_eq!(pacer.deadline(), Duration::from_nanos(10_016_666_667));
        pacer.start(Duration::from_secs(11), FrameRate::Fps120);
        assert_eq!(pacer.deadline(), Duration::from_nanos(11_008_333_334));
    }
}
