"""Optional POSIX smoke test: cargo build --locked && python3 tests/terminal_smoke.py."""
import errno
import os
from pathlib import Path
import pty
import select
import subprocess
import time

ROOT = Path(__file__).resolve().parent.parent
ANSI = (b"\x1b[36m[stdout]\x1b[0m", b"\x1b[31m[stderr]\x1b[0m")

def run(plain):
    master, slave = pty.openpty()
    env = dict(os.environ, TERM="xterm")
    env.pop("NO_COLOR", None)
    if plain:
        env["NO_COLOR"] = "1"
    try:
        proc = subprocess.Popen(
            [ROOT / "target/debug/rnb", ROOT / "examples/basics.rs"],
            stdin=slave, stdout=slave, stderr=slave, env=env,
        )
    finally:
        os.close(slave)
    try:
        os.write(master, b"run 2\nquit\n")
        output = bytearray()
        until = time.monotonic() + 12
        while time.monotonic() < until:
            if not select.select([master], [], [], until - time.monotonic())[0]:
                break
            try:
                data = os.read(master, 8192)
            except OSError as err:
                if err.errno != errno.EIO:
                    raise
                break
            if not data:
                break
            output.extend(data)
        assert proc.wait(timeout=1) == 0, output
        assert b"value=4" in output and b"n=2" in output, output
        assert b"[stdout]" in output and b"[stderr]" in output, output
        assert all((label in output) != plain for label in ANSI), output
        assert b"later" not in output, output
    finally:
        os.close(master)
        if proc.poll() is None:
            proc.kill()
            proc.wait()

if __name__ == "__main__":
    run(plain=False)
    run(plain=True)
    print("PASS: interactive ANSI styling and NO_COLOR")
