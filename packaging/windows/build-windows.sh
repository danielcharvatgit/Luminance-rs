#!/bin/sh
# Runs inside the luminance-rs-build-windows container (see ../../build.py):
#   /src     the repository (read-only, crates vendored in /src/vendor)
#   /target  cargo target directory (cached volume)
#   /out     output: luminance-rs/ (the application folder), luminance.iss
#            (Inno Setup script for it) and the portable single-file .exe
# ARCH=x86_64 (default) or aarch64 (Windows on ARM).
set -eu

APP_ID=cz.luminance_rs.Luminance_Rs
ARCH=${ARCH:-x86_64}
case "$ARCH" in
    x86_64)  TARGET=x86_64-pc-windows-gnullvm;  TRIPLE=x86_64-w64-mingw32;  ISS_ARCH=x64compatible; SUFFIX="" ;;
    aarch64) TARGET=aarch64-pc-windows-gnullvm; TRIPLE=aarch64-w64-mingw32; ISS_ARCH=arm64;        SUFFIX="-arm64" ;;
    *) echo "build-windows.sh: unknown ARCH '$ARCH'" >&2; exit 1 ;;
esac
VERSION=${VERSION:-$(sed -n 's/^version = "\(.*\)"/\1/p' /src/Cargo.toml | head -n1)}
# Windows version fields are numeric: MAJOR.MINOR.PATCH(.0) of the semver.
NUMERIC=$(printf '%s' "$VERSION" | sed 's/[-+].*//')
HERE=/src/packaging/windows
WORK=$(mktemp -d)
trap 'rm -rf "$WORK"' EXIT

# --- Icon and version resource ------------------------------------------------
mkdir -p "$WORK/res"
pngs=""
for size in 16 20 24 32 40 48 64 128 256; do
    rsvg-convert -w $size -h $size "/src/data/icons/$APP_ID.svg" -o "$WORK/res/$size.png"
    pngs="$pngs $WORK/res/$size.png"
done
# shellcheck disable=SC2086
python3 "$HERE/make-ico.py" "$WORK/res/luminance.ico" $pngs
IFS=. read -r V1 V2 V3 <<VER
$NUMERIC
VER
sed -e "s/@VERSION@/$VERSION/g" -e "s/@V1@/$V1/g" -e "s/@V2@/$V2/g" -e "s/@V3@/$V3/g" \
    "$HERE/luminance.rc" > "$WORK/res/luminance.rc"
(cd "$WORK/res" && $TRIPLE-windres luminance.rc -O coff -o luminance-res.o)
# Fixed path, so cargo's cache is not invalidated by a changing RUSTFLAGS.
mkdir -p "/target/windows-res-$ARCH"
cmp -s "$WORK/res/luminance-res.o" "/target/windows-res-$ARCH/luminance-res.o" \
    || cp "$WORK/res/luminance-res.o" "/target/windows-res-$ARCH/luminance-res.o"

# --- Build --------------------------------------------------------------------
cd /src
LUMINANCE_PACKAGE=windows RUSTFLAGS="-C link-arg=/target/windows-res-$ARCH/luminance-res.o" \
    cargo build --release --locked --offline --target $TARGET --target-dir /target
EXE="/target/$TARGET/release/luminance-rs.exe"

# The portable .exe must run on its own: only Windows' DLLs may be imported.
python3 - "$EXE" <<'PY'
import re, subprocess, sys
out = subprocess.run(["llvm-objdump", "-p", sys.argv[1]], capture_output=True, text=True, check=True).stdout
dlls = sorted({l.split(":", 1)[1].strip().lower() for l in out.splitlines() if l.strip().startswith("DLL Name:")})
system = re.compile(r"^(api-ms-win-.*|kernel32|user32|gdi32|dxva2|shlwapi|ntdll|dwmapi|ole32|oleaut32|shell32|"
                    r"bcryptprimitives|bcrypt|opengl32|advapi32|imm32|uxtheme|comctl32|comdlg32|winmm|ws2_32|"
                    r"userenv|crypt32|secur32|version|setupapi|cfgmgr32|powrprof|propsys|dxgi|d3d11|wbemuuid)\.dll$")
foreign = [d for d in dlls if not system.match(d)]
if foreign:
    sys.exit("build-windows.sh: the executable needs non-system DLLs: " + ", ".join(foreign))
print(f"  imports only Windows DLLs ({len(dlls)})")
PY

# --- Application folder (for the installer) -----------------------------------
APP="$WORK/luminance-rs"
mkdir -p "$APP/bin"
cp "$EXE" "$APP/bin/"
# Same program as a console executable, for terminals and scripts.
cp "$APP/bin/luminance-rs.exe" "$APP/bin/luminance-rs-cli.exe"
python3 "$HERE/set-subsystem.py" "$APP/bin/luminance-rs-cli.exe" 3
cp /src/LICENSE "$APP/LICENSE.txt"
cp "$WORK/res/luminance.ico" "$APP/"
# Tells the program that it was installed (src/package.rs); the portable .exe,
# the same program, has no such file next to it.
echo "Windows installer" > "$APP/package.txt"

# --- Output -------------------------------------------------------------------
rm -rf /out/Luminance /out/luminance-rs
cp -r "$APP" /out/luminance-rs
sed -e "s/^  #define AppVersion \".*\"/  #define AppVersion \"$VERSION\"/" \
    -e "s/^  #define AppNumericVersion \".*\"/  #define AppNumericVersion \"$NUMERIC.0\"/" \
    -e "s/^  #define AppArch \".*\"/  #define AppArch \"$ISS_ARCH\"/" \
    -e "s/^  #define AppSuffix \".*\"/  #define AppSuffix \"$SUFFIX\"/" \
    "$HERE/luminance.iss" > /out/luminance.iss
PORTABLE="luminance-rs-$VERSION$SUFFIX-portable.exe"
cp "$EXE" "/out/$PORTABLE"
echo "Windows ($ARCH) application folder: luminance-rs/, portable executable: $PORTABLE"
