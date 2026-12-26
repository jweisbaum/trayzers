#!/bin/bash
# Run from the project root with one native binary or both architectures.
set -eu
if [ "$#" -lt 2 ]; then
    echo "Usage: $0 path/to/Trayzers.app binary [second-binary]" >&2
    exit 1
fi
app=$1
shift
resources="$app/Contents/Resources"
exe="$app/Contents/MacOS/Trayzers"
mkdir -p "$app/Contents/MacOS" "$resources"
cp packaging/Info.plist "$app/Contents/"
cp packaging/Trayzers.icns "$resources/"
cp ../sami3_rust/NOTICE "$resources/SAMI-NOTICE.txt"
cp ../sami3_rust/reference/igrf14/APEXPY-LICENSE "$resources/APEXPY-LICENSE.txt"
cp ../trayzerses_raytracers/src/ionotrace/LICENSE "$resources/IONOTRACE-LICENSE.txt"
cp ../trayzerses_raytracers/PYRAYHF-LICENSE "$resources/PYRAYHF-LICENSE.txt"
if [ "$#" -eq 1 ]; then
    cp "$1" "$exe"
else
    lipo -create -output "$exe" "$@"
fi
codesign --force --sign - --timestamp=none "$app"
codesign --verify --deep --strict "$app"
