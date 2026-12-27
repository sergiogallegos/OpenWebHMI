"""On-demand calculation using only the declared flow snapshot."""
from collections.abc import Callable


def run(samples: dict, progress: Callable[[int], None]) -> str:
    progress(10)
    sample = samples["mb/flow"]
    if not sample or sample["quality"] != "good":
        raise ValueError("Flow unavailable")
    value = sample["value"]
    if value["type"] not in ("int", "real"):
        raise ValueError("Expected numeric flow")
    progress(75)
    print("Flow quality accepted")
    return f"Hourly equivalent {value['value'] * 60:g} L/h"
