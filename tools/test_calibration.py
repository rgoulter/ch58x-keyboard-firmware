"""Tests of the calibration input validation and preparation scripts."""
import pathlib
import shutil
import subprocess
import tempfile
import unittest


TOOLS = pathlib.Path(__file__).resolve().parent


class CalibrationTests(unittest.TestCase):
    def test_missing_archive_is_rejected(self):
        with tempfile.TemporaryDirectory() as directory:
            missing = pathlib.Path(directory) / "missing.a"
            result = subprocess.run(
                ["sh", str(TOOLS / "check-calibration.sh"), str(missing)],
                capture_output=True,
                text=True,
            )
            self.assertNotEqual(result.returncode, 0)
            self.assertIn("Calibration archive not found", result.stderr)

    def test_invalid_archive_does_not_replace_prepared_input(self):
        with tempfile.TemporaryDirectory() as directory:
            root = pathlib.Path(directory)
            tools = root / "tools"
            tools.mkdir()
            for script in ("prepare-calibration.sh", "check-calibration.sh"):
                shutil.copyfile(TOOLS / script, tools / script)
            inputs = root / "inputs"
            inputs.mkdir()
            prepared = inputs / "libch58x_clock_calibration.a"
            prepared.write_bytes(b"previous input")
            wrong = root / "wrong.a"
            wrong.write_bytes(b"not the pinned archive")

            result = subprocess.run(
                ["sh", str(tools / "prepare-calibration.sh"), str(wrong)],
                capture_output=True,
                text=True,
            )

            self.assertNotEqual(result.returncode, 0)
            self.assertIn("does not match the board-tested input", result.stderr)
            self.assertEqual(prepared.read_bytes(), b"previous input")
            self.assertEqual(list(inputs.iterdir()), [prepared])
