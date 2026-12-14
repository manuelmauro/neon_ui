#!/usr/bin/env bash
# Screenshots the web showcase (`just web`) in headless Chrome, drawing
# with SwiftShader, so it needs no display or GPU.
#
#   scripts/screenshot.sh <kit> <out.png> [height]
set -euo pipefail

kit=${1:-pastel}
out=$(cd "$(dirname "${2:-target/web/showcase.png}")" && pwd)/$(basename "${2:-target/web/showcase.png}")
height=${3:-1080}
port=${PORT:-8765}
# chrome-headless-shell (Playwright's, or `npx @puppeteer/browsers install
# chrome-headless-shell`) takes the window size it is given; Chrome's own
# headless mode keeps windows at least 500 px wide, wider than a phone.
chrome=${CHROME:-$(ls ~/Library/Caches/ms-playwright/chromium_headless_shell-*/chrome-headless-shell-*/chrome-headless-shell 2>/dev/null | tail -1)}
if [ -z "$chrome" ]; then
    echo "no chrome-headless-shell: set CHROME to one" >&2
    exit 1
fi

cd "$(dirname "$0")/../target/web"
python3 -m http.server "$port" --bind 127.0.0.1 >/dev/null 2>&1 &
server=$!
profile=$(mktemp -d)
trap 'kill $server; rm -rf "$profile"' EXIT
sleep 1

# Virtual time runs the page until it has nothing left to do or the
# budget is spent: long enough to load the wasm, the fonts and the
# patterns, and to settle every ease.
"$chrome" --use-angle=swiftshader --enable-unsafe-swiftshader \
    --user-data-dir="$profile" --hide-scrollbars \
    --window-size=412,"$height" --force-device-scale-factor=2 \
    --virtual-time-budget=60000 \
    --screenshot="$out" "http://127.0.0.1:$port/index.html?$kit" 2>/dev/null
echo "$out"
