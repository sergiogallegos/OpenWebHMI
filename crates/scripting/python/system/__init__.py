"""OpenWebHMI Python scripting shim.

Scripts import this module to register handlers and call gateway-backed
``system.*`` functions. The shim communicates with the Rust host through the
worker runner using newline-delimited JSON over stdin/stdout.
"""

from collections.abc import Callable
from typing import TypeVar, overload

from . import db, tag, util
from ._types import Quality, TagChange, TagSnapshot, TagValue

__all__ = ["Quality", "TagChange", "TagSnapshot", "TagValue", "on_tag_change", "db", "tag", "util"]

_Handler = Callable[[TagChange], object]
_Callback = TypeVar("_Callback", bound=_Handler)
_TAG_CHANGE_HANDLERS: dict[str, _Handler] = {}


@overload
def on_tag_change(path: str, fn: None = None) -> Callable[[_Callback], _Callback]: ...


@overload
def on_tag_change(path: str, fn: _Callback) -> _Callback: ...


def on_tag_change(
    path: str, fn: _Callback | None = None
) -> _Callback | Callable[[_Callback], _Callback]:
    """Register a function to run when ``path`` changes.

    Usable as either ``@system.on_tag_change("provider/Tag")`` or
    ``system.on_tag_change("provider/Tag", handler)``. The handler receives one
    dictionary with ``tag_path``, ``value``, ``quality``, gateway ``ts_ms`` and
    optional ``driver_ts_ms``. Check quality before using the retained value.
    """

    def decorator(handler: _Callback) -> _Callback:
        _TAG_CHANGE_HANDLERS[path] = handler
        return handler

    if fn is not None:
        return decorator(fn)
    return decorator


def _get_tag_change_handler(path: str) -> _Handler | None:
    return _TAG_CHANGE_HANDLERS.get(path)
