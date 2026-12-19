#!/usr/bin/env bash
# Wrap a Kuluu x86_64 Linux binary as an AppImage and check its glibc floor.
#
# Usage: packaging/linux/appimage.sh <kuluu-binary> <out.AppImage>
#
# The binary must already be built against glibc 2.35 or older (SteamOS floor):
# build it on Ubuntu 22.04 (CI runs on ubuntu-22.04; locally
# `KULUU_LINUX_FLAVOR=floor KULUU_LINUX_APPIMAGE=1 docker/build-linux.sh` does both steps). This script runs on x86_64 Linux only, because
# appimagetool is an x86_64 Linux program. Run it inside the build container
# on a Mac. It downloads two pinned tools into $KULUU_APPIMAGE_TOOLS
# (default build/appimage-tools) and checks their SHA-256. Nothing is committed.
#
# Not bundled: the Vulkan loader, ALSA, udev, Wayland, and X11 libraries come
# from the host, as on the Deck. The glibc check fails the build above 2.35.
set -euo pipefail

if [ "$#" -ne 2 ]; then
    echo "usage: $0 <kuluu-binary> <out.AppImage>" >&2
    exit 2
fi
binary=$1
output=$2
repo=$(cd "$(dirname "$0")/../.." && pwd)
tools=${KULUU_APPIMAGE_TOOLS:-"$repo/build/appimage-tools"}
app_id=io.github.jondwillis.kuluu
glibc_floor=2.35

appimagetool_url=https://github.com/AppImage/appimagetool/releases/download/1.9.0/appimagetool-x86_64.AppImage
appimagetool_sha256=46fdd785094c7f6e545b61afcfb0f3d98d8eab243f644b4b17698c01d06083d1
runtime_url=https://github.com/AppImage/type2-runtime/releases/download/20251108/runtime-x86_64
runtime_sha256=2fca8b443c92510f1483a883f60061ad09b46b978b2631c807cd873a47ec260d

if [ "$(uname -s)-$(uname -m)" != "Linux-x86_64" ]; then
    echo "appimage.sh needs x86_64 Linux (use KULUU_LINUX_FLAVOR=floor KULUU_LINUX_APPIMAGE=1 docker/build-linux.sh on a Mac)" >&2
    exit 1
fi

fetch() { # url sha256 dest
    if [ -f "$3" ] && echo "$2  $3" | sha256sum -c --status; then
        return
    fi
    curl --proto '=https' --tlsv1.2 -fsSL -o "$3.part" "$1"
    echo "$2  $3.part" | sha256sum -c --status || { echo "checksum mismatch for $1" >&2; rm -f "$3.part"; exit 1; }
    mv "$3.part" "$3"
}
mkdir -p "$tools"
fetch "$appimagetool_url" "$appimagetool_sha256" "$tools/appimagetool"
fetch "$runtime_url" "$runtime_sha256" "$tools/runtime-x86_64"
chmod +x "$tools/appimagetool"

python3 "$repo/scripts/check_glibc_floor.py" "$binary" --floor "$glibc_floor"

stage=$(mktemp -d)
trap 'rm -rf "$stage"' EXIT
appdir="$stage/Kuluu.AppDir"
mkdir -p "$appdir/usr/bin" "$appdir/usr/share/applications" "$appdir/usr/share/metainfo" "$appdir/usr/share/kuluu"
install -m 755 "$binary" "$appdir/usr/bin/kuluu"
cp "$repo/packaging/linux/$app_id.desktop" "$appdir/usr/share/applications/"
cp "$repo/packaging/linux/$app_id.desktop" "$appdir/"
cp "$repo/packaging/linux/$app_id.metainfo.xml" "$appdir/usr/share/metainfo/"
cp "$repo/packaging/steamdeck/controller_neptune.vdf" "$appdir/usr/share/kuluu/"
for size in 16 24 32 48 64 128 256 512; do
    destination="$appdir/usr/share/icons/hicolor/${size}x${size}/apps"
    mkdir -p "$destination"
    cp "$repo/kuluu/assets/branding/png/kuluu-$size.png" "$destination/$app_id.png"
done
cp "$repo/kuluu/assets/branding/png/kuluu-256.png" "$appdir/$app_id.png"
python3 "$repo/scripts/package-notices.py" "$appdir/THIRD_PARTY_NOTICES" native-window
cp -R "$appdir/THIRD_PARTY_NOTICES" "$appdir/usr/share/kuluu/THIRD_PARTY_NOTICES"
cat > "$appdir/AppRun" <<'RUN'
#!/bin/sh
here=$(dirname "$(readlink -f "$0")")
exec "$here/usr/bin/kuluu" "$@"
RUN
chmod 755 "$appdir/AppRun"

mkdir -p "$(dirname "$output")"
ARCH=x86_64 APPIMAGE_EXTRACT_AND_RUN=1 "$tools/appimagetool" --no-appstream \
    --runtime-file "$tools/runtime-x86_64" "$appdir" "$output"
chmod 755 "$output"
echo "AppImage: $output ($(du -h "$output" | cut -f1))"
