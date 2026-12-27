"""Report the latest batch measurements supplied by the gateway."""


def report(samples: dict) -> list[tuple[str, float, str]]:
    records = samples["$records"]
    if not records:
        raise ValueError("No batches recorded")
    return [(row["batch_id"], float(row["flow_lpm"]), "L/min") for row in records]
