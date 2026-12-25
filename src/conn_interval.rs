//! Schedule a single connection-parameter request per encrypted link.

#[derive(Default)]
pub struct IntervalUpdate {
    epoch: Option<u32>,
    secure_since: Option<u32>,
    requested: bool,
}

impl IntervalUpdate {
    // TMOS units are 625 µs. Match the C demo's eight-second settle period,
    // but start it after encryption, including on bonded reconnect.
    const DELAY: u32 = 12_800;

    /// Return true once the current session has remained encrypted for the delay.
    /// A disconnect or new epoch cancels pending work, even if a handle is reused.
    pub fn poll(&mut self, now: u32, epoch: Option<u32>, encrypted: bool) -> bool {
        if self.epoch != epoch {
            *self = Self {
                epoch,
                ..Self::default()
            };
        }
        if epoch.is_none() || !encrypted {
            self.secure_since = None;
            return false;
        }
        if self.requested {
            return false;
        }
        let since = *self.secure_since.get_or_insert(now);
        if now.wrapping_sub(since) < Self::DELAY {
            return false;
        }
        self.requested = true;
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn waits_for_encryption_then_requests_once() {
        // assemble: a connected but unsecured link.
        let mut update = IntervalUpdate::default();
        assert!(!update.poll(0, Some(1), false));
        assert!(!update.poll(20_000, Some(1), false));

        // act: encryption starts, then the delay elapses.
        assert!(!update.poll(20_001, Some(1), true));
        assert!(!update.poll(32_800, Some(1), true));
        assert!(update.poll(32_801, Some(1), true));

        // assert: repeated polling cannot send another request.
        assert!(!update.poll(60_000, Some(1), true));
        assert!(!update.poll(60_001, Some(1), false));
        assert!(!update.poll(80_000, Some(1), true));
    }

    #[test]
    fn disconnect_cancels_pending_request_and_reconnect_rearms() {
        // assemble: a secure session that disconnects before the delay.
        let mut update = IntervalUpdate::default();
        assert!(!update.poll(10, Some(7), true));
        assert!(!update.poll(100, None, false));

        // act: a new secure session reuses the connection slot.
        assert!(!update.poll(200, Some(8), true));

        // assert: only the new session's delay matters.
        assert!(!update.poll(12_810, Some(8), true));
        assert!(update.poll(13_000, Some(8), true));
        assert!(!update.poll(13_001, Some(8), true));
    }

    #[test]
    fn timer_wraps_and_security_loss_restarts_delay() {
        // assemble: begin near the clock wrap, then lose encryption.
        let mut update = IntervalUpdate::default();
        assert!(!update.poll(u32::MAX - 10, Some(1), true));
        assert!(!update.poll(u32::MAX - 5, Some(1), false));

        // act: security returns just before wrap.
        assert!(!update.poll(u32::MAX - 2, Some(1), true));

        // assert: count the complete delay across wrap.
        assert!(!update.poll(12_796, Some(1), true));
        assert!(update.poll(12_797, Some(1), true));
    }
}
