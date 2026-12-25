#!/usr/bin/env bash
# Use only fresh, bounded storage. Never pass a host disk to these tests.
set -euo pipefail
scratch=$(mktemp -d "${RUNNER_TEMP:-${TMPDIR:-/tmp}}/core-storage.XXXXXXXX")
volume="$scratch/volume"
mkdir "$volume"
disk=
mounted=false
cleanup() {
    if [[ -n "$disk" ]]; then diskutil eject "$disk" || return 1; fi
    if [[ "$mounted" == true ]]; then
        if [[ "$OSTYPE" == darwin* ]]; then
            hdiutil detach "$volume" || return 1
        else
            sudo umount "$volume" || return 1
        fi
    fi
    rm -rf "$scratch"
}
trap cleanup EXIT

# Cargo succeeds on an empty filter. Check the test name as well as its exit status.
run_storage_test() {
    cargo test --locked --workspace --lib --color never -- \
        --ignored --exact "$1" --test-threads=1 | tee "$scratch/result"
    grep -Fxq "test $1 ... ok" "$scratch/result"
}

case "$OSTYPE" in
    darwin*)
        hdiutil create -size 32m -fs HFS+ -volname CoreTest -type UDIF "$scratch/test.dmg"
        hdiutil attach -nobrowse -mountpoint "$volume" "$scratch/test.dmg"
        ;;
    linux*)
        sudo mount -t tmpfs -o "size=32m,uid=$(id -u),mode=0700,nodev,nosuid,noexec" tmpfs "$volume"
        ;;
    *) echo "Unsupported storage test platform" >&2; exit 1 ;;
esac
mounted=true
export CORE_TEST_VOLUME="$volume"
run_storage_test commands::interruption_tests::disk_full

if [[ "$OSTYPE" == darwin* ]]; then
    image="$scratch/source.img"
    dd if=/dev/urandom of="$image" bs=1048576 count=16
    CORE_TEST_DIGEST=$(shasum -a 256 "$image" | awk '{print $1}')
    export CORE_TEST_DIGEST
    # Select only the whole disk returned by this attach operation.
    attached=$(hdiutil attach -imagekey diskimage-class=CRawDiskImage -nomount -readonly "$image")
    disk=$(awk '$1 ~ /^\/dev\/disk[0-9]+$/ {print $1; exit}' <<<"$attached")
    [[ -n "$disk" ]] || { echo "Missing disposable disk" >&2; exit 1; }
    export CORE_TEST_DEVICE="$disk"
    run_storage_test commands::physical_media::readonly_device_round_trip
fi
