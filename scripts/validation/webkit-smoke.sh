#!/usr/bin/env bash
# Test the built frontend in an ephemeral WebKit store. No app profile is opened.
set -euo pipefail
cd "$(dirname "$0")/../.."
test -f dist/index.html || { echo 'Run npm run build first' >&2; exit 1; }
python3 - <<'PY'
from functools import partial
from http.server import SimpleHTTPRequestHandler, ThreadingHTTPServer
import subprocess
import threading
with ThreadingHTTPServer(("127.0.0.1", 0), partial(SimpleHTTPRequestHandler, directory="dist")) as server:
    threading.Thread(target=server.serve_forever, daemon=True).start()
    subprocess.run(["swift", "tests/end-to-end/webkit.swift", f"http://127.0.0.1:{server.server_port}/"], check=True)
PY
