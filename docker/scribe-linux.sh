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
    for target in x86_64-pc-windows-msvc x86_64-unknown-linux-gnu; do
        cargo deny --log-level error --target "$target" check licenses bans sources
    done
}

command="${1:-check}"
shift || true
copy_source
case "$command" in
    check)
        cargo fmt --all --check
        check_licences &
        licences=$!
        cargo clippy --workspace --all-targets --locked -- -D warnings
        cargo test --workspace --locked
        wait "$licences"
        ;;
    test)
        cargo test --locked "$@"
        ;;
    deny)
        check_licences
        ;;
    build)
        cargo build --release --locked --package scribe-app
        cp /target/release/scribe-app /out/scribe
        ;;
    run)
        cargo build --locked --package scribe-app
        exec /target/debug/scribe-app "$@"
        ;;
    shell)
        exec bash "$@"
        ;;
    *)
        echo "Unknown command: $command (use check, test, deny, build, run or shell)" >&2
        exit 2
        ;;
esac
