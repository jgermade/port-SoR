#!/bin/bash
# Makes dist/index.html: the game for the browser in one file, without anything from a ROM. Whoever plays has to choose theirs.
set -euo pipefail
cd "$(dirname "$0")/.."
rustup target add wasm32-unknown-unknown 2> /dev/null
cargo build --locked --release --quiet -p port-sor-web --target wasm32-unknown-unknown
mkdir -p dist
python3 - <<'PY'
import base64, pathlib
code = pathlib.Path("target/wasm32-unknown-unknown/release/port_sor_web.wasm").read_bytes()
page = pathlib.Path("crates/web/page/index.html").read_text()
assert page.count("WASM_IN_BASE64") == 1
# Whoever gets the page gets the licenses of what is in it.
notices = "\n".join(pathlib.Path(name).read_text() for name in ("LICENSE", "LICENSE-ymfm.txt"))
assert "--" not in notices
page = page.replace("<html ", f"<!--\n{notices}-->\n<html ", 1)
pathlib.Path("dist/index.html").write_text(page.replace("WASM_IN_BASE64", base64.b64encode(code).decode()))
PY
echo "dist/index.html: $(stat -c %s dist/index.html) bytes"
