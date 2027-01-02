//! BLE startup and event telemetry; never records addresses, key events or passkeys.
use core::sync::atomic::Ordering::Relaxed;
use core::sync::atomic::{AtomicU32, AtomicU8};

pub const BLE_INIT: u8 = 1 << 0;
pub const GAP_INIT: u8 = 1 << 1;
pub const SERVICES: u8 = 1 << 2;
pub const START_SCHEDULED: u8 = 1 << 3;
pub const PREFERRED_CONFIGURED: u8 = 1 << 4;

/// Status byte used when no event has been recorded yet.
pub const STATUS_NOT_RECORDED: u8 = 0xff;
const GAP_KIND_MASK: u32 = 0x0f;

/// Telemetry sampled for a status response, without USB-specific encoding.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Snapshot {
    /// Startup milestones reached, as a bitmask.
    pub flags: u8,
    /// Last advertising-enable status, or `STATUS_NOT_RECORDED`.
    pub adv_status: u8,
    /// Peripheral startup status, or `STATUS_NOT_RECORDED`.
    pub start_status: u8,
    /// Last connection-interval request status, or `STATUS_NOT_RECORDED`.
    pub interval_status: u8,

    /// Most recent raw GAP role state.
    pub gap_raw: u32,
    /// Most recent GAP event opcode, or `STATUS_NOT_RECORDED`.
    pub gap_opcode: u8,
    /// Most recent GAP event status, or `STATUS_NOT_RECORDED`.
    pub gap_status: u8,

    /// Most recent bond-manager pair state, or `STATUS_NOT_RECORDED`.
    pub pair_state: u8,
    /// Most recent pairing status, or `STATUS_NOT_RECORDED`.
    pub pair_status: u8,

    /// Number of TMOS loop iterations, sampled by the foreground loop.
    pub pumps: u32,
    /// Bitmask of GAP role-state kinds seen (low four bits of the raw state).
    pub gap_seen: u32,
    /// Number of GAP state-change callbacks.
    pub gap_count: u32,
    /// Number of passkey requests, never the passkeys themselves.
    pub passkey_requests: u32,
}

/// Atomic telemetry shared by the BLE callbacks, foreground loop and USB ISR.
pub struct Diagnostics {
    flags: AtomicU8,
    adv_status: AtomicU8,
    start_status: AtomicU8,
    interval_status: AtomicU8,

    gap_raw: AtomicU32,
    gap_detail: AtomicU32,
    pair: AtomicU32,

    pumps: AtomicU32,
    gap_seen: AtomicU32,
    gap_count: AtomicU32,
    passkey_requests: AtomicU32,
}

/// Firmware-wide telemetry; tests use independent instances.
pub static DIAGNOSTICS: Diagnostics = Diagnostics::new();

impl Diagnostics {
    const fn new() -> Self {
        let unrecorded_pair = u16::from_le_bytes([STATUS_NOT_RECORDED; 2]) as u32;

        Self {
            flags: AtomicU8::new(0),
            adv_status: AtomicU8::new(STATUS_NOT_RECORDED),
            start_status: AtomicU8::new(STATUS_NOT_RECORDED),
            interval_status: AtomicU8::new(STATUS_NOT_RECORDED),

            gap_raw: AtomicU32::new(0),
            gap_detail: AtomicU32::new(unrecorded_pair),
            pair: AtomicU32::new(unrecorded_pair),

            pumps: AtomicU32::new(0),
            gap_seen: AtomicU32::new(0),
            gap_count: AtomicU32::new(0),
            passkey_requests: AtomicU32::new(0),
        }
    }

    pub fn reached(&self, flag: u8) {
        self.flags.fetch_or(flag, Relaxed);
    }

    pub fn adv_status(&self, status: u8) {
        self.adv_status.store(status, Relaxed);
    }

    pub fn start_status(&self, status: u8) {
        self.start_status.store(status, Relaxed);
    }

    pub fn interval_status(&self, status: u8) {
        self.interval_status.store(status, Relaxed);
    }

