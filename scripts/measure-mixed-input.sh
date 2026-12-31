#!/usr/bin/env bash
set -euo pipefail

finish_mixed_input() {
    local status=$?
    printf 'end=%s elapsed=%ss exit=%s\n' "$(date -u +%FT%TZ)" "$SECONDS" "$status"
    exit "$status"
}

SECONDS=0
trap finish_mixed_input EXIT
printf 'start=%s estimated=1-4min warm=1000 runs=10000\n' "$(date -u +%FT%TZ)"
cd "$(dirname "$0")/.."
rustc -Vv
cargo -V
printf 'runner=%s arch=%s\n' "${RUNNER_OS:-local}" "${RUNNER_ARCH:-native}"
if [[ -n "${PROCESSOR_IDENTIFIER:-}" ]]; then
    printf 'cpu=%s\n' "$PROCESSOR_IDENTIFIER"
elif [[ -r /proc/cpuinfo ]]; then
    grep -m1 '^model name' /proc/cpuinfo || printf 'cpu=unknown\n'
fi
cargo test --locked --release -p keyink-windows --example key_latency
cargo run --locked --release -p keyink-windows --example key_latency -- --mixed
