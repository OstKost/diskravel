#!/usr/bin/env bash
# Release smoke check for scan, top, export, snapshots and cleanup preview.
# Example: FILES=100000 DIRS=500 MAX_SECONDS=30 RUNS=5 scripts/perf-smoke.sh
set -euo pipefail

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
export DISKRAVEL_BIN="${DISKRAVEL_BIN:-}"
if [ -z "$DISKRAVEL_BIN" ]; then
    cargo build --release --locked -p diskravel-cli --manifest-path "$root/Cargo.toml"
    DISKRAVEL_BIN="${CARGO_TARGET_DIR:-$root/target}/release/diskravel"
    if [ ! -x "$DISKRAVEL_BIN" ] && [ -x "$DISKRAVEL_BIN.exe" ]; then
        DISKRAVEL_BIN="$DISKRAVEL_BIN.exe"
    fi
fi

exec python3 - <<'PY'
import json
import math
import os
from pathlib import Path
import signal
import subprocess
import tempfile
import time
from concurrent.futures import ThreadPoolExecutor

binary = Path(os.environ["DISKRAVEL_BIN"]).resolve()
if not binary.is_file() or not os.access(binary, os.X_OK):
    raise SystemExit(f"error: {binary} is not executable")

try:
    files = int(os.getenv("FILES", "20000"))
    dirs = int(os.getenv("DIRS", "200"))
    file_bytes = int(os.getenv("FILE_BYTES", "4096"))
    runs = int(os.getenv("RUNS", "3"))
    deadline = float(os.getenv("MAX_SECONDS", "60"))
    if files < 0 or file_bytes < 0 or dirs < 1 or runs < 1 or not (math.isfinite(deadline) and deadline > 0):
        raise ValueError
except ValueError:
    raise SystemExit("error: check FILES, FILE_BYTES, DIRS, RUNS and MAX_SECONDS")


def build_fixture(tree):
    per_dir, extra = divmod(files, dirs)

    def populate(index):
        directory = tree / f"d{index}"
        directory.mkdir()
        for file in range(per_dir + (index < extra)):
            with (directory / f"f{file}.dat").open("wb") as handle:
                handle.truncate(file_bytes)

    with ThreadPoolExecutor(max_workers=min(8, os.cpu_count() or 1)) as workers:
        for _ in workers.map(populate, range(min(files, dirs))):
            pass


def run(label, *args, json_output=None):
    output = work / f"{label}.out"
    errors = work / f"{label}.err"
    started = time.monotonic()
    try:
        with output.open("wb") as stdout, errors.open("wb") as stderr:
            with subprocess.Popen(
                [binary, *args], stdout=stdout, stderr=stderr,
                start_new_session=(os.name == "posix"),
            ) as process:
                try:
                    code = process.wait(timeout=deadline)
                except (subprocess.TimeoutExpired, KeyboardInterrupt):
                    if os.name == "posix":
                        try:
                            os.killpg(process.pid, signal.SIGKILL)
                        except ProcessLookupError:
                            pass
                    else:
                        process.kill()
                    raise
        elapsed = (time.monotonic() - started) * 1000
        if code:
            raise RuntimeError(f"exit {code}: {errors.read_text(errors='replace').strip()}")
        if json_output is not None:
            path = output if json_output is True else json_output
            with path.open(encoding="utf-8") as handle:
                json.load(handle)
    except subprocess.TimeoutExpired:
        print(f"FAIL  {label}: exceeded the {deadline:g}s deadline and was terminated", flush=True)
        return None
    except (OSError, RuntimeError, ValueError) as error:
        print(f"FAIL  {label}: {error}", flush=True)
        return None

    print(f"ok    {label:<28} {elapsed:6.0f}ms", flush=True)
    return elapsed


with tempfile.TemporaryDirectory(prefix="diskravel-perf.") as directory:
    work = Path(directory)
    tree = work / "tree"
    tree.mkdir()
    started = time.monotonic()
    build_fixture(tree)
    print(f"Created {files} files in {time.monotonic() - started:.2f}s.", flush=True)

    scans = [
        run(f"scan-{index}", "scan", tree, "--quiet", "--format", "json", json_output=True)
        for index in range(1, runs + 1)
    ]
    completed = [elapsed for elapsed in scans if elapsed is not None]
    if completed:
        print(f"Best scan time: {min(completed):.0f}ms", flush=True)

    checks = [run("top", "top", tree, "-n", "20", "--json", json_output=True)]
    for fmt in ("json", "csv", "markdown", "html"):
        destination = work / f"report.{fmt}"
        checks.append(run(
            f"export-{fmt}", "export", tree, "-f", fmt, "-o", destination,
            json_output=destination if fmt == "json" else None,
        ))
    snapshot = work / "before.json"
    saved = run("snapshot-save", "snapshot", "save", tree, "-o", snapshot, json_output=snapshot)
    checks.append(saved)
    if saved is not None:
        checks.append(run("snapshot-diff", "snapshot", "diff", snapshot, snapshot))
    checks.append(run("cleanup-preview", "cleanup", tree, "--profile", "developer", "--json", json_output=True))
    if any(result is None for result in scans + checks):
        raise SystemExit("Perf smoke failed.")
    print(f"Perf smoke passed: {files} files, gate {deadline:g}s.")
PY
