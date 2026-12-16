#!/usr/bin/env python3
"""Local-only UI for one trusted Rust notebook. No web framework required."""
import argparse
import hashlib
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
import json
from pathlib import Path
import secrets
import stat
import subprocess
import signal
import tempfile
import os
import threading

ROOT = Path(__file__).resolve().parent
MAX_SOURCE = 1024 * 1024
STATIC = {"/app.js": ("app.js", "text/javascript"), "/style.css": ("style.css", "text/css")}

class App:
    def __init__(self, path, executable):
        self.path = path
        self.executable = executable
        self.token = secrets.token_urlsafe(32)
        self.lock = threading.Lock()
        self.process = None

    def engine(self, data):
        if self.process is None:
            self.process = subprocess.Popen(
                [self.executable, self.path, "auto-engine"],
                stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True, encoding="utf-8",
            )
        try:
            self.process.stdin.write(json.dumps(data) + "\n")
            self.process.stdin.flush()
            line = self.process.stdout.readline()
            if not line:
                raise RuntimeError("Notebook engine stopped. The session cache is gone; retry to start fresh.")
            return json.loads(line)
        except (BrokenPipeError, json.JSONDecodeError, RuntimeError):
            self.close()
            raise RuntimeError("Notebook engine stopped. Retry to start a fresh session.") from None

    def close(self):
        if self.process:
            self.process.stdin.close()
            try:
                self.process.wait(timeout=3)
            except subprocess.TimeoutExpired:
                self.process.terminate()
                self.process.wait(timeout=3)
            self.process.stdout.close()
            self.process = None

    def snapshot(self):
        if not self.path.is_file() or self.path.is_symlink():
            raise ValueError("The selected notebook must remain a regular .rs file.")
        with self.path.open("rb") as src:
            raw = src.read(MAX_SOURCE + 1)
        if len(raw) > MAX_SOURCE:
            raise ValueError("Notebook exceeds 1 MiB.")
        return raw, hashlib.sha256(raw).hexdigest()

    def edit(self, data, raw, revision):
        if data.get("revision") != revision:
            raise ValueError("Source changed on disk. Copy your edits, then reload before saving.")
        source = data.get("source")
        if not isinstance(source, str):
            raise ValueError("Expected Rust source.")
        if b"\r\n" in raw and b"\n" not in raw.replace(b"\r\n", b""):
            source = source.replace("\r\n", "\n").replace("\n", "\r\n")
        body = source.encode("utf-8")
        if len(body) > MAX_SOURCE:
            raise ValueError("Notebook exceeds 1 MiB.")
        mode = stat.S_IMODE(self.path.stat().st_mode)
        with tempfile.NamedTemporaryFile(dir=self.path.parent, prefix=".rnb-save-", delete=False) as tmp:
            name = tmp.name
        try:
            with open(name, "wb") as file:
                file.write(body)
            os.chmod(name, mode)
            if self.snapshot()[1] != revision:
                raise ValueError("Source changed while saving. Copy your edits and reload.")
            os.replace(name, self.path)
        finally:
            if os.path.exists(name):
                os.unlink(name)

    def request(self, data):
        with self.lock:
            action = data.get("action")
            if action not in {"state", "save", "run", "invalidate", "reset"}:
                raise ValueError("Unknown action.")
            raw, revision = self.snapshot()
            if action == "save":
                self.edit(data, raw, revision)
                raw, revision = self.snapshot()
                data = {"action": "state"}
            elif action != "state" and data.get("revision") != revision:
                raise ValueError("Source changed on disk. Reload source before running.")
            # Run the exact revision checked by this request. The engine
            # rejects a mismatch before it will compile or execute.
            data["expected_source"] = raw.decode("utf-8")
            state = self.engine(data)
            verified, latest_revision = self.snapshot()
            if latest_revision != revision:
                raise ValueError("Source changed during this operation. Reload to see the latest notebook.")
            state.update(name=self.path.name, revision=revision, source=verified.decode("utf-8"))
            return state

class Server(ThreadingHTTPServer):
    daemon_threads = True

class Handler(BaseHTTPRequestHandler):
    def send_bytes(self, status, content, mime):
        self.send_response(status)
        self.send_header("Content-Type", mime + "; charset=utf-8")
        self.send_header("Content-Length", str(len(content)))
        self.send_header("Cache-Control", "no-store")
        self.send_header("X-Content-Type-Options", "nosniff")
        self.send_header("Referrer-Policy", "no-referrer")
        self.send_header("Content-Security-Policy", "default-src 'none'; script-src 'self'; style-src 'self'; connect-src 'self'; base-uri 'none'; form-action 'none'; frame-ancestors 'none'")
        self.end_headers()
        self.wfile.write(content)

    def send_json(self, status, payload):
        self.send_bytes(status, json.dumps(payload).encode("utf-8"), "application/json")

    def same_host(self):
        return self.headers.get("Host") == self.server.expected_host

    def do_GET(self):
        if not self.same_host():
            self.send_json(403, {"error": "Use the local address printed in the terminal."})
        elif self.path == "/":
            html = (ROOT / "web/index.html").read_text().replace("{{TOKEN}}", self.server.app.token)
            self.send_bytes(200, html.encode("utf-8"), "text/html")
        elif self.path in STATIC:
            filename, mime = STATIC[self.path]
            self.send_bytes(200, (ROOT / "web" / filename).read_bytes(), mime)
        else:
            self.send_json(404, {"error": "Not found."})

    def do_POST(self):
        if self.path != "/api" or not self.same_host():
            self.send_json(403, {"error": "Invalid local request."})
            return
        if (self.headers.get("Origin") != self.server.origin
            or not secrets.compare_digest(self.headers.get("X-Rnb-Token", ""), self.server.app.token)
            or self.headers.get_content_type() != "application/json"):
            self.send_json(403, {"error": "Open the notebook UI from its local address."})
            return
        try:
            length = int(self.headers.get("Content-Length", "0"))
            if not 0 < length <= 7 * MAX_SOURCE:
                raise ValueError("Request is empty or too large.")
            data = json.loads(self.rfile.read(length))
            if not isinstance(data, dict):
                raise ValueError("Expected a JSON command.")
            result = self.server.app.request(data)
            self.send_json(200, result)
        except (ValueError, OSError, RuntimeError) as exc:
            self.send_json(400, {"ok": False, "error": str(exc)})

def main():
    # Explicit handlers also work when launched by a background shell job.
    signal.signal(signal.SIGINT, signal.default_int_handler)
    signal.signal(signal.SIGTERM, signal.default_int_handler)
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("notebook", type=Path)
    parser.add_argument("--port", type=int, default=8765)
    parser.add_argument("--binary", type=Path, default=ROOT / "target/debug" / ("rnb.exe" if os.name == "nt" else "rnb"))
    args = parser.parse_args()
    path = args.notebook.resolve(strict=True)
    if not path.is_file() or path.suffix != ".rs":
        parser.error("Choose a regular .rs file you trust.")
    binary = args.binary.resolve()
    if not binary.is_file():
        parser.error("First build the Rust engine with: cargo build --locked")
    app = App(path, binary)
    with Server(("127.0.0.1", args.port), Handler) as server:
        server.app = app
        server.expected_host = f"127.0.0.1:{server.server_port}"
        server.origin = f"http://{server.expected_host}"
        print(f"Open {server.origin} to run {path.name}. Only run files you trust.", flush=True)
        try:
            server.serve_forever()
        except KeyboardInterrupt:
            pass
        finally:
            with app.lock:
                app.close()

if __name__ == "__main__":
    main()
