"""Snapshot calculation for a numeric Modbus input in litres per minute."""
from __future__ import annotations

from typing import TYPE_CHECKING

if TYPE_CHECKING:
    from system import TagSnapshot


def report(samples: dict[str, TagSnapshot | None]) -> list[tuple[str, float, str]]:
    sample = samples["mb/flow"]
    if not sample or sample["quality"] != "good":
        raise ValueError("Flow measurement unavailable")
    value = sample["value"]
    if value["type"] not in ("int", "real"):
        raise ValueError("Expected a numeric flow measurement")
    print("Flow measurement accepted")
    flow = float(value["value"])
    return [("Flow", flow, "L/min"), ("Hourly equivalent", flow * 60, "L/h")]
