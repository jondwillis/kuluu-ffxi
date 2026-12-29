#!/usr/bin/env bash
# Build `kuluu` for x86_64 Linux (Steam Deck) on an Apple Silicon Mac in an
# amd64 container on OrbStack (Rosetta, no QEMU).
#
# Usage:  docker/build-linux.sh [cargo-args...]
#   default: build --profile dist --locked -p kuluu --no-default-features
#            --features native-window --target x86_64-unknown-linux-gnu
#   `--no-default-features` keeps dlss out: the container has no DLSS SDK.
#   The dist profile links with thin LTO. KULUU_LINUX_CPU=znver2 also tunes the
#   code for one CPU, here the Steam Deck; such a binary needs that CPU or a later one.
#   Other cargo args need KULUU_LINUX_BIN, the path of the binary they write.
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
#  * KULUU_LINUX_FLAVOR=floor builds on ubuntu:22.04 (glibc 2.35, the SteamOS
#    floor) with its own image and volumes, and writes build/deck-floor/kuluu.
#    Add KULUU_LINUX_APPIMAGE=1 to wrap that binary as build/deck-floor/Kuluu-x86_64.AppImage
#    with packaging/linux/appimage.sh, which also runs scripts/check_glibc_floor.py.
#  * Host build slots and kache (scripts/cargo.py) do not apply. The container
#    uses the OrbStack VM's CPUs. Raise them with `orbctl config set cpu N`.
set -euo pipefail

REPO="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
FLAVOR="${KULUU_LINUX_FLAVOR:-default}"
BASE_IMAGE="debian:bookworm-slim"
SUFFIX=""
OUT_NAME="deck"
case "$FLAVOR" in
    default) ;;
    floor) BASE_IMAGE="ubuntu:22.04"; SUFFIX="-floor"; OUT_NAME="deck-floor" ;;
    *) echo "!! unknown KULUU_LINUX_FLAVOR $FLAVOR (default or floor)" >&2; exit 1 ;;
esac
IMAGE="kuluu-linux-build$SUFFIX"
PLATFORM="linux/amd64"
STAGE="${KULUU_LINUX_STAGE:-$HOME/.cache/kuluu-linux-src$SUFFIX}"
CARGO_VOL="kuluu-linux-cargo$SUFFIX"
TARGET_VOL="kuluu-linux-target$SUFFIX"
OUT="$REPO/build/$OUT_NAME"
# The trial server shares this docker CLI, so pin the context explicitly.
export DOCKER_CONTEXT="${KULUU_DOCKER_CONTEXT:-orbstack}"

CARGO_ARGS=("$@")
TRIPLE="x86_64-unknown-linux-gnu"
if [ "${#CARGO_ARGS[@]}" -eq 0 ]; then
    CARGO_ARGS=(build --profile dist --locked -p kuluu --no-default-features --features native-window
        --target "$TRIPLE")
    LINUX_BIN="/target/$TRIPLE/dist/kuluu"
else
    LINUX_BIN="${KULUU_LINUX_BIN:?set it to the binary path that these cargo args write}"
fi
# With --target these flags leave build scripts alone, which run under Rosetta.
LINUX_RUSTFLAGS="${KULUU_LINUX_CPU:+-C target-cpu=$KULUU_LINUX_CPU}"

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
docker build --platform "$PLATFORM" --build-arg "RUST_TOOLCHAIN=$RUST_TOOLCHAIN" --build-arg "BASE_IMAGE=$BASE_IMAGE" \
    -f "$REPO/docker/Dockerfile.linux-build" -t "$IMAGE" "$REPO/docker"

# The stage has no .git, so kuluu/build.rs cannot name the source for the launcher footer.
if [ -z "${KULUU_BUILD_SOURCE:-}" ] && COMMIT="$(git -C "$REPO" rev-parse --short=9 HEAD 2>/dev/null)"; then
    KULUU_BUILD_SOURCE="$COMMIT"
    if [ -n "$(git -C "$REPO" status --porcelain --untracked-files=no)" ]; then
        KULUU_BUILD_SOURCE="$COMMIT-dirty"
    elif git -C "$REPO" describe --exact-match --tags --match 'v*' HEAD >/dev/null 2>&1; then
        KULUU_BUILD_SOURCE="release"
    fi
fi

echo ">> [3/4] cargo ${CARGO_ARGS[*]}  (x86_64 under Rosetta)"
docker run --rm -t --platform "$PLATFORM" \
    -v "$STAGE":/src:ro \
    -v "$CARGO_VOL":/opt/cargo/registry \
    -v "$TARGET_VOL":/target \
    -e CARGO_TARGET_DIR=/target \
    -e CXXFLAGS= \
    -e CXX=g++ \
    -e KULUU_BUILD_SOURCE="${KULUU_BUILD_SOURCE:-}" \
    -e CARGO_TARGET_X86_64_UNKNOWN_LINUX_GNU_RUSTFLAGS="$LINUX_RUSTFLAGS" \
    -e LINUX_BIN="$LINUX_BIN" \
    -w /src \
    "$IMAGE" \
    bash -euo pipefail -c 'rm -f "$LINUX_BIN" /target/kuluu.stripped; cargo "$@"; strip -s "$LINUX_BIN" -o /target/kuluu.stripped; ls -lh "$LINUX_BIN" /target/kuluu.stripped' _ "${CARGO_ARGS[@]}"

echo ">> [4/4] extracting binary to ${OUT#"$REPO"/}/kuluu..."
mkdir -p "$OUT"
docker run --rm --platform "$PLATFORM" -v "$TARGET_VOL":/target "$IMAGE" \
    cat /target/kuluu.stripped > "$OUT/kuluu"
chmod +x "$OUT/kuluu"
echo ">> done. $(ls -lh "$OUT/kuluu" | awk '{print $5}')  $OUT/kuluu"

if [ "${KULUU_LINUX_APPIMAGE:-0}" = "1" ]; then
    [ "$FLAVOR" = "floor" ] || { echo "!! KULUU_LINUX_APPIMAGE=1 needs KULUU_LINUX_FLAVOR=floor" >&2; exit 1; }
    echo ">> wrapping the AppImage and checking the glibc floor..."
    docker run --rm -t --platform "$PLATFORM" \
        -v "$REPO":/repo:ro -v "$OUT":/out \
        -v "kuluu-appimage-tools":/tools \
        -e KULUU_APPIMAGE_TOOLS=/tools \
        "$IMAGE" /repo/packaging/linux/appimage.sh /out/kuluu /out/Kuluu-x86_64.AppImage
    echo ">> AppImage: $OUT/Kuluu-x86_64.AppImage"
fi
