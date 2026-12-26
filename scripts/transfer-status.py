#!/usr/bin/env python3
"""Print live transfer progress for wormhole or croc (for unified command checks)."""
import json
import os
import stat
import sys
import time
import pathlib

SYSTEM_PREFIXES = ("/nix/store/", "/usr/", "/lib/", "/lib64/", "/proc/", "/sys/", "/dev/", "/run/")


def fmt_bytes(n):
    units = ["B", "KB", "MB", "GB", "TB"]
    value = float(n)
    i = 0
    while value >= 1000 and i + 1 < len(units):
        value /= 1000
        i += 1
    if i == 0:
        return f"{int(n)} B"
    if value >= 100:
        return f"{value:.0f} {units[i]}"
    return f"{value:.1f} {units[i]}"


def fmt_duration(secs):
    secs = max(0, int(secs))
    h, rem = divmod(secs, 3600)
    m, s = divmod(rem, 60)
    if h:
        return f"{h}h{m}m{s}s"
    if m:
        return f"{m}m{s}s"
    return f"{s}s"


def fmt_pair(done, total):
    if total >= 1_000_000_000:
        scale, unit = 1_000_000_000, "GB"
    elif total >= 1_000_000:
        scale, unit = 1_000_000, "MB"
    elif total >= 1_000:
        scale, unit = 1_000, "KB"
    else:
        scale, unit = 1, "B"
    if scale == 1:
        return f"{int(done)}/{int(total)}B"
    return f"{done / scale:.0f}/{total / scale:.0f}{unit}"


def read_args(pid):
    try:
        raw = pathlib.Path(f"/proc/{pid}/cmdline").read_bytes()
    except OSError:
        return []
    return [x.decode("utf-8", "replace") for x in raw.split(b"\0") if x]


def find_pid(kind):
    for entry in os.listdir("/proc"):
        if not entry.isdigit():
            continue
        pid = int(entry)
        args = read_args(pid)
        if not args:
            continue
        if kind == "wormhole":
            direction = parse_wormhole(args)
            if direction:
                return pid, direction
        else:
            direction = parse_croc(args)
            if direction:
                return pid, direction
    return None


def parse_wormhole(args):
    exec_idx = None
    for i, arg in enumerate(args[:2]):
        if "wormhole" in os.path.basename(arg):
            exec_idx = i
            break
    if exec_idx is None:
        return None
    for arg in args[exec_idx + 1:]:
        if arg.startswith("-"):
            continue
        if arg == "send":
            return "sending"
        if arg == "receive":
            return "receiving"
        return None
    return None


def parse_croc(args):
    base = os.path.basename(args[0]) if args else ""
    if not (base == "croc" or base.startswith("croc-")):
        return None
    rest = args[1:]
    if any(a in ("--help", "-h", "--version", "-v") for a in rest):
        return None
    for arg in rest:
        if arg in ("send", "store"):
            return "sending"
        if arg == "receive":
            return "receiving"
        if arg in ("ssh", "relay", "update", "upgrade", "help"):
            return None
    return "receiving"


def is_system_path(path):
    return path.startswith(SYSTEM_PREFIXES)


def read_fdinfo_pos(pid, fd):
    try:
        for line in pathlib.Path(f"/proc/{pid}/fdinfo/{fd}").read_text().splitlines():
            if line.startswith("pos:"):
                return int(line.split(":", 1)[1].strip())
    except (OSError, ValueError):
        pass
    return 0


def regular_files(pid):
    out = []
    fd_dir = f"/proc/{pid}/fd"
    try:
        names = os.listdir(fd_dir)
    except OSError:
        return out
    for name in names:
        if not name.isdigit() or int(name) <= 2:
            continue
        try:
            target = os.readlink(f"{fd_dir}/{name}")
            if not target.startswith("/") or is_system_path(target):
                continue
            st = os.stat(target)
            if not stat.S_ISREG(st.st_mode):
                continue
            out.append((int(name), target, st.st_size))
        except OSError:
            continue
    return out


def read_io(pid):
    rchar = wchar = 0
    try:
        for line in pathlib.Path(f"/proc/{pid}/io").read_text().splitlines():
            if line.startswith("rchar:"):
                rchar = int(line.split(":", 1)[1])
            elif line.startswith("wchar:"):
                wchar = int(line.split(":", 1)[1])
    except (OSError, ValueError):
        pass
    return rchar, wchar


