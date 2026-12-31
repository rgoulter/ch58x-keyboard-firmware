"""Checks of the Nickel matrix and physical passkey contract."""

import pathlib
import subprocess
import tempfile
import unittest


ROOT = pathlib.Path(__file__).resolve().parent.parent
BOARD = (ROOT / "tests/alternate-board.ncl").read_text()
MINIMAL = (ROOT / "tests/minimal-board.ncl").read_text()


class BoardCodegenTests(unittest.TestCase):
    def generate(self, source):
        with tempfile.TemporaryDirectory() as directory:
            path = pathlib.Path(directory) / "board.ncl"
            path.write_text(source)
            return subprocess.run(
                [
                    "nickel", "export",
                    "--import-path", "ncl",
                    "--format", "text",
                    "--field", "board_rs",
                    "ncl/board-codegen.ncl", str(path),
                ],
                cwd=ROOT, capture_output=True, text=True,
            )

    def test_optional_passkey_keys(self):
        board = BOARD.replace("    backspace = 11,\n", "").replace("    escape = 12,\n", "")
        result = self.generate(board)
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertIn("BACKSPACE: Option<u16> = None", result.stdout)
        self.assertIn("ESCAPE: Option<u16> = None", result.stdout)

    def test_function_mapping_matches_explicit_table(self):
        table_board = """{
          cols = ["PA4", "PA5", "PA10"],
          rows = ["PA8", "PA9", "PB4", "PB7"],
          key_indices = [[0, 1, 2, 3], [4, 5, 6, 7], [8, 9, 10, null]],
          passkey = {
            digits = [0, 1, 2, 3, 4, 5, 6, 7, 8, 9],
            enter = 10,
          },
        }"""
        table = self.generate(table_board)
        function = self.generate(MINIMAL)
        self.assertEqual(table.returncode, 0, table.stderr)
        self.assertEqual(function.returncode, 0, function.stderr)
        self.assertEqual(function.stdout, table.stdout)

    def test_rejects_invalid_function_mappings(self):
        cases = {
            "both mappings": MINIMAL.replace(
                "  passkey =", "  key_indices = [],\n  passkey ="),
            "neither mapping": MINIMAL.replace(
                "fun { column_index, row_index } =>\n"
                "    let key = column_index * 4 + row_index in\n"
                "    if key < 11 then 'Key key else 'NoKey", "null"),
            "not a function": MINIMAL.replace(
                "fun { column_index, row_index } =>\n"
                "    let key = column_index * 4 + row_index in\n"
                "    if key < 11 then 'Key key else 'NoKey", "17"),
            "bare numeric index": MINIMAL.replace("then 'Key key", "then key"),
            "null hole": MINIMAL.replace("else 'NoKey", "else null"),
            "duplicate indices": MINIMAL.replace("then 'Key key", "then 'Key 0"),
            "fractional index": MINIMAL.replace("then 'Key key", "then 'Key (key + 0.5)"),
            "out of range index": MINIMAL.replace("then 'Key key", "then 'Key (key + 1)"),
        }
        for label, board in cases.items():
            with self.subTest(label=label):
                result = self.generate(board)
                self.assertNotEqual(result.returncode, 0)

    def test_pin_range_boundaries(self):
        for pin in ["PA0", "PA15", "PB0", "PB23"]:
            with self.subTest(pin=pin):
                result = self.generate(BOARD.replace('"PB7"', f'"{pin}"'))
                self.assertEqual(result.returncode, 0, result.stderr)

    def test_rejects_invalid_configurations(self):
        cases = {
            "duplicate GPIO": BOARD.replace('"PB7"', '"PA4"'),
            "invalid GPIO": BOARD.replace('"PB7"', '"PB99"'),
            "invalid PA range": BOARD.replace('"PB7"', '"PA16"'),
            "invalid PB range": BOARD.replace('"PB7"', '"PB24"'),
            "wrong row count": BOARD.replace("[1, 0, null, null]", "[1, 0, null]"),
            "duplicate key": BOARD.replace("[12, 11, 10, 9]", "[12, 11, 10, 8]"),
            "out of range key": BOARD.replace("[12, 11, 10, 9]", "[13, 11, 10, 9]"),
            "fractional key": BOARD.replace("[12, 11, 10, 9]", "[12.5, 11, 10, 9]"),
            "duplicate passkey": BOARD.replace("enter = 10", "enter = 9"),
            "out of range passkey": BOARD.replace("enter = 10", "enter = 13"),
            "missing digit": BOARD.replace("1, 0]", "1]"),
        }
        for label, board in cases.items():
            with self.subTest(label=label):
                result = self.generate(board)
                self.assertNotEqual(result.returncode, 0)


if __name__ == "__main__":
    unittest.main()
