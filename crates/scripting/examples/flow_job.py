"""Convert the most recent good flow rate for a scheduled diagnostic."""
import system


def job() -> None:
    sample = system.tag.read("mb/flow")
    if not sample or sample["quality"] != "good":
        system.util.log("Flow unavailable")
        return
    value = sample["value"]
    if value["type"] in ("int", "real"):
        system.util.log(f"Flow rate {value['value'] * 60:g} L/h")
