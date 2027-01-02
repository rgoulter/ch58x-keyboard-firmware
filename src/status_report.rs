//! Version 1 of the read-only USB HID status feature report.
use core::ops::Range;

use crate::diagnostics::Snapshot;

/// Length of the unnumbered HID feature report, excluding the report ID.
pub const REPORT_SIZE: usize = 32;

const MAGIC: [u8; 2] = *b"WB";
const VERSION: u8 = 1;
const INTERVAL_STATUS_SUPPORTED: u8 = 1;

// Wire layout; the Linux hidraw decoder relies on these offsets.
const HEADER: Range<usize> = 0..4;
const ADV_STATUS: usize = 4;
const START_STATUS: usize = 5;
const INTERVAL_STATUS: usize = 6;
const CAPABILITIES: usize = 7;
const GAP_RAW: Range<usize> = 8..12;
const GAP_DETAIL: Range<usize> = 12..14;
const PAIR_DETAIL: Range<usize> = 14..16;
const PUMPS: Range<usize> = 16..20;
const GAP_SEEN: Range<usize> = 20..24;
const GAP_COUNT: Range<usize> = 24..28;
const PASSKEY_REQUESTS: Range<usize> = 28..32;

/// Encode the version-1 wire format independently of the live counters.
pub fn encode(snapshot: Snapshot) -> [u8; REPORT_SIZE] {
    let mut out = [0; REPORT_SIZE];

    out[HEADER].copy_from_slice(&[MAGIC[0], MAGIC[1], VERSION, snapshot.flags]);
    out[ADV_STATUS] = snapshot.adv_status;
    out[START_STATUS] = snapshot.start_status;
    out[INTERVAL_STATUS] = snapshot.interval_status;
    out[CAPABILITIES] = INTERVAL_STATUS_SUPPORTED;

    out[GAP_RAW].copy_from_slice(&snapshot.gap_raw.to_le_bytes());
    out[GAP_DETAIL].copy_from_slice(&[snapshot.gap_opcode, snapshot.gap_status]);
    out[PAIR_DETAIL].copy_from_slice(&[snapshot.pair_state, snapshot.pair_status]);

    out[PUMPS].copy_from_slice(&snapshot.pumps.to_le_bytes());
    out[GAP_SEEN].copy_from_slice(&snapshot.gap_seen.to_le_bytes());
    out[GAP_COUNT].copy_from_slice(&snapshot.gap_count.to_le_bytes());
    out[PASSKEY_REQUESTS].copy_from_slice(&snapshot.passkey_requests.to_le_bytes());

    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn report_encoding_matches_version_one_wire_layout() {
        // assemble: distinct bytes make field swaps and endian changes visible.
        let snapshot = Snapshot {
            flags: 0x1f,
            adv_status: 0x02,
            start_status: 0x03,
            interval_status: 0x04,
            gap_raw: 0x0807_0605,
            gap_opcode: 0x09,
            gap_status: 0x0a,
            pair_state: 0x0b,
            pair_status: 0x0c,
            pumps: 0x100f_0e0d,
            gap_seen: 0x1413_1211,
            gap_count: 0x1817_1615,
            passkey_requests: 0x1c1b_1a19,
        };

        // act:
        let report = encode(snapshot);

        // assert:
        assert_eq!(
            report,
            [
                b'W', b'B', 0x01, 0x1f, // Header
                0x02, 0x03, 0x04, 0x01, // Startup and capabilities
                0x05, 0x06, 0x07, 0x08, // GAP state
                0x09, 0x0a, 0x0b, 0x0c, // GAP and pair details
                0x0d, 0x0e, 0x0f, 0x10, // Pumps
                0x11, 0x12, 0x13, 0x14, // GAP kinds seen
                0x15, 0x16, 0x17, 0x18, // GAP events
                0x19, 0x1a, 0x1b, 0x1c, // Passkey requests
            ]
        );
    }
}
