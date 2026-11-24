#!/bin/sh
# Runs inside the luminance-rs-build-android container (see ../../build.py):
#   /src     the repository (read-only)
#   /target  caches: cargo, Gradle, the debug signing key (volume)
#   /out     where luminance-rs-<version>.apk is written
set -eu
VERSION=${VERSION:-$(sed -n 's/^version = "\(.*\)"/\1/p' /src/Cargo.toml | head -n1)}
export GRADLE_USER_HOME=/target/gradle-home
# Keep the debug signing key, so that new builds install over old ones.
# (Java takes the home directory from /etc/passwd, not from HOME.)
export HOME=/target/android-home
export ANDROID_USER_HOME="$HOME/.android"
mkdir -p "$ANDROID_USER_HOME"

# Gradle writes next to the sources: build from a copy.
WORK=/target/android-work
rm -rf "$WORK"
mkdir -p "$WORK/src"
cp -r /src/android "$WORK/android"
cp /src/src/levels.rs "$WORK/src/levels.rs"
cp /src/Cargo.toml "$WORK/Cargo.toml"
rm -rf "$WORK/android/app/build" "$WORK/android/.gradle" "$WORK/android/rust/target" "$WORK/android/app/src/main/jniLibs"

# --- Rust core for each ABI ------------------------------------------------------
TOOLCHAIN="$ANDROID_NDK_HOME/toolchains/llvm/prebuilt/linux-x86_64/bin"
API=26
export CARGO_TARGET_AARCH64_LINUX_ANDROID_LINKER="$TOOLCHAIN/aarch64-linux-android$API-clang"
export CARGO_TARGET_ARMV7_LINUX_ANDROIDEABI_LINKER="$TOOLCHAIN/armv7a-linux-androideabi$API-clang"
export CARGO_TARGET_X86_64_LINUX_ANDROID_LINKER="$TOOLCHAIN/x86_64-linux-android$API-clang"
cd "$WORK/android/rust"
cargo test --offline --locked --quiet --target-dir /target/android-rust-host
for pair in aarch64-linux-android:arm64-v8a armv7-linux-androideabi:armeabi-v7a x86_64-linux-android:x86_64; do
    triple=${pair%%:*}
    abi=${pair##*:}
    cargo build --release --offline --locked --target "$triple" --target-dir /target/android-rust
    mkdir -p "$WORK/android/app/src/main/jniLibs/$abi"
    cp "/target/android-rust/$triple/release/libluminance_android.so" "$WORK/android/app/src/main/jniLibs/$abi/"
done

# --- APK -------------------------------------------------------------------------
cd "$WORK/android"
gradle --no-daemon --quiet -PluminanceVersion="$VERSION" assembleRelease
cp app/build/outputs/apk/release/app-release.apk "/out/luminance-rs-$VERSION.apk"
"$ANDROID_HOME/build-tools/35.0.0/apksigner" verify "/out/luminance-rs-$VERSION.apk"
echo "dist/luminance-rs-$VERSION.apk"
