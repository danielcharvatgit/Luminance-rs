# Builds the .deb on Debian 13 (trixie). The app links only GLib/GIO; the
# window libraries (OpenGL/EGL, Wayland, X11, xkbcommon) are loaded at run
# time. Used by ../../build.sh.
FROM rust:1-trixie

RUN apt-get update \
 && apt-get install -y --no-install-recommends \
      libglib2.0-dev pkg-config dpkg-dev \
 && rm -rf /var/lib/apt/lists/*
