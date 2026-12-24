#!/bin/bash
# Rebuild desktop icon sizes on macOS with ImageMagick and iconutil.
set -eu
cd "$(dirname "$0")/.."
work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT
iconset="$work/Trayzers.iconset"
mkdir "$iconset"
for size in 16 32 128 256 512; do
    for scale in 1 2; do
        pixels=$((size * scale))
        name="icon_${size}x${size}"
        if [ "$scale" = 2 ]; then name="${name}@2x"; fi
        magick assets/Trayzers.png -resize "${pixels}x${pixels}" -strip "PNG32:$iconset/$name.png"
    done
done
cp "$iconset/icon_256x256.png" packaging/Trayzers-256.png
iconutil -c icns -o packaging/Trayzers.icns "$iconset"
magick assets/Trayzers.png -define icon:auto-resize=256,128,64,48,32,24,16 packaging/Trayzers.ico
