# Cross-compiles Luminance Rust for Windows on x86_64 and ARM64: llvm-mingw
# (UCRT) as C toolchain and linker. The program needs only Windows' own DLLs
# (the window, egui, uses Windows' OpenGL), so a single .exe runs as is. The
# installer is made by iscc.Dockerfile. Used by ../../build.py.
FROM rust:1-trixie

RUN apt-get update \
 && apt-get install -y --no-install-recommends \
      xz-utils python3 librsvg2-bin \
 && rm -rf /var/lib/apt/lists/*

ARG LLVM_MINGW=20261020
RUN curl -fsSL "https://github.com/mstorsjo/llvm-mingw/releases/download/${LLVM_MINGW}/llvm-mingw-${LLVM_MINGW}-ucrt-ubuntu-22.04-x86_64.tar.xz" \
      | tar -xJ -C /opt \
 && mv /opt/llvm-mingw-* /opt/llvm-mingw
ENV PATH=/opt/llvm-mingw/bin:$PATH

RUN rustup target add x86_64-pc-windows-gnullvm aarch64-pc-windows-gnullvm \
 && rustup component add clippy

ENV CARGO_TARGET_X86_64_PC_WINDOWS_GNULLVM_LINKER=x86_64-w64-mingw32-clang \
    CC_x86_64_pc_windows_gnullvm=x86_64-w64-mingw32-clang \
    CARGO_TARGET_AARCH64_PC_WINDOWS_GNULLVM_LINKER=aarch64-w64-mingw32-clang \
    CC_aarch64_pc_windows_gnullvm=aarch64-w64-mingw32-clang
