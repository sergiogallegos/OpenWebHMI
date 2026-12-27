"""Check the current quality without exposing the measurement."""
from collections.abc import Callable


def run(samples: dict, progress: Callable[[int], None]) -> str:
    sample = samples["mb/flow"]
    progress(50)
    return f"Flow quality {sample['quality']}" if sample else "No flow reading"
