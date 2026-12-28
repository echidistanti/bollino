#!/usr/bin/env bash
# Unpacks the app as people do, opens it and fails if it does not stay up. What it says goes in opened/.
# No picture: this runs on a Mac somebody uses, and it would show their screen.
set -euo pipefail
mkdir -p opened
work="$(mktemp -d)"; trap 'rm -rf "$work"' EXIT
ditto -x -k dist/*.zip "$work"
codesign --verify --deep --strict "$work/Bollino.app"
BOLLINO_HOME="$work/home" "$work/Bollino.app/Contents/MacOS/bollino" "$PWD/tests/data" > opened/log.txt 2>&1 & pid=$!
sleep 20
cat opened/log.txt
kill -0 $pid
kill $pid
