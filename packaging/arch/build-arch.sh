#!/bin/sh
# Runs inside the luminance-rs-build-arch container (see ../../build.py):
#   /src     the repository (read-only, crates vendored in /src/vendor)
#   /target  cargo target directory (cached volume)
#   /out     where the .pkg.tar.zst is written
set -eu
VERSION=${VERSION:-$(sed -n 's/^version = "\(.*\)"/\1/p' /src/Cargo.toml | head -n1)}
# pkgver may not contain "-": "2.1.0-rc.1" -> "2.1.0rc.1" (sorts before 2.1.0
# with vercmp), build metadata is dropped.
PKGVER=$(printf '%s' "$VERSION" | sed -e 's/+.*//' -e 's/-//g')
WORK=$(mktemp -d)
sed "s/@PKGVER@/$PKGVER/" /src/packaging/arch/PKGBUILD > "$WORK/PKGBUILD"
cp /src/packaging/arch/luminance-rs.install "$WORK/"
# makepkg refuses to run as root: build as "builder" into a directory of the
# container (/out may be a mount that does not allow chown), then copy.
PKGOUT=$(mktemp -d)
mkdir -p /target/arch
chown -R builder "$WORK" /target/arch "$PKGOUT"
cd "$WORK"
su builder -c "LUMINANCE_SRC=/src CARGO_TARGET_DIR=/target/arch CARGO_HOME=/target/arch/cargo-home \
    PKGDEST=$PKGOUT makepkg --noconfirm --nodeps --clean"
cp "$PKGOUT"/luminance-rs-"$PKGVER"-*.pkg.tar.zst /out/
ls /out/luminance-rs-"$PKGVER"-*.pkg.tar.zst
