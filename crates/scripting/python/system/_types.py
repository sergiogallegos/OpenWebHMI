"""Wire shapes shared by the Python bridge, editors and offline fixtures."""
from typing import Literal, NotRequired, TypedDict


class BoolValue(TypedDict):
    type: Literal["bool"]
    value: bool


class IntValue(TypedDict):
    type: Literal["int"]
    value: int


class RealValue(TypedDict):
    type: Literal["real"]
    value: float


class StringValue(TypedDict):
    type: Literal["string"]
    value: str


TagValue = BoolValue | IntValue | RealValue | StringValue
Quality = Literal["good", "bad", "stale", "uncertain"]


class _Sample(TypedDict):
    value: TagValue
    quality: Quality
    ts_ms: int
    driver_ts_ms: NotRequired[int]


class TagChange(_Sample):
    """Event delivered to an on_tag_change callback."""

    tag_path: str


class TagSnapshot(_Sample):
    """Current reading returned by tag.read when a sample exists."""

    path: str
