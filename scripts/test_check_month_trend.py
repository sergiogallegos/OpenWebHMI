"""Small synthetic evidence records, without a database or timed workload."""

import io
import json
from pathlib import Path
import subprocess
import sys
import unittest

from check_month_trend import check


def maintenance(count):
    return dict(read_s=1.725, within_five_seconds=True, prune_s=0.584,
                backup_s=7.103, overlap_ms=500.0, deleted=32_768,
                before=count - 10, snapshot_rows=count, after_copy=count + 17_751,
                wal_bytes=106_382_552)


def restored(total, count):
    return dict(verified=total, restored=count, restore_s=11.759, backup_bytes=1_131_302_912)


def load(total, pending):
    return dict(published=total, max_pending_before_tick=1246, ticks_with_pending=20,
                pending_at_stop=pending, max_tick_late_ms=8.0)


def legacy_live():
    rows = []
    for rate in (2500, 5000):
        count = 5 * rate + rate // 50
        rows += [dict(scheduled_rate=rate, tags=100),
                 dict(load(rate * 60, rate // 50), publish_s=59.99, drain_ms=8.35),
                 maintenance(count), restored(rate * 60, count)]
    return rows


def mixed():
    rows = []
    total = 0
    for phase, rate, seconds in (("baseline", 2500, 120), ("burst", 5000, 60), ("recovery", 2500, 120)):
        total += rate * seconds
        rows.append(dict(load(rate * seconds, 50), phase=phase, scheduled_rate=rate, seconds=seconds,
                         pending_at_start=0 if phase == "baseline" else 25,
                         committed_at_stop=total - 50, tick_late_ms=dict(p50=1, p95=2, p99=4),
                         pending_samples=dict(p50=0, p95=0, p99=0)))
    rows += [dict(phase="recovery", read_s=5.0, within_five_seconds=True, points=16000, overlap_ms=500),
             dict(phase="baseline", read_s=2.5, within_five_seconds=True, points=16000, overlap_ms=300),
             dict(maintenance(325_100), phase="burst", points=16000)]
    for stage in ("backup", "reopen", "restore"):
        rows.append(dict(storage=stage, samples=8, sample_interval_ms=50, peak_db_bytes=1_200_000_000,
                         peak_wal_bytes=20_000_000, peak_shm_bytes=32768,
                         peak_total_bytes=2_351_335_680, min_free_bytes=21_000_000_000,
                         peak_backup_bytes=1_131_302_912))
    rows += [dict(published=total, pending_at_stop=50, drain_ms=8, publish_s=300.1,
                  recovery_ms=40, within_120_seconds=True),
             dict(restored(total, 325_100), snapshot_rows=325_100, reopen_s=0.05)]
    rows.insert(0, dict(profile="mixed", tags=100, os="windows", arch="x86_64", debug_assertions=False))
    return rows


def live():
    rows = []
    for index, rate in enumerate((2500, 5000)):
        source = mixed()
        header, phase = source[0], source[index + 1]
        header.update(profile="live")
        total = rate * 60
        snapshot = rate * 5 + 50
        phase.update(seconds=60, published=total, committed_at_stop=total - 50, pending_at_start=0)
        read = dict(maintenance(snapshot), phase=phase["phase"], points=16000)
        source[-2].update(published=total, publish_s=59.99, recovery_ms=None, within_120_seconds=None)
        source[-1].update(verified=total, restored=snapshot, snapshot_rows=snapshot)
        rows.extend([header, phase, read, *source[-5:]])
    return rows


def verify(rows, mode="mixed"):
    return check(mode, io.StringIO("".join(json.dumps(row) + "\n" for row in rows)))


class MonthTrendChecks(unittest.TestCase):
    def test_valid_profiles_and_async_reads(self):
        for name, rows, total in [("live", legacy_live(), 450_000), ("live", live(), 450_000),
                                  ("mixed", mixed(), 900_000)]:
            with self.subTest(name=name):
                result = verify(rows, name)
                self.assertEqual(result["verified"], total)
                self.assertEqual(result["misses"], [])

    def test_rejects_corrupt_live_evidence(self):
        for index, field, value in [(0, "tags", 1), (1, "published", 149_999),
                                    (2, "deleted", 0), (3, "restored", 12_551),
                                    (4, "scheduled_rate", 2500), (7, "verified", 299_999)]:
            with self.subTest(field=field), self.assertRaises(ValueError):
                rows = legacy_live()
                rows[index][field] = value
                verify(rows, "live")

    def test_missing_duplicate_or_invalid_json(self):
        for rows in [mixed()[:-1], mixed() + [mixed()[1]], mixed() + [{}], mixed()[1:]]:
            with self.assertRaises(ValueError):
                verify(rows)
        for line in ['{"published":2,"published":1}', "[]", "missing"]:
            with self.assertRaises(ValueError):
                check("mixed", [line])

    def test_inconsistent_rates_backlog_metrics_and_restore(self):
        for index, field, value in [
            (0, "scheduled_rate", 5000), (0, "pending_at_start", 1), (1, "seconds", 59),
            (1, "committed_at_stop", 0), (2, "pending_at_start", 51),
            (2, "max_tick_late_ms", 1), (2, "ticks_with_pending", 6001),
            (2, "pending_samples", dict(p50=0, p95=2000, p99=1)),
            (3, "points", 15999), (3, "read_s", float("nan")),
            (3, "within_five_seconds", 1), (4, "overlap_ms", 0),
            (5, "deleted", 32767), (5, "after_copy", 325100), (5, "before", 325101),
            (6, "samples", False), (7, "storage", "restore"), (8, "peak_total_bytes", 10),
            (9, "published", 899999), (9, "drain_ms", -1), (9, "recovery_ms", None),
            (9, "pending_at_stop", 51), (10, "verified", 900001), (10, "restored", 325099),
            (10, "snapshot_rows", 325101), (10, "backup_bytes", 0),
        ]:
            with self.subTest(index=index, field=field), self.assertRaises(ValueError):
                rows = mixed()
                rows[index + 1][field] = value
                verify(rows)

    def test_timing_misses_preserve_verified_counts(self):
        rows = mixed()
        rows[4].update(read_s=5.01, within_five_seconds=False)
        rows[10].update(recovery_ms=120_001, within_120_seconds=False)
        report = verify(rows)
        self.assertEqual(len(report["misses"]), 2)
        self.assertEqual(report["verified"], 900_000)
        rows[10].update(recovery_ms=None)
        rows[3].update(ticks_with_pending=6000, pending_samples=dict(p50=3, p95=5, p99=6))
        self.assertEqual(len(verify(rows)["misses"]), 2)

    def test_first_tick_is_immediate_but_compressed_runs_are_invalid(self):
        for mode, rows, duration in [("mixed", mixed(), 300), ("live", live(), 60),
                                     ("live", legacy_live(), 60)]:
            publication = next(row for row in rows if "publish_s" in row)
            publication["publish_s"] = duration - 0.020
            self.assertEqual(verify(rows, mode)["misses"], [])
            publication["publish_s"] = 1
            with self.subTest(mode=mode), self.assertRaisesRegex(ValueError, "publish_s"):
                verify(rows, mode)

    def test_progress_after_last_phase_and_profile_boundaries(self):
        rows = mixed()
        rows[-2]["pending_at_stop"] = 0
        self.assertEqual(verify(rows)["verified"], 900_000)
        rows[1], rows[2] = rows[2], rows[1]
        with self.assertRaises(ValueError):
            verify(rows)
        rows = live()
        rows[6].update(recovery_ms=0, within_120_seconds=True)
        with self.assertRaises(ValueError):
            verify(rows, "live")

    def test_cli_distinguishes_invalid_runs_from_missed_budgets(self):
        script = Path(__file__).with_name("check_month_trend.py")
        rows = mixed()
        for code in (0, 1, 2):
            with self.subTest(code=code):
                process = subprocess.run(
                    [sys.executable, str(script), "mixed", "-"], text=True,
                    input="".join(json.dumps(row) + "\n" for row in rows),
                    capture_output=True, check=False)
                self.assertEqual(process.returncode, code, process.stderr)
                report = json.loads(process.stdout)
                if code == 2:
                    self.assertIn("error", report)
                else:
                    self.assertEqual(report["verified"], 900_000)
                    self.assertEqual(len(report["misses"]), code)
            if code == 0:
                rows[4].update(read_s=5.01, within_five_seconds=False)
            else:
                rows.pop()


if __name__ == "__main__":
    unittest.main()
