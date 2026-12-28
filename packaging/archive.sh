#!/usr/bin/env bash
# Run from the project root after cargo build --release --target <triple>.
set -euo pipefail
target=$1
binary="target/$target/release/Trayzers"
stage=$(mktemp -d)
trap 'rm -rf "$stage"' EXIT
mkdir -p target/dist

case "$target" in
    *-apple-darwin)
        packaging/macos-app.sh "$stage/Trayzers.app" "$binary"
        ditto -c -k --keepParent "$stage/Trayzers.app" "target/dist/Trayzers-$2.zip"
        bash packaging/macos-dmg.sh "$stage/Trayzers.app" "target/dist/Trayzers-$2.dmg"
        ;;
    *-pc-windows-msvc)
        mkdir "$stage/Trayzers"
        bash packaging/copy-notices.sh "$stage/Trayzers"
        cp "$binary.exe" "$stage/Trayzers/"
        python -m zipfile -c "target/dist/Trayzers-$2.zip" "$stage/Trayzers"
        ;;
    *-unknown-linux-gnu)
        mkdir "$stage/Trayzers"
        bash packaging/copy-notices.sh "$stage/Trayzers"
        cp "$binary" packaging/Trayzers.desktop "$stage/Trayzers/"
        cp packaging/Trayzers-256.png "$stage/Trayzers/Trayzers.png"
        tar -czf "target/dist/Trayzers-$2.tar.gz" -C "$stage" Trayzers
        ;;
    *)
        echo "Unsupported target: $target" >&2
        exit 1
        ;;
esac
