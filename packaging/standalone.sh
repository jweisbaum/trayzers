#!/usr/bin/env bash
# Run in the release directory. Use the exact binaries from the tested archives.
set -euo pipefail
unzip -p Trayzers-windows-x86_64.zip Trayzers/Trayzers.exe > Trayzers-windows-x86_64.exe
for arch in x86_64 arm64; do
    name="Trayzers-linux-$arch"
    tar -xOzf "$name.tar.gz" Trayzers/Trayzers > "$name"
    chmod +x "$name"
done

# Keep the notices available alongside the standalone downloads.
for notice in LICENSE SAMI-NOTICE APEXPY-LICENSE IONOTRACE-LICENSE PYRAYHF-LICENSE; do
    printf '=== %s ===\n\n' "$notice"
    unzip -p Trayzers-windows-x86_64.zip "Trayzers/$notice.txt"
    printf '\n\n'
done > Trayzers-NOTICES.txt
