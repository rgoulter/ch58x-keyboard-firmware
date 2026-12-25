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

    def test_rejects_invalid_report(self):
        with self.assertRaises(ValueError):
            decode_report(bytes(32))


if __name__ == "__main__":
    unittest.main()
