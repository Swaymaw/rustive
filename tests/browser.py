"""Real Chromium test: build the engine, then run with Python Playwright."""
import os
from pathlib import Path
import re
import shutil
import signal
import subprocess
import sys
import tempfile
from urllib.request import Request, urlopen
from urllib.error import HTTPError

from playwright.sync_api import sync_playwright, expect

ROOT = Path(__file__).resolve().parent.parent

def check(origin, headers, status):
    request = Request(origin + "/api", data=b'{"action":"state"}', headers=headers)
    try:
        with urlopen(request, timeout=10) as result:
            assert result.status == status
    except HTTPError as error:
        assert error.code == status, error

def run():
    with tempfile.TemporaryDirectory() as root:
        root = Path(root)
        notebook = root / "notebook.rs"
        original = (ROOT / "examples/notebook.rs").read_text()
        # Literal HTML must remain text, not an image or event handler.
        source = original.replace("// %% Report", '// %% Report\n    println!("<img src=x onerror=alert(1)>");\n    eprintln!("separate stderr");')
        assert source != original
        notebook.write_text(source)
        shutil.copy(ROOT / "examples/measurements.txt", root)
        server = subprocess.Popen([sys.executable, ROOT / "serve.py", notebook, "--port", "0"],
                                  text=True, stdout=subprocess.PIPE, stderr=subprocess.PIPE)
        try:
            line = server.stdout.readline()
            origin = re.search(r"http://127\.0\.0\.1:\d+", line).group()
            check(origin, {"Content-Type": "application/json", "Origin": "https://not-local.example"}, 403)
            check(origin, {"Content-Type": "application/json", "Host": "not-local.example"}, 403)
            with sync_playwright() as pw:
                browser = pw.chromium.launch(executable_path=os.environ.get("CHROMIUM"),
                                             headless=True, args=["--no-sandbox"])
                context = browser.new_context(viewport={"width": 1330, "height": 1000})
                page = context.new_page()
                issues = []
                page.on("pageerror", lambda err: issues.append(str(err)))
                page.on("dialog", lambda dialog: dialog.accept())
                page.goto(origin)
                expect(page.locator(".card")).to_have_count(4)
                token = page.locator('meta[name="rnb-token"]').get_attribute("content")
                check(origin, {"Content-Type": "application/json", "Origin": origin, "X-Rnb-Token": "bad"}, 403)
                check(origin, {"Content-Type": "application/json", "Origin": "https://not-local.example", "X-Rnb-Token": token}, 403)
                assert not page.locator("img").count()

                report = page.locator("#cell-4")
                report.get_by_role("button", name="Run Report").click()
                expect(report.get_by_role("heading", name="Threshold report")).to_be_visible(timeout=90_000)
                expect(report.locator(".rich strong")).to_have_text("3")
                expect(report.locator(".rich li")).to_have_count(3)
                expect(report.locator(".rich")).to_contain_text("<img src=x onerror=alert(1)>")
                assert not page.locator("img").count()
                expect(report.locator(".stderr")).to_contain_text("separate stderr")

                # Delete, rather than merely changing, the external data:
                # rerunning the loader now would fail deterministically.
                (root / "measurements.txt").unlink()
                page.get_by_role("button", name="Edit source").click()
                editor = page.locator("#source")
                editor.fill(source.replace("let threshold = 20", "let threshold = 35"))
                page.get_by_role("button", name="Save source").click()
                expect(page.locator("#status")).to_have_text("Saved to disk.")
                assert "let threshold = 35" in notebook.read_text()
                page.get_by_role("button", name="Close", exact=True).click()
                report.get_by_role("button", name="Run Report").click()
                expect(report.locator(".rich strong")).to_have_text("2", timeout=90_000)
                expect(page.locator("#status")).to_contain_text("Reused 01")
                report.get_by_role("button", name="Run Report").click()
                expect(page.locator("#status")).to_have_text("Reused 01  ·  Reused 02  ·  Reused 03  ·  Ran 04")
                if os.environ.get("RNB_SCREENSHOT"):
                    page.evaluate("window.scrollTo(0,0)")
                    page.screenshot(path=os.environ["RNB_SCREENSHOT"], full_page=True)

                page.get_by_role("button", name="Edit source").click()
                editor.fill(source.replace("let threshold = 20;", 'let threshold: u32 = "wrong";'))
                page.get_by_role("button", name="Save source").click()
                expect(page.locator("#status")).to_have_text("Saved to disk.")
                page.get_by_role("button", name="Run Report").click()
                expect(page.locator("#error")).to_contain_text("did not compile as standalone Rust")
                expect(page.locator("#diagnostic-text")).to_contain_text("mismatched types")
                expect(page.locator("#diagnostic-text")).to_contain_text("notebook.rs:11")

                # Exercise external edit conflicts and narrow layout.
                notebook.write_text(source)
                page.get_by_role("button", name="Save source").click()
                expect(page.locator("#error")).to_contain_text("changed on disk")
                page.get_by_role("button", name="Reload source").click()
                expect(page.locator("#status")).to_contain_text("4 cells")
                page.set_viewport_size({"width": 390, "height": 840})
                assert page.evaluate("document.documentElement.scrollWidth <= innerWidth")
                page.get_by_role("button", name="Reset cache").click()
                expect(page.locator("#status")).to_have_text("Session cache cleared.")
                expect(page.locator(".chip.cached")).to_have_count(0)
                assert not issues, issues
                browser.close()
        finally:
            server.send_signal(signal.SIGINT)
            server.wait(timeout=10)
    print("PASS: Chromium UI, safe rich text, cache reuse after file deletion, editing, diagnostics, stale-save check, mobile layout, local request guards")

if __name__ == "__main__":
    run()
