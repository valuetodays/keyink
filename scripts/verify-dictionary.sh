#!/usr/bin/env bash
# Offline maintainer check. Never source the manifest or print the input path.
set -euo pipefail

report_dict_result() {
    local status=$?
    if [[ -n "${fixture_dir:-}" ]]; then
        rm -f -- "$fixture_dir/sample dictionary"
        rmdir -- "$fixture_dir"
    fi
    printf 'dict-end=%s elapsed=%ss exit=%s\n' "$(date -u +%FT%TZ)" "$SECONDS" "$status"
    exit "$status"
}

verify_bytes() {
    local file="$1" size="$2" digest="$3" blob="$4" actual
    if [[ ! -f "$file" || ! -r "$file" ]]; then
        return 2
    fi
    actual="$(wc -c < "$file")" || return 6
    if [[ "${actual//[[:space:]]/}" != "$size" ]]; then
        return 3
    fi
    actual="$(sha256sum < "$file")" || return 6
    if [[ "${actual%% *}" != "$digest" ]]; then
        return 4
    fi
    actual="$(git hash-object --stdin < "$file")" || return 6
    if [[ "$actual" != "$blob" ]]; then
        return 5
    fi
}

fixture_dir=''
SECONDS=0
trap report_dict_result EXIT
printf 'dict-start=%s\n' "$(date -u +%FT%TZ)"
if [[ $# != 1 ]]; then
    echo 'Usage: bash scripts/verify-dictionary.sh FILE | --self-test' >&2
    exit 2
fi
manifest="$(dirname "$0")/../dictionaries/rime-wubi86.tsv"
IFS=$'\t' read -r repo revision name blob size digest extra < <(tr -d '\r' < "$manifest")
if [[ "$repo" != rime/rime-wubi || "$name" != wubi86.dict.yaml || -n "$extra" ||
      ! "$revision" =~ ^[0-9a-f]{40}$ || ! "$blob" =~ ^[0-9a-f]{40}$ ||
      ! "$size" =~ ^[1-9][0-9]*$ || ! "$digest" =~ ^[0-9a-f]{64}$ ]]; then
    echo 'Invalid dictionary manifest' >&2
    exit 6
fi

if [[ "$1" == --self-test ]]; then
    fixture_dir="$(mktemp -d)"
    fixture="$fixture_dir/sample dictionary"
    known_digest=ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad
    known_blob=f2ba8f84ab5c1bce84a7b441cb1959cfc7093b7f
    expect_check() {
        local expected="$1" status=0
        verify_bytes "$fixture" 3 "$known_digest" "${2:-$known_blob}" || status=$?
        if [[ "$status" != "$expected" ]]; then
            printf 'Expected %s but got %s\n' "$expected" "$status" >&2
            exit 1
        fi
    }
    expect_check 2
    printf abc > "$fixture"
    expect_check 0
    expect_check 5 0000000000000000000000000000000000000000
    printf abd > "$fixture"
    expect_check 4
    printf 'abc\r\n' > "$fixture"
    expect_check 3
    printf ab > "$fixture"
    expect_check 3
    echo 'DICT-01 synthetic 6/6 OK'
else
    status=0
    verify_bytes "$1" "$size" "$digest" "$blob" || status=$?
    if [[ "$status" != 0 ]]; then
        echo "DICT-01 rejected status=$status" >&2
        exit "$status"
    fi
    echo "DICT-01 verified revision=$revision bytes=$size digest=$digest blob=$blob"
fi
