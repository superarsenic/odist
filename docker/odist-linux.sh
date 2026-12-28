#!/usr/bin/env bash
set -euo pipefail

export CARGO_TARGET_DIR=/target
export CARGO_BUILD_JOBS="${CARGO_BUILD_JOBS:-4}"

copy_source() {
    rsync --recursive --links --perms --checksum --delete \
        --exclude /target --exclude /dist --exclude /.git /source/ /work/
}

check_licences() {
    local target
    for target in x86_64-pc-windows-msvc aarch64-pc-windows-msvc x86_64-unknown-linux-gnu \
        aarch64-apple-darwin x86_64-apple-darwin; do
        cargo deny --log-level error --target "$target" check licenses bans sources || return 1
    done
}

report() {
    local name="$1"
    shift
    if "$@" > "/tmp/$name.log" 2>&1; then
        echo "$name: ok"
    else
        cat "/tmp/$name.log"
        echo "$name: FAILED"
        return 1
    fi
}

lint() {
    CARGO_TARGET_DIR=/target/lint cargo clippy --workspace --all-targets --locked --jobs "$1" -- -D warnings
}

run_tests() {
    cargo test --workspace --locked --no-fail-fast --jobs "$1"
}

check_all() {
    local half=$(((CARGO_BUILD_JOBS + 1) / 2)) failed=0 job
    cargo fetch --locked
    report licences check_licences &
    report lints lint "$half" &
    report tests run_tests "$half" &
    for job in $(jobs -p); do
        wait "$job" || failed=1
    done
    grep -E '^test result: (F|ok\. [1-9])' /tmp/tests.log || true
    return "$failed"
}

command="${1:-check}"
shift || true
copy_source
case "$command" in
    check)
        cargo fmt --all --check
        check_all
        ;;
    test)
        cargo test --locked "$@"
        ;;
    deny)
        check_licences
        ;;
    build)
        cargo xtask package --out /out
        ;;
    run)
        cargo build --locked --package odist-app
        exec /target/debug/odist-app "$@"
        ;;
    shell)
        exec bash "$@"
        ;;
    *)
        echo "Unknown command: $command (use check, test, deny, build, run or shell)" >&2
        exit 2
        ;;
esac
