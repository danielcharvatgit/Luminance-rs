#!/bin/sh
# Renders the launcher icons from the app's SVG (needs rsvg-convert):
#   sh android/docker/make-icons.sh
set -eu
cd "$(dirname "$0")/../.."
SVG=data/icons/io.github.luminance_rs.Luminance.svg
for pair in mdpi:48 hdpi:72 xhdpi:96 xxhdpi:144 xxxhdpi:192; do
    dir=android/app/src/main/res/mipmap-${pair%%:*}
    mkdir -p "$dir"
    rsvg-convert -w "${pair##*:}" -h "${pair##*:}" "$SVG" -o "$dir/ic_launcher.png"
done
