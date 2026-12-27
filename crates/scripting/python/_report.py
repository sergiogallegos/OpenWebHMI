"""Single-use Linux worker for trusted, read-only report calculations."""
from contextlib import redirect_stdout
import csv
import inspect
import io
import json
import math
import runpy
import sys
from pathlib import Path


def cell(value, width):
    if type(value) in (float, int) and math.isfinite(value):
        text = str(value)
    elif isinstance(value, str) and not value.lstrip().startswith(("=", "+", "-", "@")):
        text = value
    else:
        raise ValueError("expected safe text or a finite number")
    if not text.isascii() or not text.isprintable() or not text.strip() or len(text) > width:
        raise ValueError(f"expected printable ASCII up to {width} characters")
    return text


def pdf(title, rows):
    commands = ["0.05 0.16 0.24 rg 0 674 612 118 re f"]

    def label(x, y, size, text, color="0.05 0.16 0.24"):
        escaped = text.replace("\\", "\\\\").replace("(", "\\(").replace(")", "\\)")
        commands.append(f"{color} rg BT /Body {size} Tf {x} {y} Td ({escaped}) Tj ET")

    label(40, 748, 11, "OPENWEBHMI   /   OPERATIONS", "0.45 0.86 0.94")
    label(40, 704, 18, title, "1 1 1")
    for index, row in enumerate([["Measurement", "Value", "Unit"], *rows]):
        y = 638 - index * 24
        commands.append(f"0.82 0.88 0.91 rg 40 {y-8} 530 1 re f")
        for x, value in zip((40, 296, 480), row):
            label(x, y, 10, value)
    stream = "\n".join(commands) + "\n"
    objects = [
        "<< /Type /Catalog /Pages 2 0 R >>",
        "<< /Type /Pages /Kids [3 0 R] /Count 1 >>",
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Resources << /Font << /Body 4 0 R >> >> /Contents 5 0 R >>",
        "<< /Type /Font /Subtype /Type1 /BaseFont /Courier >>",
        f"<< /Length {len(stream)} >>\nstream\n{stream}endstream",
    ]
    output = "%PDF-1.4\n"
    offsets = []
    for number, body in enumerate(objects, 1):
        offsets.append(len(output))
        output += f"{number} 0 obj\n{body}\nendobj\n"
    start = len(output)
    output += "xref\n0 6\n0000000000 65535 f \n"
    output += "".join(f"{offset:010} 00000 n \n" for offset in offsets)
    return output + f"trailer\n<< /Root 1 0 R /Size 6 >>\nstartxref\n{start}\n%%EOF\n"


class JobLog(io.StringIO):
    def write(self, message):
        super().write(message[:512 - self.tell()])
        return len(message)


def load_entry(path, name="report"):
    sys.path.insert(0, str(path.parent))
    return runpy.run_path(str(path))[name]


def application(path, samples, parameters=None):
    previous = 0

    def progress(percent):
        nonlocal previous
        if type(percent) is not int or not previous < percent < 100:
            raise ValueError("progress must increase from 1 to 99")
        previous = percent
        print(json.dumps({"progress": percent}), file=sys.__stdout__, flush=True)

    run = load_entry(path, "run")
    value = run(samples, progress, parameters) if parameters is not None else run(samples, progress)
    if not isinstance(value, str) or not value.strip() or len(value.encode()) > 2048:
        raise ValueError("expected a text result up to 2048 bytes")
    return {"result": value}


def calculate(path, title, samples):
    rows = load_entry(path)(samples)
    if not isinstance(rows, list) or not 1 <= len(rows) <= 24:
        raise ValueError("report must return 1 to 24 rows")
    if not all(isinstance(row, (tuple, list)) for row in rows):
        raise ValueError("expected rows of three cells")
    values = [[cell(value, width) for value, width in zip(row, (39, 27, 14), strict=True)] for row in rows]
    output = io.StringIO()
    writer = csv.writer(output)
    writer.writerow(["Measurement", "Value", "Unit"])
    writer.writerows(values)
    return {"csv": output.getvalue(), "pdf": pdf(cell(title, 42), values)}


if __name__ == "__main__":
    import resource

    address_space = int(sys.argv[3]) << 20
    cpu_seconds = int(sys.argv[4])
    resource.setrlimit(resource.RLIMIT_AS, (address_space, address_space))
    resource.setrlimit(resource.RLIMIT_CPU, (cpu_seconds, cpu_seconds))
    resource.setrlimit(resource.RLIMIT_CORE, (0, 0))
    resource.setrlimit(resource.RLIMIT_FSIZE, (65536, 65536))
    source = Path(sys.argv[1])
    log = JobLog()
    parameterized = "--parameters" in sys.argv[5:]
    manual = "--application" in sys.argv[5:]
    if "--check" in sys.argv[5:]:
        with redirect_stdout(log):
            entry = load_entry(source, "run" if manual else "report")
            inspect.signature(entry).bind(*([{}, None, {}] if parameterized else [{}, None] if manual else [{}]))
            if inspect.iscoroutinefunction(entry) or inspect.isgeneratorfunction(entry) or inspect.isasyncgenfunction(entry):
                raise ValueError("expected a synchronous calculation")
        print("ready")
        sys.exit(0)
    try:
        with redirect_stdout(log):
            samples = json.load(sys.stdin)
            if parameterized:
                result = application(source, *samples)
            else:
                result = application(source, samples) if manual else calculate(source, sys.argv[2], samples)
    except Exception as error:
        detail = str(error) if isinstance(error, (KeyError, ValueError, TypeError)) else "calculation failed"
        result = {"error": f"{source.name}: {type(error).__name__}: {detail}"[:300]}
    print(json.dumps({**result, "log": log.getvalue()}))
