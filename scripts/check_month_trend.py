"""Check month_trend live or mixed JSON lines without reopening the benchmark databases.

Exit 0 for consistent evidence within the measured budgets, 1 for timing
misses, and 2 for invalid or incomplete evidence. The Rust harness checks
individual samples. These checks reconcile the independently reported counts.
"""

import argparse
import json
import math
from pathlib import Path
import sys


def require(condition, message):
    if not condition:
        raise ValueError(message)


def unique_keys(pairs):
    result = {}
    for name, value in pairs:
        require(name not in result, f"duplicate field {name}")
        result[name] = value
    return result


def number(row, field, *, integer=False, positive=False):
    value = row.get(field)
    valid = type(value) is int or (not integer and type(value) is float and math.isfinite(value))
    require(valid and value >= 0 and (not positive or value > 0), f"invalid {field}: {value!r}")
    return value


def count(row, field, expected=None):
    value = number(row, field, integer=True)
    if expected is not None:
        require(value == expected, f"{field}: expected {expected}, got {value}")
    return value


def take(rows, field, value=None):
    matches = [row for row in rows if field in row and (value is None or row[field] == value)]
    require(len(matches) == 1, f"expected one {field} {value or ''} record")
    return matches[0]


def budget(row, field, met, misses, label):
    require(row.get(field) is met, f"{label}: inconsistent {field}")
    if not met:
        misses.append(label)


def check_read(row, phase, misses):
    seconds = number(row, "read_s", positive=True)
    overlap = number(row, "overlap_ms", positive=True)
    require(overlap <= seconds * 1000, f"{phase}: read overlap exceeds duration")
    budget(row, "within_five_seconds", seconds <= 5, misses, phase + " trend")
    return seconds


def check_snapshot(work, final, total, minimum=0):
    count(work, "deleted", 8 * 4096)
    for field in ("prune_s", "backup_s"):
        require(number(work, field, positive=True) * 1000 >= work["overlap_ms"],
                f"overlap exceeds {field}")
    count(work, "wal_bytes")
    snapshot = count(work, "snapshot_rows")
    require(minimum < count(work, "before") <= snapshot < count(work, "after_copy") <= total,
            "missing recorder progress during online backup")
    count(final, "verified", total)
    count(final, "restored", snapshot)
    number(final, "restore_s", positive=True)
    number(final, "backup_bytes", integer=True, positive=True)
    return snapshot


def check_phase(row, rate, seconds, previous=0):
    count(row, "scheduled_rate", rate)
    count(row, "published", rate * seconds)
    total = previous + rate * seconds
    ticks = count(row, "ticks_with_pending")
    peak = count(row, "max_pending_before_tick")
    require(ticks <= seconds * 50 and peak <= total and bool(peak) == bool(ticks),
            "inconsistent sampled backlog")
    require(count(row, "pending_at_stop") <= total, "pending exceeds publications")
    number(row, "max_tick_late_ms")
    return total


def check_duration(publication, seconds):
    # One immediate tick, then 20 ms intervals. The stopwatch starts just
    # after interval construction, so allow one millisecond of clock precision.
    minimum = seconds - 0.020 - 0.001
    require(number(publication, "publish_s") >= minimum,
            f"publish_s below {minimum:.3f} for {seconds} seconds of scheduled ticks")


def check_legacy(rows, misses):
    require(len(rows) == 8, "live requires two four-record phases")
    phases = []
    for offset, rate in ((0, 2500), (4, 5000)):
        header, *body, final = rows[offset:offset + 4]
        count(header, "tags", 100)
        count(header, "scheduled_rate", rate)
        publication = take(body, "published")
        work = take(body, "read_s")
        require(work is not publication, "missing publication or read record")
        total = check_phase({**publication, "scheduled_rate": rate}, rate, 60)
        check_duration(publication, 60)
        number(publication, "drain_ms")
        read_s = check_read(work, str(rate), misses)
        snapshot = check_snapshot(work, final, total)
        phases.append(dict(rate=rate, verified=total, restored=snapshot, read_s=read_s))
    return dict(phases=phases, verified=sum(item["verified"] for item in phases),
                restored=sum(item["restored"] for item in phases))


def check_storage(rows, backup_bytes):
    for stage in ("backup", "restore", "reopen"):
        storage = take(rows, "storage", stage)
        require(count(storage, "samples") >= 2, f"{stage}: missing endpoint samples")
        count(storage, "sample_interval_ms", 50)
        peak = count(storage, "peak_total_bytes")
        components = [count(storage, key) for key in
                      ("peak_db_bytes", "peak_backup_bytes", "peak_wal_bytes", "peak_shm_bytes")]
        require(components[0] > 0 and components[1] >= backup_bytes, f"{stage}: missing file sizes")
        # Individual peaks may come from different observations.
        require(max(components) <= peak <= sum(components), f"{stage}: inconsistent peak storage")
        count(storage, "min_free_bytes")


