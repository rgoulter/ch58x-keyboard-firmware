#!/usr/bin/env python3
"""Read the WABBLE-60 diagnostic feature report via Linux hidraw."""

import fcntl
import json
import os
from pathlib import Path
import struct
import time

# Only match the diagnostic interface, not the USB keyboard interface.
STATUS_DESCRIPTOR = bytes.fromhex(
    "06 00 ff 09 01 a1 01 09 02 15 00 26 ff 00 75 08 95 20 b1 02 c0"
)
REPORT_SIZE = 32
# HIDIOCGFEATURE on Linux: _IOC(_IOC_READ | _IOC_WRITE, 'H', 0x07, len).
HIDIOCGFEATURE = 0xC0004807 | ((REPORT_SIZE + 1) << 16)


def decode_report(raw):
    """Validate the report magic/version and return a JSON-friendly status."""
    if len(raw) == REPORT_SIZE + 1 and raw[0] == 0:
        raw = raw[1:]
    if len(raw) != REPORT_SIZE or raw[:3] != b"WB\x01":
        raise ValueError("Unexpected WABBLE diagnostic feature report")
    gap, pumps, seen, events, requests = (
        struct.unpack_from("<I", raw, offset)[0] for offset in (8, 16, 20, 24, 28)
    )
    return {
        "ble_init": bool(raw[3] & 1),
        "gap_init": bool(raw[3] & 2),
        "services": bool(raw[3] & 4),
        "start_scheduled": bool(raw[3] & 8),
        "preferred_configured": bool(raw[3] & 16),
        "interval_request_status": raw[6] if raw[7] & 1 else None,
        "adv_enable_status": raw[4],
        "start_status": raw[5],
        "gap_raw": gap,
        "gap_opcode": raw[12],
        "gap_status": raw[13],
        "pair_state": raw[14],
        "pair_status": raw[15],
        "tmos_pumps": pumps,
        "gap_seen": [n for n in range(16) if seen & (1 << n)],
        "gap_events": events,
        "passkey_requests": requests,
    }


def find_device():
    matches = []
    for entry in Path("/sys/class/hidraw").glob("hidraw*"):
        try:
            if (entry / "device/report_descriptor").read_bytes() == STATUS_DESCRIPTOR:
                matches.append(Path("/dev") / entry.name)
        except FileNotFoundError:
            continue  # Device disconnected while enumerating.
    if len(matches) != 1:
        raise RuntimeError(f"Expected one WABBLE diagnostic interface; found {matches}")
    return matches[0]


def read_status(fd):
    # For an unnumbered feature report the first ioctl byte is zero;
    # accept either kernel representation of the returned report.
    buf = bytearray(REPORT_SIZE + 1)
    count = fcntl.ioctl(fd, HIDIOCGFEATURE, buf, True)
    return decode_report(bytes(buf[:count]))


def main():
    fd = os.open(find_device(), os.O_RDONLY)
    try:
        for _ in range(2):
            print(json.dumps(read_status(fd), indent=2))
            time.sleep(1)
    finally:
        os.close(fd)


if __name__ == "__main__":
    main()
