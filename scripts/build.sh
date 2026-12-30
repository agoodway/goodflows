#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/../cli"
python3 refresh_bundle.py --check
blood pkg fetch
blood build --release --frozen -o goodflows