def check_distribution(load, ticks):
    for field, maximum in [("pending_samples", "max_pending_before_tick"),
                           ("tick_late_ms", "max_tick_late_ms")]:
        values = load.get(field)
        require(isinstance(values, dict), f"missing {field}")
        previous = 0
        for percentile in (50, 95, 99):
            value = number(values, f"p{percentile}")
            require(previous <= value <= load[maximum], f"inconsistent {field} percentiles")
            if field == "pending_samples":
                # Nearest-rank percentiles over the exact zero/non-zero tick counts.
                zeros = ticks - load["ticks_with_pending"]
                require((value == 0) == (percentile * ticks <= 100 * zeros),
                        "backlog percentiles contradict pending tick count")
            previous = value


def check_profile(rows, mode, schedule, misses):
    header, *body, final = rows
    require(header.get("profile") == mode, f"missing {mode} header")
    count(header, "tags", 100)
    for field in ("arch", "os"):
        require(isinstance(header.get(field), str) and header[field], f"missing {field}")
    require(type(header.get("debug_assertions")) is bool, "missing build setting")
    require(len(body) == len(schedule) * 2 + 4, "unexpected workload record count")
    # Read and maintenance reports race, but the publisher runs serially.
    order = [row.get("phase") for row in body if "scheduled_rate" in row]
    require(order == [phase for phase, _, _ in schedule], "unexpected publication sequence")
    phases = []
    total = pending = 0
    maintenance = None
    for phase, rate, seconds in schedule:
        pair = [row for row in body if row.get("phase") == phase]
        require(len(pair) == 2, f"missing or duplicate {phase}")
        load = take(pair, "published")
        read = take(pair, "read_s")
        require(load is not read, f"missing {phase} read")
        if mode == "live" or phase == "burst":
            maintenance = read
            minimum = total - pending
        count(load, "seconds", seconds)
        total = check_phase(load, rate, seconds, total)
        start = count(load, "pending_at_start")
        require(start <= min(pending, load["max_pending_before_tick"]), f"{phase}: backlog grew between ticks")
        pending = load["pending_at_stop"]
        count(load, "committed_at_stop", total - pending)
        check_distribution(load, seconds * 50)
        count(read, "points", 16_000)
        read_s = check_read(read, phase, misses)
        phases.append(dict(phase=phase, scheduled_rate=rate, published=load["published"],
                           pending_at_stop=pending, read_s=read_s))

    summary = take(body, "publish_s")
    count(summary, "published", total)
    # Commits can finish between the last phase report and the pre-shutdown sample.
    require(count(summary, "pending_at_stop") <= pending, "backlog grew after publishing stopped")
    check_duration(summary, sum(seconds for _, _, seconds in schedule))
    number(summary, "drain_ms")
    require("recovery_ms" in summary and "within_120_seconds" in summary, "missing recovery fields")
    if mode == "mixed":
        recovery = take([row for row in body if "published" in row], "phase", "recovery")
        recovered = summary["recovery_ms"] is not None
        require(recovered == (recovery["ticks_with_pending"] < 120 * 50),
                "recovery contradicts sampled backlog")
        met = recovered and number(summary, "recovery_ms") <= 120_000
        budget(summary, "within_120_seconds", met, misses, "backlog recovery")
    else:
        require(summary["recovery_ms"] is None and summary["within_120_seconds"] is None,
                "live mode cannot measure recovery")

    snapshot = check_snapshot(maintenance, final, total, minimum)
    count(final, "snapshot_rows", snapshot)
    number(final, "reopen_s", positive=True)
    check_storage(body, final["backup_bytes"])
    return dict(phases=phases, verified=total, restored=snapshot, recovery_ms=summary["recovery_ms"])


def check_live(rows, misses):
    if len(rows) == 8 and "profile" not in rows[0]:
        return check_legacy(rows, misses)
    require(len(rows) == 16, "live requires two eight-record profiles")
    baseline = check_profile(rows[:8], "live", [("baseline", 2500, 60)], misses)
    burst = check_profile(rows[8:], "live", [("burst", 5000, 60)], misses)
    return dict(phases=baseline["phases"] + burst["phases"],
                verified=baseline["verified"] + burst["verified"],
                restored=baseline["restored"] + burst["restored"])


def check_mixed(rows, misses):
    require(len(rows) == 12, "mixed requires one twelve-record profile")
    schedule = [("baseline", 2500, 120), ("burst", 5000, 60), ("recovery", 2500, 120)]
    return check_profile(rows, "mixed", schedule, misses)


def check(mode, lines):
    rows = []
    for index, line in enumerate(lines, 1):
        row = json.loads(line, object_pairs_hook=unique_keys)
        require(isinstance(row, dict), f"line {index}: expected object")
        rows.append(row)
    misses = []
    result = {"live": check_live, "mixed": check_mixed}[mode](rows, misses)
    return dict(mode=mode, misses=misses, **result)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("mode", choices=("live", "mixed"))
    parser.add_argument("file", help="UTF-8 JSON lines from month_trend, or - for stdin")
    args = parser.parse_args()
    try:
        if args.file == "-":
            result = check(args.mode, sys.stdin)
        else:
            with Path(args.file).open(encoding="utf-8-sig") as stream:
                result = check(args.mode, stream)
    except (OSError, ValueError) as error:
        print(json.dumps(dict(error=str(error))))
        return 2
    print(json.dumps(result))
    return int(bool(result["misses"]))


if __name__ == "__main__":
    sys.exit(main())
