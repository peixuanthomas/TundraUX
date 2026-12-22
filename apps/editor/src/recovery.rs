use std::time::{Duration, Instant};

pub const IDLE: Duration = Duration::from_secs(2);
pub const INTERVAL: Duration = Duration::from_secs(10);

pub fn deadline(
    dirty: Instant,
    last_write: Option<Instant>,
    retry_after: Option<Instant>,
) -> Instant {
    let mut at = dirty + IDLE;
    if let Some(last) = last_write {
        at = at.max(last + INTERVAL);
    }
    if let Some(retry) = retry_after {
        at = at.max(retry);
    }
    at
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recovery_waits_for_idle_the_write_interval_and_any_later_retry() {
        let now = Instant::now();
        let at = |seconds| now + Duration::from_secs(seconds);
        assert_eq!(deadline(now, None, None), at(2));
        assert_eq!(deadline(at(3), Some(now), None), at(10));
        assert_eq!(deadline(at(3), Some(now), Some(at(15))), at(15));
        assert_eq!(deadline(at(14), Some(now), Some(at(15))), at(16));
    }
}
