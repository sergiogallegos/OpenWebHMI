"""Named SQLite operations for explicitly granted managed project handlers."""
import json
from typing import Any

from . import _bridge

Scalar = str | int | float | None
Row = dict[str, Scalar]


def _request(args: dict[str, Any]) -> Any:
    try:
        encoded = json.dumps(args, allow_nan=False, ensure_ascii=False, separators=(",", ":")).encode()
    except (ValueError, TypeError, OverflowError):
        raise ValueError("invalid database parameters") from None
    if len(encoded) > 65536:
        raise ValueError("database request too large")
    return _bridge.call("db.request", args)


def insert(connection: str, table: str, rows: list[Row]) -> int:
    """Append up to 32 complete rows atomically and return the inserted count."""
    return _request({
        "operation": "insert", "connection": connection, "table": table, "rows": rows,
    })


def query(connection: str, table: str, where: Row | None = None, limit: int = 50) -> list[Row]:
    """Read newest rows first with exact-match filters and a limit of 1 to 100."""
    return _request({
        "operation": "query", "connection": connection, "table": table,
        "filters": {} if where is None else where, "limit": limit,
    })
