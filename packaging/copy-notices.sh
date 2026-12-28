#!/usr/bin/env bash
# Run from the project root for each desktop distribution.
set -euo pipefail
cp LICENSE "$1/LICENSE.txt"
cp ../sami3_rust/NOTICE "$1/SAMI-NOTICE.txt"
cp ../sami3_rust/reference/igrf14/APEXPY-LICENSE "$1/APEXPY-LICENSE.txt"
cp ../trayzerses_raytracers/src/ionotrace/LICENSE "$1/IONOTRACE-LICENSE.txt"
cp ../trayzerses_raytracers/PYRAYHF-LICENSE "$1/PYRAYHF-LICENSE.txt"
