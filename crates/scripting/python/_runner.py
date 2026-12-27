"""OpenWebHMI CPython worker harness."""

import argparse
import inspect
import json
import runpy
import signal
import sys
import traceback
from pathlib import Path

PYTHON_ROOT = Path(__file__).resolve().parent
if str(PYTHON_ROOT) not in sys.path:
    sys.path.insert(0, str(PYTHON_ROOT))

import system  # noqa: E402
from system import _bridge  # noqa: E402


def mock_bridge(samples, logs):
    def call(method, args=None):
        if method == "tag.read" and args["path"] in samples:
            return samples[args["path"]]
        if method == "util.now":
            return 0
        if method == "util.log":
            if len(logs) >= 32 or len(args["message"].encode()) > 1024:
                raise ValueError("job fixture log limit exceeded")
            logs.append(args["message"])
            return None
        raise RuntimeError("job fixture access denied")
    return call


def run_job(job, limits):
    # A persistent worker needs a fresh process CPU timer for each call.
    if limits:
        signal.setitimer(signal.ITIMER_PROF, limits[1])
    try:
        if job() is not None:
            raise ValueError("job() must return None")
    finally:
        if limits:
            signal.setitimer(signal.ITIMER_PROF, 0)


def emit(frame):
    """Write one newline-delimited JSON frame to stdout."""

    sys.stdout.write(json.dumps(frame, separators=(",", ":")) + "\n")
    sys.stdout.flush()


def main():
    """Load the user script and process host frames."""

    parser = argparse.ArgumentParser()
    parser.add_argument("--script-id", required=True)
    parser.add_argument("--job-limits", type=int, nargs=2)
    parser.add_argument("--require-job", action="store_true")
    parser.add_argument("--job-fixture", action="store_true")
    parser.add_argument("--require-tag", action="append", default=[])
    parser.add_argument("script_path")
    args = parser.parse_args()

    if args.job_limits:
        import resource
        memory = args.job_limits[0] << 20
        resource.setrlimit(resource.RLIMIT_AS, (memory, memory))
        resource.setrlimit(resource.RLIMIT_CORE, (0, 0))
        signal.setitimer(signal.ITIMER_PROF, args.job_limits[1])
    script_path = Path(args.script_path)
    if str(script_path.parent) not in sys.path:
        sys.path.insert(0, str(script_path.parent))

    try:
        logs = []
        if args.job_fixture:
            _bridge.call = mock_bridge(json.load(sys.stdin), logs)
        module = runpy.run_path(str(script_path), run_name="__openwebhmi_script__")
        if args.job_limits:
            signal.setitimer(signal.ITIMER_PROF, 0)
        if args.require_job:
            job = module.get("job")
            if (not inspect.isfunction(job) or inspect.iscoroutinefunction(job)
                    or inspect.isgeneratorfunction(job) or inspect.isasyncgenfunction(job)):
                raise ValueError("expected a synchronous job() function")
            inspect.signature(job).bind()
            if args.job_fixture:
                run_job(job, args.job_limits)
                emit({"logs": logs})
                return 0
        for path in args.require_tag:
            if not callable(system._get_tag_change_handler(path)):
                raise ValueError(f"missing on_tag_change handler for {path}")
    except Exception:
        emit(
            {
                "kind": "script.error",
                "message": "script load failed",
                "traceback": traceback.format_exc(),
            }
        )
        return 1

    emit({"kind": "ready", "script_id": args.script_id})

    while True:
        line = sys.stdin.readline()
        if line == "":
            return 0
        frame = json.loads(line)
        kind = frame.get("kind")
        if kind == "shutdown":
            return 0
        if kind not in ("trigger", "job"):
            continue
        trigger_id = frame["id"]
        trigger = frame.get("trigger")
        args_obj = frame.get("args", {})
        try:
            if kind == "job" and args.require_job:
                run_job(job, args.job_limits)
            elif trigger == "on_tag_change":
                handler = system._get_tag_change_handler(args_obj.get("tag_path"))
                if handler is not None:
                    handler(args_obj)
            emit({"kind": "trigger.done", "id": trigger_id})
        except Exception:
            emit(
                {
                    "kind": "trigger.error",
                    "id": trigger_id,
                    "error": traceback.format_exc(),
                }
            )


if __name__ == "__main__":
    raise SystemExit(main())
