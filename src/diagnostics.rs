//! Read-only status report; never includes addresses, key events or passkeys.
use core::sync::atomic::Ordering::Relaxed;
use core::sync::atomic::{AtomicU32, AtomicU8};

pub const REPORT_SIZE: usize = 32;
pub const BLE_INIT: u8 = 1;
pub const GAP_INIT: u8 = 2;
pub const SERVICES: u8 = 4;
pub const START_SCHEDULED: u8 = 8;
#[cfg(feature = "dual-mode-wabble60-preferred-conn")]
pub const PREFERRED_CONFIGURED: u8 = 16;

static FLAGS: AtomicU8 = AtomicU8::new(0);
static ADV_STATUS: AtomicU8 = AtomicU8::new(0xff);
static START_STATUS: AtomicU8 = AtomicU8::new(0xff);
#[cfg(feature = "dual-mode-wabble60-fast-conn")]
static INTERVAL_STATUS: AtomicU8 = AtomicU8::new(0xff);
static GAP_RAW: AtomicU32 = AtomicU32::new(0);
static GAP_DETAIL: AtomicU32 = AtomicU32::new(0xffff);
static PAIR: AtomicU32 = AtomicU32::new(0xffff);
static PUMPS: AtomicU32 = AtomicU32::new(0);
static SEEN: AtomicU32 = AtomicU32::new(0);
static GAP_COUNT: AtomicU32 = AtomicU32::new(0);
static REQUESTS: AtomicU32 = AtomicU32::new(0);

pub fn reached(flag: u8) {
    FLAGS.fetch_or(flag, Relaxed);
}
pub fn adv_status(status: u8) {
    ADV_STATUS.store(status, Relaxed);
}
pub fn start_status(status: u8) {
    START_STATUS.store(status, Relaxed);
}
#[cfg(feature = "dual-mode-wabble60-fast-conn")]
pub fn interval_status(status: u8) {
    INTERVAL_STATUS.store(status, Relaxed);
}
pub fn pumps(n: u32) {
    PUMPS.store(n, Relaxed);
}
pub fn request() {
    REQUESTS.fetch_add(1, Relaxed);
}
pub fn pair(state: u8, status: u8) {
    PAIR.store(u32::from(state) | (u32::from(status) << 8), Relaxed);
}
pub fn gap(raw: u32, opcode: u8, status: u8) {
    // One-shot, small nonblocking work; USB receives a consistent event tuple.
    #[cfg(not(test))]
    critical_section::with(|_| record_gap(raw, opcode, status));
    #[cfg(test)]
    record_gap(raw, opcode, status);
}
fn record_gap(raw: u32, opcode: u8, status: u8) {
    GAP_RAW.store(raw, Relaxed);
    GAP_DETAIL.store(u32::from(opcode) | (u32::from(status) << 8), Relaxed);
    SEEN.fetch_or(1 << (raw & 0x0f), Relaxed);
    GAP_COUNT.fetch_add(1, Relaxed);
}

// HID class GET_REPORT(feature, ID 0) on interface 1 only.
pub fn accepts_request(request_type: u8, request: u8, value: u16, index: u16) -> bool {
    request_type == 0xa1 && request == 1 && value == 0x0300 && index == 1
}

pub fn report() -> [u8; REPORT_SIZE] {
    let mut out = [0; REPORT_SIZE];
    out[..4].copy_from_slice(&[b'W', b'B', 1, FLAGS.load(Relaxed)]);
    out[4] = ADV_STATUS.load(Relaxed);
    out[5] = START_STATUS.load(Relaxed);
    #[cfg(feature = "dual-mode-wabble60-fast-conn")]
    {
        out[6] = INTERVAL_STATUS.load(Relaxed);
        out[7] = 1; // Interval status is supported.
    }
    out[8..12].copy_from_slice(&GAP_RAW.load(Relaxed).to_le_bytes());
    out[12..14].copy_from_slice(&GAP_DETAIL.load(Relaxed).to_le_bytes()[..2]);
    out[14..16].copy_from_slice(&PAIR.load(Relaxed).to_le_bytes()[..2]);
    out[16..20].copy_from_slice(&PUMPS.load(Relaxed).to_le_bytes());
    out[20..24].copy_from_slice(&SEEN.load(Relaxed).to_le_bytes());
    out[24..28].copy_from_slice(&GAP_COUNT.load(Relaxed).to_le_bytes());
    out[28..32].copy_from_slice(&REQUESTS.load(Relaxed).to_le_bytes());
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_feature_get_and_status_fields() {
        // assemble: accept only the vendor HID interface's feature report.
        assert!(accepts_request(0xa1, 1, 0x0300, 1));
        assert!(!accepts_request(0xa1, 1, 0x0300, 0));
        assert!(!accepts_request(0x21, 9, 0x0300, 1));
        // act: record a simulated startup, GAP transitions and one passkey request.
        reached(BLE_INIT | GAP_INIT | SERVICES | START_SCHEDULED);
        adv_status(0);
        start_status(0);
        gap(1, 0, 0);
        gap(2, 3, 0);
        gap(4, 5, 0);
        pair(0, 0);
        request();
        pumps(123);
        let out = report();
        // assert: report encodes milestones and counts, never the passkey.
        assert_eq!(&out[..6], &[b'W', b'B', 1, 15, 0, 0]);
        #[cfg(not(feature = "dual-mode-wabble60-fast-conn"))]
        assert_eq!(&out[6..8], &[0, 0]);
        #[cfg(feature = "dual-mode-wabble60-fast-conn")]
        {
            assert_eq!(&out[6..8], &[255, 1]);
            interval_status(0);
            assert_eq!(&report()[6..8], &[0, 1]);
        }
        #[cfg(feature = "dual-mode-wabble60-preferred-conn")]
        {
            reached(PREFERRED_CONFIGURED);
            assert_eq!(report()[3], 31);
        }
        assert_eq!(&out[8..16], &[4, 0, 0, 0, 5, 0, 0, 0]);
        assert_eq!(&out[16..], &[123, 0, 0, 0, 22, 0, 0, 0, 3, 0, 0, 0, 1, 0, 0, 0]);
    }
}
