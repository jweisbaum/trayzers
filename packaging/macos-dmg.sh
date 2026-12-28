#!/usr/bin/env bash
# Wrap an existing signed app without changing its contents.
set -euo pipefail
app=$1
image=$2
stage=$(mktemp -d)
trap 'rm -rf "$stage"' EXIT

codesign --verify --deep --strict "$app"
chmod 755 "$stage"
ditto "$app" "$stage/Trayzers.app"
ln -s /Applications "$stage/Applications"
hdiutil create -ov -format UDZO -fs HFS+ -volname Trayzers \
    -srcfolder "$stage" "$image"
hdiutil verify "$image"
