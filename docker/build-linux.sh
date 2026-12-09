#!/usr/bin/env bash
# Build `kuluu` for x86_64 Linux (Steam Deck) on an Apple Silicon Mac in an
# amd64 container on OrbStack (Rosetta, no QEMU).
#
# Usage:  docker/build-linux.sh [cargo-args...]
#   default: build --release --locked -p kuluu --no-default-features
#            --features native-window
#   `--no-default-features` keeps dlss out: the container has no DLSS SDK.
#
# Output: build/deck/kuluu, stripped. build/ is git-ignored.
#
# Design:
#  * A native x86_64 rustc and clang run under Rosetta. That avoids
#    cross-compiling the cxx/Recast C++ bridge.
#  * The source subset is rsynced to a stage directory under $HOME, which
#    OrbStack bind-mounts reliably, and mounted read-only. The host target/
#    stays untouched. The crate cache and the Linux target dir are named volumes.
#  * CXXFLAGS is forced empty so a dev-machine -isysroot cannot reach the
#    container's clang. Cargo's [env] never overrides a variable already set.
#  * Host build slots and kache (scripts/cargo.py) do not apply. The container
#    uses the OrbStack VM's CPUs. Raise them with `orbctl config set cpu N`.
set -euo pipefail

REPO="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
IMAGE="kuluu-linux-build"
PLATFORM="linux/amd64"
STAGE="${KULUU_LINUX_STAGE:-$HOME/.cache/kuluu-linux-src}"
CARGO_VOL="kuluu-linux-cargo"
TARGET_VOL="kuluu-linux-target"
OUT="$REPO/build/deck"
# The trial server shares this docker CLI, so pin the context explicitly.
export DOCKER_CONTEXT="${KULUU_DOCKER_CONTEXT:-orbstack}"

CARGO_ARGS=("$@")
if [ "${#CARGO_ARGS[@]}" -eq 0 ]; then
    CARGO_ARGS=(build --release --locked -p kuluu --no-default-features --features native-window)
fi

RUST_TOOLCHAIN="$(sed -n 's/^channel *= *"\(.*\)"/\1/p' "$REPO/rust-toolchain.toml")"
: "${RUST_TOOLCHAIN:?no channel in rust-toolchain.toml}"

docker info >/dev/null 2>&1 || { echo "!! docker context $DOCKER_CONTEXT is unreachable. Start OrbStack." >&2; exit 1; }

echo ">> [1/4] staging build source into $STAGE..."
mkdir -p "$STAGE"
# Cargo reads the crates, vendored patches, vendor/server (build.rs inputs),
# docs and packaging (include_str!), and the lockfile. The pinned reference,
# research, scratch trees, and trial output are large and unused.
rsync -a --delete \
    --exclude='/target/' --exclude='/build/' --exclude='/.git/' \
    --exclude='/reference/' --exclude='/research/' \
    --exclude='/artifacts/' --exclude='/scratch/' --exclude='/scratchpad/' \
    --exclude='/tmp/' --exclude='/shots/' --exclude='/s1/' --exclude='/f/' \
    --exclude='/scripts/' --exclude='/.beads/' --exclude='/.agents/' \
    --exclude='/.claude/' --exclude='/docs/trial-goldens/' \
    --exclude='/kuluu-viewer-wasm/dist/' \
    --exclude='/*.png' --exclude='*.gz' --exclude='.DS_Store' --exclude='._*' \
    "$REPO/" "$STAGE/"

echo ">> [2/4] building amd64 toolchain image ($IMAGE, rust $RUST_TOOLCHAIN)..."
docker build --platform "$PLATFORM" --build-arg "RUST_TOOLCHAIN=$RUST_TOOLCHAIN" \
    -f "$REPO/docker/Dockerfile.linux-build" -t "$IMAGE" "$REPO/docker"

echo ">> [3/4] cargo ${CARGO_ARGS[*]}  (x86_64 under Rosetta)"
docker run --rm -t --platform "$PLATFORM" \
    -v "$STAGE":/src:ro \
    -v "$CARGO_VOL":/opt/cargo/registry \
    -v "$TARGET_VOL":/target \
    -e CARGO_TARGET_DIR=/target \
    -e CXXFLAGS= \
    -e CXX=g++ \
    -w /src \
    "$IMAGE" \
    bash -euo pipefail -c 'cargo "$@"; strip -s /target/release/kuluu -o /target/kuluu.stripped; ls -lh /target/release/kuluu /target/kuluu.stripped' _ "${CARGO_ARGS[@]}"

echo ">> [4/4] extracting binary to build/deck/kuluu..."
mkdir -p "$OUT"
docker run --rm --platform "$PLATFORM" -v "$TARGET_VOL":/target "$IMAGE" \
    cat /target/kuluu.stripped > "$OUT/kuluu"
chmod +x "$OUT/kuluu"
echo ">> done. $(ls -lh "$OUT/kuluu" | awk '{print $5}')  $OUT/kuluu"
