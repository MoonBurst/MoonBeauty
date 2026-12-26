#!/usr/bin/env python3
"""Run croc and save its own progress line for the bar status script."""
import json
import os
import pathlib
import re
import shutil
import subprocess
import sys
import time

STATUS_NAME = "moonbeauty-croc-progress.json"
ANSI_RE = re.compile(r"\x1b\[[0-9;?]*[A-Za-z]")
PROGRESS_RE = re.compile(
    r"\(\s*([0-9]+(?:\.[0-9]+)?)\s*([kKMGT]?B)?\s*/\s*([0-9]+(?:\.[0-9]+)?)\s*([kKMGT]?B)(?:\s*,[^)]*)?\)"
)
UNITS = {
    "B": 1,
    "kB": 1000,
    "KB": 1000,
    "MB": 1000 ** 2,
    "GB": 1000 ** 3,
    "TB": 1000 ** 4,
}


def status_path():
    base = os.environ.get("XDG_RUNTIME_DIR") or "/tmp"
    return pathlib.Path(base) / STATUS_NAME


def write_status(pid, done, total, direction):
    payload = {
        "pid": pid,
        "done": int(done),
        "total": int(total),
        "direction": direction,
        "t": time.time(),
    }
    path = status_path()
    tmp = path.with_name(path.name + ".tmp")
    try:
        tmp.write_text(json.dumps(payload))
        tmp.replace(path)
    except OSError:
        pass


def parse_progress(segment):
    text = ANSI_RE.sub("", segment)
    match = PROGRESS_RE.search(text)
    if not match:
        return None
    if "hashing" in text[: match.start()].lower():
        return None
    current, current_unit, maximum, max_unit = match.groups()
    unit = current_unit or max_unit
    done = float(current) * UNITS.get(unit, 1)
    total = float(maximum) * UNITS.get(max_unit, 1)
    return int(done), int(total)


def detect_direction(args):
    if any(a in ("send", "store") for a in args):
        return "sending"
    if any(a == "receive" for a in args):
        return "receiving"
    return "receiving"


def real_croc():
    """Find the croc program and skip our own PATH wrapper."""
    here = os.path.realpath(__file__)
    for folder in os.environ.get("PATH", "").split(os.pathsep):
        if not folder:
            continue
        candidate = os.path.join(folder, "croc")
        if not os.access(candidate, os.X_OK):
            continue
        try:
            text = pathlib.Path(candidate).read_bytes()[:512]
        except OSError:
            continue
        if b"croc-run.py" in text and os.path.realpath(candidate) != here:
            continue
        return candidate
    return "croc"


def main():
    args = sys.argv[1:]
    direction = detect_direction(args)
    proc = subprocess.Popen([real_croc(), *args], stderr=subprocess.PIPE)
    path = status_path()

    reader_fd = proc.stderr.fileno()
    out = sys.stderr.buffer
    buf = ""
    while True:
        try:
            chunk = os.read(reader_fd, 4096)
        except OSError:
            break
        if not chunk:
            break
        try:
            out.write(chunk)
            out.flush()
        except OSError:
            pass
        text = buf + chunk.decode("utf-8", "replace")
        parts = re.split(r"[\r\n]", text)
        buf = parts.pop()
        for part in parts:
            parsed = parse_progress(part)
            if parsed:
                done, total = parsed
                write_status(proc.pid, done, total, direction)
        # Progress lines end with CR before the text, not after the last one.
        parsed = parse_progress(buf)
        if parsed:
            done, total = parsed
            write_status(proc.pid, done, total, direction)
            buf = ""

    status = proc.wait()
    try:
        data = json.loads(path.read_text())
        if data.get("pid") == proc.pid:
            path.unlink()
    except (OSError, ValueError):
        pass
    return status


if __name__ == "__main__":
    sys.exit(main())
