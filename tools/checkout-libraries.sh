#!/usr/bin/env bash
# Run from any directory. Cargo expects both libraries beside the app checkout.
set -euo pipefail
cd "$(dirname "$0")/../.."

checkout_library() {
    local name=$1 revision=$2
    if [[ -e "$name" ]]; then
        if [[ ! -f "$name/Cargo.toml" ]]; then
            echo "Cannot use $PWD/$name without a Cargo.toml. Leaving it untouched." >&2
            exit 1
        fi
        echo "Keeping existing $PWD/$name"
        if [[ "$(git -C "$name" rev-parse HEAD 2>/dev/null || true)" != "$revision" ]]; then
            echo "This checkout differs from the tested revision $revision." >&2
        fi
        return
    fi

    git clone "https://github.com/jweisbaum/$name.git" "$name"
    if [[ "$(git -C "$name" rev-parse HEAD)" != "$revision" ]]; then
        git -C "$name" checkout --detach "$revision"
    fi
}

checkout_library sami3_rust e615d095c15a4d4fe4c46bb2d878ea2ab8ebcba6
checkout_library trayzerses_raytracers 8b0713a96340611574c83361a2cd88f3c1adda53
