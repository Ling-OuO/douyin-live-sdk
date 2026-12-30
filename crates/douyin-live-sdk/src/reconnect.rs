use std::time::Duration;

#[derive(Debug, Clone)]
pub struct ReconnectPolicy {
    pub base_delay: Duration,
    pub max_delay: Duration,
    /// Zero means retry without a fixed attempt limit.
    pub max_attempts: u32,
    pub stable_reset_after: Duration,
    pub jitter_ratio: f64,
}

impl Default for ReconnectPolicy {
    fn default() -> Self {
        Self {
            base_delay: Duration::from_secs(3),
            max_delay: Duration::from_secs(60),
            max_attempts: 0,
            stable_reset_after: Duration::from_secs(60),
            jitter_ratio: 0.20,
        }
    }
}

impl ReconnectPolicy {
    pub fn delay_for(&self, attempt: u32) -> Option<Duration> {
        if self.max_attempts > 0 && attempt >= self.max_attempts {
            return None;
        }
        let exponent = attempt.min(20);
        let multiplier = 1_u32 << exponent;
        let base_ms = self.base_delay.as_millis().min(u128::from(u32::MAX)) as u32;
        let capped_ms = base_ms
            .saturating_mul(multiplier)
            .min(self.max_delay.as_millis() as u32);
        let jitter = if self.jitter_ratio <= 0.0 {
            0.0
        } else {
            fastrand::f64() * self.jitter_ratio.clamp(0.0, 1.0)
        };
        let factor = 1.0 + jitter;
        let jittered = (f64::from(capped_ms) * factor)
            .min(self.max_delay.as_millis() as f64)
            .round() as u64;
        Some(Duration::from_millis(jittered))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exponential_backoff_is_capped() {
        let policy = ReconnectPolicy {
            base_delay: Duration::from_secs(1),
            max_delay: Duration::from_secs(5),
            max_attempts: 0,
            stable_reset_after: Duration::from_secs(60),
            jitter_ratio: 0.0,
        };
        assert_eq!(policy.delay_for(0), Some(Duration::from_secs(1)));
        assert_eq!(policy.delay_for(2), Some(Duration::from_secs(4)));
        assert_eq!(policy.delay_for(3), Some(Duration::from_secs(5)));
    }

    #[test]
    fn max_attempts_terminates() {
        let policy = ReconnectPolicy {
            max_attempts: 2,
            jitter_ratio: 0.0,
            ..Default::default()
        };
        assert!(policy.delay_for(0).is_some());
        assert!(policy.delay_for(1).is_some());
        assert!(policy.delay_for(2).is_none());
    }
}
