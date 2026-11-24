# Builds the AppImage. The same file serves x86_64 and aarch64 (built with
# `docker build --platform linux/arm64`, under qemu): the AppImage tools are
# chosen by the image's architecture. Used by ../../build.py.
FROM rust:1-trixie

# linuxdeploy and appimagetool are unpacked instead of run as AppImages (no
# FUSE in containers). The AppImage magic in the ELF header padding (bytes
# 8-10) keeps qemu's binfmt handler from matching arm64 binaries, so it is
# cleared before running them once to unpack.
RUN apt-get update \
 && apt-get install -y --no-install-recommends \
      libglib2.0-dev pkg-config \
      ca-certificates curl desktop-file-utils file fuse3 squashfs-tools zsync \
 && ARCH=$(uname -m) \
 && curl -L --fail --output /usr/local/bin/linuxdeploy \
      "https://github.com/linuxdeploy/linuxdeploy/releases/download/continuous/linuxdeploy-$ARCH.AppImage" \
 && curl -L --fail --output /usr/local/bin/appimagetool \
      "https://github.com/AppImage/AppImageKit/releases/download/continuous/appimagetool-$ARCH.AppImage" \
 && for tool in linuxdeploy appimagetool; do \
      dd if=/dev/zero of=/usr/local/bin/$tool bs=1 seek=8 count=3 conv=notrunc 2>/dev/null \
      && chmod +x /usr/local/bin/$tool \
      && mkdir -p /opt/$tool && cd /opt/$tool \
      && /usr/local/bin/$tool --appimage-extract >/dev/null \
      && rm /usr/local/bin/$tool \
      && ln -s /opt/$tool/squashfs-root/AppRun /usr/local/bin/$tool \
      || exit 1; \
    done \
 && rm -rf /var/lib/apt/lists/*