def status_file(kind):
    base = os.environ.get("XDG_RUNTIME_DIR") or "/tmp"
    return pathlib.Path(base) / f"moonbeauty-{kind}-status.json"


def progress_file():
    base = os.environ.get("XDG_RUNTIME_DIR") or "/tmp"
    return pathlib.Path(base) / "moonbeauty-croc-progress.json"


def parent_pid(pid):
    try:
        stat_text = pathlib.Path(f"/proc/{pid}/stat").read_text()
        # The command name can hold spaces and parentheses. Fields start
        # after the last ')'.
        rest = stat_text.rsplit(")", 1)[1].split()
        return int(rest[1])
    except (OSError, ValueError, IndexError):
        return None


def is_wrapped_croc(pid):
    """True when croc runs under croc-run.py, which saves its progress."""
    ppid = parent_pid(pid)
    if ppid is None:
        return False
    return any(os.path.basename(a) == "croc-run.py" for a in read_args(ppid))


def croc_progress(pid):
    path = progress_file()
    try:
        data = json.loads(path.read_text())
    except (OSError, ValueError):
        return None
    if data.get("pid") != pid:
        return None
    done = data.get("done")
    total = data.get("total") or None
    direction = data.get("direction")
    if not isinstance(done, int) or not isinstance(total, (int, type(None))):
        return None
    return direction, done, total


def sample(kind, pid, done):
    now = time.monotonic()
    path = status_file(kind)
    speed = None
    try:
        prev = json.loads(path.read_text())
    except (OSError, ValueError):
        prev = None
    if prev and prev.get("pid") == pid and now - prev.get("t", 0) >= 0.1 and done >= prev.get("pos", 0):
        dt = now - prev["t"]
        speed = (done - prev["pos"]) / dt
    try:
        path.write_text(json.dumps({"pid": pid, "pos": done, "t": now}))
    except OSError:
        pass
    return speed


def main():
    kind = sys.argv[1] if len(sys.argv) > 1 else ""
    pid_arg = None
    if len(sys.argv) > 2 and sys.argv[2].isdigit():
        pid_arg = int(sys.argv[2])
    if pid_arg is not None:
        found = (pid_arg, None)
    else:
        found = find_pid(kind) if kind in ("wormhole", "croc") else None
    if not found:
        try:
            status_file(kind).unlink()
        except OSError:
            pass
        if kind == "croc":
            try:
                progress_file().unlink()
            except OSError:
                pass
        return
    pid, direction = found
    saved = None
    if kind == "croc":
        saved = croc_progress(pid)
    if kind == "croc" and saved is None and is_wrapped_croc(pid):
        # croc under croc-run.py has no progress line yet (hashing phase).
        # Show nothing. A byte count from /proc can be wrong after a resume.
        return
    if saved is not None:
        saved_direction, done, total = saved
        direction = saved_direction or direction or "sending"
    else:
        if direction is None:
            direction = parse_croc(read_args(pid)) or "sending"
        files = regular_files(pid)
        if kind == "wormhole":
            files.sort(key=lambda f: f[2], reverse=True)
            if files:
                fd, _, size = files[0]
                pos = read_fdinfo_pos(pid, fd)
                if direction == "sending":
                    done, total = pos, size
                else:
                    done, total = max(pos, size), None
            else:
                done, total = 0, None
        else:
            total = sum(f[2] for f in files) or None
            rchar, _wchar = read_io(pid)
            if direction == "sending":
                # croc reads the whole file once to hash it, then reads again
                # as it sends. Remove the hash pass from the read count.
                if total and rchar >= total:
                    done = min(rchar - total, total)
                else:
                    done = min(rchar, total) if total else 0
            else:
                done = min(rchar, total) if total else 0
    speed = sample(kind, pid, done)
    eta = None
    if speed and total and speed > 0 and total > done:
        eta = int((total - done) / speed + 0.999)
    # Compact readout for the unified bar item:
    # ▲ 12/26GB 45% 1.3MB/s 2h53m36s
    arrow = "▲" if direction == "sending" else "▼"
    parts = [arrow]
    if total:
        parts.append(fmt_pair(done, total))
        pct = int(done * 100 / total + 0.5)
        parts.append(f"{max(0, min(100, pct))}%")
    elif done:
        parts.append(fmt_bytes(done).replace(" ", ""))
    if speed is not None:
        parts.append(fmt_bytes(int(max(0, speed))).replace(" ", "") + "/s")
    if eta is not None:
        parts.append(fmt_duration(eta))
    print(" ".join(parts))


if __name__ == "__main__":
    main()