    pub fn pumps(&self, n: u32) {
        self.pumps.store(n, Relaxed);
    }

    pub fn passkey_requested(&self) {
        self.passkey_requests.fetch_add(1, Relaxed);
    }

    pub fn pair(&self, state: u8, status: u8) {
        self.pair.store(u32::from(u16::from_le_bytes([state, status])), Relaxed);
    }

    pub fn gap(&self, raw: u32, opcode: u8, status: u8) {
        // One-shot, small nonblocking work; the USB ISR sees a consistent event tuple.
        #[cfg(not(test))]
        critical_section::with(|_| self.record_gap(raw, opcode, status));

        #[cfg(test)]
        self.record_gap(raw, opcode, status);
    }

    fn record_gap(&self, raw: u32, opcode: u8, status: u8) {
        self.gap_raw.store(raw, Relaxed);
        self.gap_detail
            .store(u32::from(u16::from_le_bytes([opcode, status])), Relaxed);
        self.gap_seen.fetch_or(1 << (raw & GAP_KIND_MASK), Relaxed);
        self.gap_count.fetch_add(1, Relaxed);
    }

    pub fn snapshot(&self) -> Snapshot {
        let flags = self.flags.load(Relaxed);
        let adv_status = self.adv_status.load(Relaxed);
        let start_status = self.start_status.load(Relaxed);
        let interval_status = self.interval_status.load(Relaxed);
        let gap_raw = self.gap_raw.load(Relaxed);
        let [gap_opcode, gap_status] = (self.gap_detail.load(Relaxed) as u16).to_le_bytes();
        let [pair_state, pair_status] = (self.pair.load(Relaxed) as u16).to_le_bytes();

        Snapshot {
            flags,
            adv_status,
            start_status,
            interval_status,
            gap_raw,
            gap_opcode,
            gap_status,
            pair_state,
            pair_status,
            pumps: self.pumps.load(Relaxed),
            gap_seen: self.gap_seen.load(Relaxed),
            gap_count: self.gap_count.load(Relaxed),
            passkey_requests: self.passkey_requests.load(Relaxed),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn initial_snapshot_has_unrecorded_statuses_and_zero_counts() {
        // assemble:
        let diagnostics = Diagnostics::new();

        // act:
        let snapshot = diagnostics.snapshot();

        // assert:
        assert_eq!(
            snapshot,
            Snapshot {
                flags: 0,
                adv_status: 0xff,
                start_status: 0xff,
                interval_status: 0xff,
                gap_raw: 0,
                gap_opcode: 0xff,
                gap_status: 0xff,
                pair_state: 0xff,
                pair_status: 0xff,
                pumps: 0,
                gap_seen: 0,
                gap_count: 0,
                passkey_requests: 0,
            }
        );
    }

    #[test]
    fn snapshot_records_milestones_and_events() {
        // assemble:
        let diagnostics = Diagnostics::new();

        // act:
        diagnostics.reached(BLE_INIT | GAP_INIT | SERVICES | START_SCHEDULED);
        diagnostics.reached(PREFERRED_CONFIGURED);
        diagnostics.adv_status(0);
        diagnostics.start_status(0);
        diagnostics.interval_status(7);
        diagnostics.gap(1, 0, 0);
        diagnostics.gap(2, 3, 0);
        diagnostics.gap(0x1234, 5, 6);
        diagnostics.pair(8, 9);
        diagnostics.passkey_requested();
        diagnostics.pumps(123);

        let snapshot = diagnostics.snapshot();

        // assert:
        assert_eq!(
            snapshot,
            Snapshot {
                flags: 31,
                adv_status: 0,
                start_status: 0,
                interval_status: 7,
                gap_raw: 0x1234,
                gap_opcode: 5,
                gap_status: 6,
                pair_state: 8,
                pair_status: 9,
                pumps: 123,
                gap_seen: (1 << 1) | (1 << 2) | (1 << 4),
                gap_count: 3,
                passkey_requests: 1,
            }
        );
    }
}
