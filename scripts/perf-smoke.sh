#!/usr/bin/env bash
# Release performance/stability smoke test for Diskravel.
#
# Generates a synthetic tree, then exercises the release CLI end to end:
# scan, top, export (all formats) and snapshots. Every command has to finish
# within MAX_SECONDS and produce parseable output.
#
# Usage:
#   scripts/perf-smoke.sh
#   FILES=100000 DIRS=500 MAX_SECONDS=30 scripts/perf-smoke.sh
#   DISKRAVEL_BIN=/path/to/diskravel RUNS=5 scripts/perf-smoke.sh
#
# Requires bash, coreutils (truncate) and Python 3 for JSON validation.
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
BIN="${DISKRAVEL_BIN:-}"
FILES="${FILES:-20000}"
DIRS="${DIRS:-200}"
FILE_BYTES="${FILE_BYTES:-4096}"
RUNS="${RUNS:-3}"
MAX_SECONDS="${MAX_SECONDS:-60}"

if [ -z "$BIN" ]; then
    echo "Building release CLI (set DISKRAVEL_BIN to reuse an existing binary)..." >&2
    cargo build --release --locked -p diskravel-cli --manifest-path "$ROOT/Cargo.toml" >&2
    BIN="$ROOT/target/release/diskravel"
fi
if [ ! -x "$BIN" ]; then
    echo "error: $BIN is not executable" >&2
    exit 2
fi

if ! command -v python3 >/dev/null 2>&1; then
    echo "error: python3 is required for JSON validation" >&2
    exit 2
fi

now_ms() {
    python3 -c 'import time; print(int(time.time() * 1000))'
}

WORK="$(mktemp -d "${TMPDIR:-/tmp}/diskravel-perf.XXXXXX")"
trap 'rm -rf "$WORK"' EXIT

TREE="$WORK/tree"
mkdir -p "$TREE"
PER_DIR=$(( (FILES + DIRS - 1) / DIRS ))

echo "Generating $FILES files in $DIRS directories under $TREE ..."
created=0
for d in $(seq 1 "$DIRS"); do
    dir="$TREE/d$d"
    mkdir -p "$dir"
    for f in $(seq 1 "$PER_DIR"); do
        [ "$created" -ge "$FILES" ] && break
        truncate -s "$FILE_BYTES" "$dir/f$f.dat"
        created=$((created + 1))
    done
    [ "$created" -ge "$FILES" ] && break
done
echo "Created $created files ($((created * FILE_BYTES / 1024 / 1024)) MiB apparent)."

failures=0
run_timed() {
    local label="$1"
    shift
    local start end elapsed
    start="$(now_ms)"
    if ! "$@" >"$WORK/$label.out" 2>"$WORK/$label.err"; then
        echo "FAIL  $label: command failed" >&2
        sed 's/^/      /' "$WORK/$label.err" >&2 || true
        failures=$((failures + 1))
        return 1
    fi
    end="$(now_ms)"
    elapsed=$((end - start))
    printf "ok    %-28s %6sms\n" "$label" "$elapsed"
    if [ "$elapsed" -gt $((MAX_SECONDS * 1000)) ]; then
        echo "FAIL  $label: ${elapsed}ms exceeds the ${MAX_SECONDS}s gate" >&2
        failures=$((failures + 1))
    fi
}

check_json() {
    local file="$1"
    python3 - "$file" <<'PY'
import json
import sys

with open(sys.argv[1], encoding="utf-8") as handle:
    json.load(handle)
PY
}

echo
echo "Stability: $RUNS scan runs ..."
best=""
for run in $(seq 1 "$RUNS"); do
    start="$(now_ms)"
    "$BIN" scan "$TREE" --quiet --format json >"$WORK/scan-$run.json" 2>"$WORK/scan-$run.err"
    end="$(now_ms)"
    elapsed=$((end - start))
    check_json "$WORK/scan-$run.json"
    printf "ok    scan run %-3s              %6sms\n" "$run" "$elapsed"
    if [ -z "$best" ] || [ "$elapsed" -lt "$best" ]; then best="$elapsed"; fi
done
echo "Best scan time: ${best}ms"

echo
echo "Commands ..."
run_timed top "$BIN" top "$TREE" -n 20 --json
check_json "$WORK/top.out"

run_timed export-json "$BIN" export "$TREE" -f json -o "$WORK/report.json"
check_json "$WORK/report.json"
run_timed export-csv "$BIN" export "$TREE" -f csv -o "$WORK/report.csv"
run_timed export-markdown "$BIN" export "$TREE" -f markdown -o "$WORK/report.md"
run_timed export-html "$BIN" export "$TREE" -f html -o "$WORK/report.html"
run_timed snapshot-save "$BIN" snapshot save "$TREE" -o "$WORK/before.json"
check_json "$WORK/before.json"
run_timed snapshot-diff "$BIN" snapshot diff "$WORK/before.json" "$WORK/before.json"
run_timed cleanup-preview "$BIN" cleanup "$TREE" --profile developer --json
check_json "$WORK/cleanup-preview.out"

echo
if [ "$failures" -ne 0 ]; then
    echo "Perf smoke failed: $failures check(s) did not pass." >&2
    exit 1
fi
echo "Perf smoke passed: $created files, best scan ${best}ms, gate ${MAX_SECONDS}s."
