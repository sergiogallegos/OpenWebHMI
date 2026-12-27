"""Offline evidence checks for the transfer station."""
import csv
from pathlib import Path
import tempfile
import unittest

from pump_station import daily_report


class DailyReportTests(unittest.TestCase):
    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.destination = Path(folder.name) / "daily.csv"
        self.trace = {"revision": "test", "samples": [
            {"minute": minute, "litres": 20 if minute <= 60 else 0,
             "active": 1 if minute <= 60 else None, "pressure_kpa": 460 if minute == 20 else 80,
             "alarm": minute == 20} for minute in range(1, 1441)]}

    def test_counts_intervals_once(self):
        daily_report(self.trace, "test", self.destination)
        with self.destination.open(newline="", encoding="utf-8") as stream:
            row, = csv.DictReader(stream)
        self.assertEqual(list(row.values()), ["test", "1", "1200", "460", "1", "0", "60", "0"])
        with self.assertRaises(FileExistsError):
            daily_report(self.trace, "test", self.destination)

    def test_rejects_mixed_missing_and_invalid_samples(self):
        with self.assertRaises(ValueError):
            daily_report(self.trace, "other", self.destination)
        for key, value in (("minute", 2), ("litres", -1), ("active", 3), ("pressure_kpa", float("nan")),
                           ("alarm", "no")):
            sample = self.trace["samples"][0]
            previous = sample[key]
            sample[key] = value
            with self.assertRaises(ValueError, msg=key):
                daily_report(self.trace, "test", self.destination)
            self.assertFalse(self.destination.exists())
            sample[key] = previous
        self.trace["samples"].pop()
        with self.assertRaises(ValueError):
            daily_report(self.trace, "test", self.destination)


if __name__ == "__main__":
    unittest.main()
