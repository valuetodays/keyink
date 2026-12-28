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
if [[ -n "${EXPECTED_HOST:-}" ]]; then
    actual_host="$(rustc -vV | sed -n 's/^host: //p' | tr -d '\r')"
    if [[ "$actual_host" != "$EXPECTED_HOST" ]]; then
        printf 'Expected host %s, got %s\n' "$EXPECTED_HOST" "$actual_host" >&2
        exit 1
    fi
fi
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo build --workspace --locked
cargo test --workspace --locked
