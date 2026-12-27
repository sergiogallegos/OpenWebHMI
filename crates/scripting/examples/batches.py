"""Record one simulated batch per worker start for the local Modbus fixture."""
import system

_recorded = False


@system.on_tag_change("mb/flow")
def record(sample: system.TagChange) -> None:
    global _recorded
    if _recorded or sample["quality"] != "good":
        return
    value = sample["value"]
    if value["type"] not in ("int", "real"):
        return
    batch_id = f"run-{sample['ts_ms']}"
    system.db.insert("production", "batches", [
        {"batch_id": batch_id, "flow_lpm": value["value"], "sample_ms": sample["ts_ms"]},
    ])
    _recorded = True
    rows = system.db.query("production", "batches", {"batch_id": batch_id}, limit=1)
    system.util.log(f"Recorded {batch_id} at {rows[0]['flow_lpm']} L/min")
