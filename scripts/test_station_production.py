"""Station recorder tests. Enable the real local binaries with OPENWEBHMI_TEST_STATION=1."""
import csv
import os
from pathlib import Path
import sqlite3
import tempfile
import unittest
from unittest.mock import patch

import station_production as station


class ProductionTests(unittest.TestCase):
    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.folder = Path(folder.name)
        self.db = self.folder / "station.sqlite"
        self.connection = sqlite3.connect(self.db)
        self.addCleanup(self.connection.close)
        self.recorder = station.Recorder(self.connection, "shift-a")

    def sample(self, count=9, accepted=9, result="Pass", bad="", part=None):
        values = dict(total=count, passed=accepted, failed=count-accepted,
                      part=part or f"AC-{count:06}", result=result)
        for key, value in values.items():
            self.recorder.update(dict(kind="tag.update", path="cell/"+key,
                                      quality="bad" if key == bad else "good",
                                      value={"value": value}))

    def rows(self):
        return self.connection.execute("SELECT cycle, result FROM cycles ORDER BY cycle").fetchall()

    def test_web_archive_has_actual_rows_and_gaps(self):
        self.assertEqual(station.archive(self.db, "shift-a")["count"], 0)
        for _ in range(2):
            self.sample()
        for _ in range(2):
            self.sample(11, 10, "Reject")
        saved = station.archive(self.db, "shift-a")
        self.assertEqual((saved["count"], saved["passes"], saved["missing"]), (2, 1, 1))
        self.assertEqual([row["part"] for row in saved["rows"]], ["AC-000011", "AC-000009"])
        self.assertEqual(station.archive(self.db, "other")["rows"], [])

    def test_alarm_history_is_bounded_station_only_and_read_only(self):
        missing = self.folder / "absent.sqlite"
        with self.assertRaises(sqlite3.OperationalError):
            station.alarm_history(missing)
        self.assertFalse(missing.exists())
        self.connection.execute("CREATE TABLE alarm_journal(alarm_id, ts_ms, from_state, to_state, who, note)")
        self.assertEqual(station.alarm_history(self.db)["rows"], [])
        self.connection.executemany(
            "INSERT INTO alarm_journal VALUES (?, ?, 'active', 'acked', 'operator', ?)",
            [("station01-jam", 1000, str(i)) for i in range(101)]
            + [("station01-low-air", 1100, "last"), ("other", 1200, "private")])
        self.connection.commit()
        rows = station.alarm_history(self.db)["rows"]
        self.assertEqual(len(rows), 100)
        self.assertEqual(rows[0]["alarm_id"], "station01-low-air")
        self.assertEqual(rows[1]["note"], "100")
        self.assertEqual(rows[-1]["note"], "2")

    def test_mixed_scans_and_reconnect(self):
        self.sample()
        self.sample(bad="part")
        self.sample(part="AC-000008")
        self.sample(part="=BAD")
        self.assertEqual(self.rows(), [])
        self.sample()
        self.sample()
        self.sample(10)
        self.sample(10, result="Reject")
        self.sample(10, result="Reject")
        self.recorder = station.Recorder(self.connection, "shift-a")
        self.sample(10, result="Reject")
        self.sample(10, result="Reject")
        self.assertEqual(self.rows(), [(9, "Pass"), (10, "Reject")])

    def test_reset_requires_another_run(self):
        self.sample()
        self.sample()
        with self.assertRaisesRegex(ValueError, "run"):
            self.sample(1, 1)
            self.sample(1, 1)
        self.recorder = station.Recorder(self.connection, "shift-b")
        self.sample(1, 1)
        self.sample(1, 1)
        self.assertEqual(len(self.rows()), 2)

    def test_export_cannot_overwrite_database(self):
        self.sample()
        self.sample()
        alias = self.folder / "cycles.csv"
        alias.hardlink_to(self.db)
        with self.assertRaisesRegex(ValueError, "database"):
            station.report(self.db, self.folder, "shift-a")

    def test_retry_after_disconnect(self):
        with patch.object(station, "login") as login, patch.object(station.threading, "Event") as event:
            login.side_effect = [ConnectionError(), ValueError("denied")]
            with self.assertRaisesRegex(ValueError, "denied"):
                station.collect(self.db, "shift-a", 0, "viewer", "", once=False)
            self.assertEqual(login.call_count, 2)
            event.return_value.wait.assert_called_once()

    def test_reports_exclude_missed_cycles_and_other_runs(self):
        self.sample()
        self.sample()
        self.sample(12, 11)
        self.sample(12, 11)
        self.recorder = station.Recorder(self.connection, "shift-b")
        self.sample(1, 1)
        self.sample(1, 1)
        station.report(self.db, self.folder, "shift-a")
        with (self.folder / "cycles.csv").open(newline="") as stream:
            self.assertEqual([row["cycle"] for row in csv.DictReader(stream)], ["9","12"])
        pdf = (self.folder / "production.pdf").read_bytes()
        self.assertIn(b"100.0%", pdf)
        self.assertIn(b"Missing between observations: 2", pdf)
        self.assertTrue(pdf.endswith(b"%%EOF\n"))

    @unittest.skipUnless(os.getenv("OPENWEBHMI_TEST_STATION") == "1", "requires debug binaries")
    def test_authenticated_loopback(self):
        out = self.folder / "demo"
        station.demo(out, station.BIN_DIR)
        result = sqlite3.connect(out / "station.sqlite")
        self.addCleanup(result.close)
        self.assertEqual(result.execute("SELECT cycle, result FROM cycles ORDER BY cycle").fetchall(),
                         [(9, "Pass"), (10, "Reject"), (11, "Pass")])
        self.assertIn(b"66.7%", (out / "production.pdf").read_bytes())


if __name__ == "__main__":
    unittest.main()
