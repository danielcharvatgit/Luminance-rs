# Builds the Arch Linux package (.pkg.tar.zst) with makepkg. Used by ../../build.py.
FROM archlinux:base-devel

RUN pacman -Syu --noconfirm --needed rust glib2 pkgconf \
 && pacman -Scc --noconfirm \
 && useradd -m builder
