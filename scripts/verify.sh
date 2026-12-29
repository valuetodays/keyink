#!/usr/bin/env bash
set -euo pipefail

report_result() {
    local status=$?
    printf 'end=%s elapsed=%ss exit=%s\n' "$(date -u +%FT%TZ)" "$SECONDS" "$status"
    exit "$status"
}

SECONDS=0
trap report_result EXIT
printf 'start=%s\n' "$(date -u +%FT%TZ)"
cd "$(dirname "$0")/.."
rustc -Vv
cargo -V
actual_host="$(rustc -vV | sed -n 's/^host: //p' | tr -d '\r')"
if [[ -n "${EXPECTED_HOST:-}" ]]; then
    if [[ "$actual_host" != "$EXPECTED_HOST" ]]; then
        printf 'Expected host %s, got %s\n' "$EXPECTED_HOST" "$actual_host" >&2
        exit 1
    fi
fi
scope=(--package keyink-windows --package keyink-dict --package keyink-core --package keyink-input-probe)
if [[ "$actual_host" == x86_64-pc-windows-msvc ]]; then
    scope=(--workspace)
    export CARGO_TARGET_DIR="target"
fi
bash scripts/verify-dictionary.sh --self-test
cargo fmt --all -- --check
cargo clippy "${scope[@]}" --all-targets --locked -- -D warnings
cargo build "${scope[@]}" --locked
cargo test "${scope[@]}" --locked
cargo test --locked -p keyink-core --example audit_coverage
cargo test --locked -p keyink-core --example bench_dictionary
cargo test --locked -p keyink-dict --example index_trial
cargo run --locked --release -p keyink-dict --example personal_trial
cargo test --locked --release -p keyink-dict --lib -- --show-output --test-threads=1
if [[ "$actual_host" == x86_64-pc-windows-msvc ]]; then
    cargo build --locked --release -p keyink-tsf
    cargo test --locked --release -p keyink-preferences -- --show-output
    cargo build --locked --release -p keyink-preferences
    pwsh -STA -NoProfile -NonInteractive -File scripts/test-probe.ps1
    pwsh -STA -NoProfile -NonInteractive -File scripts/measure-reload.ps1
    pwsh -STA -NoProfile -NonInteractive -File scripts/measure-lifecycle.ps1
fi
