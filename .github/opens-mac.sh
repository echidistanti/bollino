#!/usr/bin/env bash
# Unpacks the app as people do, opens it and fails if it does not stay up. The picture goes in opened/.
set -euo pipefail
mkdir -p opened /tmp/app
ditto -x -k dist/*.zip /tmp/app
codesign --verify --deep --strict /tmp/app/Bollino.app
BOLLINO_HOME=/tmp/bollino-home /tmp/app/Bollino.app/Contents/MacOS/bollino "$PWD/tests/data" > opened/log.txt 2>&1 & pid=$!
sleep 20
screencapture -x opened/window.png || true
cat opened/log.txt
kill -0 $pid
kill $pid
