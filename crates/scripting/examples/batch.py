"""Estimate a batch volume at the current flow rate in litres per minute."""
from collections.abc import Callable


def run(samples: dict, progress: Callable[[int], None], parameters: dict) -> str:
    flow = samples["mb/flow"]
    if not flow or flow["quality"] != "good" or flow["value"]["type"] not in ("real", "int"):
        raise ValueError("Expected a good numeric flow")
    progress(50)
    volume = flow["value"]["value"] * parameters["minutes"]
    if parameters["unit"] == "m3":
        volume /= 1000
    suffix = " (good)" if parameters["include_quality"] else ""
    return f"{parameters['batch_id']}: {volume:g} {parameters['unit']}{suffix}"
