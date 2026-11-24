#!/bin/sh
# Runs inside the luminance-rs-build-appimage container (see ../../build.py):
#   /src     the repository (read-only, crates vendored in /src/vendor)
#   /target  cargo target directory (cached volume)
#   /out     where the AppImage is written
set -eu

VERSION=${VERSION:-$(sed -n 's/^version = "\(.*\)"/\1/p' /src/Cargo.toml | head -n1)}
APP_ID=cz.luminance_rs.Luminance_Rs
ARCH=$(uname -m)
APPDIR=/tmp/luminance-rs.AppDir

rm -rf "$APPDIR"
cd /src
LUMINANCE_PACKAGE=appimage cargo build --release --locked --offline --target-dir /target

install -Dm755 /target/release/luminance-rs "$APPDIR/usr/bin/luminance-rs"
install -Dm644 "data/$APP_ID.desktop" "$APPDIR/usr/share/applications/$APP_ID.desktop"
install -Dm644 "data/$APP_ID.metainfo.xml" "$APPDIR/usr/share/metainfo/$APP_ID.metainfo.xml"
install -Dm644 "data/$APP_ID.service" "$APPDIR/usr/share/dbus-1/services/$APP_ID.service"
install -Dm644 "data/icons/$APP_ID.svg" "$APPDIR/usr/share/icons/hicolor/scalable/apps/$APP_ID.svg"
install -Dm644 "data/icons/$APP_ID-symbolic.svg" "$APPDIR/usr/share/icons/hicolor/symbolic/apps/$APP_ID-symbolic.svg"
cp "data/icons/$APP_ID.svg" "$APPDIR/$APP_ID.svg"
ln -sf "$APP_ID.svg" "$APPDIR/.DirIcon"

export APPIMAGE_EXTRACT_AND_RUN=1
linuxdeploy \
    --appdir="$APPDIR" \
    --executable="$APPDIR/usr/bin/luminance-rs" \
    --desktop-file="$APPDIR/usr/share/applications/$APP_ID.desktop" \
    --icon-file="$APPDIR/usr/share/icons/hicolor/scalable/apps/$APP_ID.svg"
# OpenGL/EGL, Wayland, X11 and xkbcommon are dlopen()ed from the host, as
# they have to match its graphics driver and display server.

mkdir -p /out
# Build inside the container, then copy: appimagetool's chmod fails on some
# mounts (sshfs) that /out may be.
appimagetool --no-appstream "$APPDIR" "/tmp/luminance-rs-$VERSION-$ARCH.AppImage"
rm -f "/out/luminance-rs-$VERSION-$ARCH.AppImage"
cp "/tmp/luminance-rs-$VERSION-$ARCH.AppImage" /out/
