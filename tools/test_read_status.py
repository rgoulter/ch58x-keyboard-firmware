import unittest
from read_status import decode_report


class StatusTests(unittest.TestCase):
    def test_decodes_synthetic_status(self):
        # assemble: bytes from the Rust status report test.
        report = bytes([87, 66, 1, 15, 0, 0, 0, 0, 4, 0, 0, 0, 5, 0, 0, 0,
                        123, 0, 0, 0, 22, 0, 0, 0, 3, 0, 0, 0, 1, 0, 0, 0])

        # act: decode both unnumbered HID report representations.
        status = decode_report(report)
        prefixed = decode_report(b"\0" + report)

        # assert: the fields are interpreted as the firmware test expects.
        self.assertEqual(status, prefixed)
        self.assertEqual(status["gap_raw"], 4)
        self.assertEqual(status["gap_seen"], [1, 2, 4])
        self.assertEqual(status["tmos_pumps"], 123)
        self.assertEqual(status["passkey_requests"], 1)
        self.assertTrue(status["start_scheduled"])
        self.assertFalse(status["preferred_configured"])
        self.assertIsNone(status["interval_request_status"])

    def test_decodes_connection_parameters(self):
        # assemble: preferred parameters configured, interval request not yet issued.
        report = bytearray(32)
        report[:8] = bytes([87, 66, 1, 31, 0, 0, 255, 1])

        # act: decode before and after the firmware records successful submission.
        pending = decode_report(report)
        report[6] = 0
        submitted = decode_report(report)

        # assert: distinguish unsupported, pending and successful request statuses.
        self.assertTrue(pending["preferred_configured"])
        self.assertEqual(pending["interval_request_status"], 255)
        self.assertEqual(submitted["interval_request_status"], 0)

    def test_rejects_invalid_report(self):
        with self.assertRaises(ValueError):
            decode_report(bytes(32))


if __name__ == "__main__":
    unittest.main()
