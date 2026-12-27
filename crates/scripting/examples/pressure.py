"""Read-only worker fixture for the offline transfer station's pressure signal."""
import system
from system import TagChange


def describe(sample: TagChange) -> str:
    if sample["quality"] != "good":
        return f"Pressure unavailable ({sample['quality']})"
    reading = sample["value"]
    if reading["type"] != "real":
        return "Pressure type mismatch"
    return f"Header pressure {reading['value']:.1f} kPa"


@system.on_tag_change("header/pressure")
def pressure_changed(sample: TagChange) -> None:
    system.util.log(describe(sample))
