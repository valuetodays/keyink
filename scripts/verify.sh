#!/usr/bin/env bash
set -euo pipefail

report_result() {
    local status=$?
    printf 'end=%s elapsed=%ss exit=%s\n' "$(date -u +%FT%TZ)" "$SECONDS" "$status"
    exit "$status"
}

SECONDS=0
trap report_result EXIT
printf 'start=%s estimated=2-18min\n' "$(date -u +%FT%TZ)"
cd "$(dirname "$0")/.."
bash scripts/verify-workspace.sh
actual_host="$(rustc -vV | sed -n 's/^host: //p' | tr -d '\r')"
if [[ "$actual_host" == x86_64-pc-windows-msvc ]]; then
    pwsh -STA -NoProfile -NonInteractive -File scripts/measure-lifecycle.ps1
fi
