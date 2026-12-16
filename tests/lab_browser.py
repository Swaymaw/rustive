"""Browser end-to-end: cargo build --locked; CHROMIUM=... python3 tests/lab_browser.py."""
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

def deny(origin, data, headers):
    request = Request(origin+"/api", data=data, headers=headers)
    try:
        urlopen(request, timeout=10)
    except HTTPError as error:
        assert error.code in {400,403}, error
    else:
        raise AssertionError("guard unexpectedly permitted request")

def run():
    with tempfile.TemporaryDirectory() as temp:
        root = Path(temp)/"workspace"
        shutil.copytree(ROOT/"examples/lab",root)
        write_path = root/"notebooks/measurements.rs"
        (root/"outside").symlink_to(Path(temp).parent)
        server = subprocess.Popen([sys.executable,ROOT/"lab.py",root,"--port","0"],text=True,stdout=subprocess.PIPE,stderr=subprocess.PIPE)
        try:
            line=server.stdout.readline()
            origin=re.search(r"http://127\.0\.0\.1:\d+",line).group()
            deny(origin,b'{"action":"start"}',{"Content-Type":"application/json","Origin":"https://example.invalid"})
            with sync_playwright() as pw:
                browser=pw.chromium.launch(executable_path=os.environ.get("CHROMIUM"),headless=True,args=["--no-sandbox"])
                page=browser.new_page(viewport={"width":1280,"height":950})
                faults=[]
                page.on("pageerror",lambda error:faults.append(str(error)))
                page.on("dialog",lambda dialog:dialog.accept())
                page.goto(origin)
                expect(page.get_by_role("heading",name="Open a Rust file.")).to_be_visible()
                tree=page.locator("#tree")
                expect(tree).not_to_contain_text("outside")
                tree.get_by_role("button",name=re.compile("notebooks")).click()
                tree.get_by_role("button",name=re.compile("measurements.rs")).click()
                expect(page.locator(".cell")).to_have_count(3)
                expect(page.get_by_role("button",name="Invalidate")).to_have_count(0)
                expect(page.locator("textarea")).to_have_count(0)

                picker=page.get_by_role("combobox",name="Kernel")
                expect(picker.locator("option")).to_have_count(3)
                picker.select_option(label="threshold_profile · kernels/low")
                expect(page.locator("#kernel-indicator")).to_have_text("threshold_profile · kernels/low")
                page.get_by_role("button",name="Run Report").click()
                expect(page.locator(".rich strong")).to_have_text("3",timeout=120_000)
                expect(page.locator("#status")).to_contain_text("Ran 01")

                # An edit of the threshold (not its loader) keeps the file load cached.
                (root/"notebooks/measurements.txt").unlink()
                page.get_by_role("button",name="Edit Threshold").click()
                editor=page.get_by_role("textbox",name="Cell Rust source")
                editor.fill(editor.input_value().replace("cutoff()", "35"))
                expect(page.locator('.cell[data-number="3"] .stale-mark')).to_be_visible()
                page.get_by_role("button",name="Save",exact=True).click()
                expect(page.locator("#status")).to_have_text("Saved")
                expect(page.locator('.cell[data-number="3"] .stale-mark')).to_be_visible()
                expect(page.locator(".rich strong")).to_have_text("3")
                page.get_by_role("button",name="Run Report").click()
                expect(page.locator(".rich strong")).to_have_text("2",timeout=120_000)
                expect(page.locator("#status")).to_contain_text("Reused 01")
                expect(page.locator('.cell[data-number="3"] .stale-mark')).not_to_be_visible()
                assert "let threshold = 35" in write_path.read_text()

                # Restore the source and input, then launch the other Cargo build.
                shutil.copy(ROOT/"examples/lab/notebooks/measurements.txt",root/"notebooks")
                page.get_by_role("button",name="Edit Threshold").click()
                editor=page.get_by_role("textbox",name="Cell Rust source")
                editor.fill(editor.input_value().replace("35","cutoff()"))
                page.get_by_role("button",name="Save",exact=True).click()
                expect(page.locator("#status")).to_have_text("Saved")
                picker.select_option(label="threshold_profile · kernels/high")
                expect(page.locator("#kernel-indicator")).to_have_text("threshold_profile · kernels/high")
                expect(page.locator('.cell[data-number="3"] .stale-mark')).to_be_visible()
                page.get_by_role("button",name="Run Report").click()
                expect(page.locator(".rich code")).to_have_text("40",timeout=120_000)
                expect(page.locator('.cell[data-number="3"] .stale-mark')).not_to_be_visible()
                # Kernel library edits rotate the kernel, not merely cell-level cache.
                (root/"kernels/high/src/lib.rs").write_text("pub fn cutoff() -> u32 { 49 }\n")
                page.locator(".menu summary").click()
                page.get_by_role("button",name="Reload file").click()
                expect(page.locator('.cell[data-number="3"] .stale-mark')).to_be_visible()
                page.get_by_role("button",name="Run Report").click()
                expect(page.locator(".rich code")).to_have_text("49",timeout=120_000)
                expect(page.locator(".rich strong")).to_have_text("1")

                # Workspace browser opens a second file without losing the notebook tab.
                tree.get_by_role("button",name=re.compile("^.*kernels$")).click()
                tree.get_by_role("button",name=re.compile("^.*low$")).click()
                tree.get_by_role("button",name=re.compile("Cargo.toml")).click()
                expect(page.locator("#view .preview")).to_contain_text('name = "threshold_profile"')
                expect(page.locator(".tab")).to_have_count(2)
                page.locator(".tab").get_by_role("button",name="measurements.rs",exact=True).click()
                expect(page.locator(".rich code")).to_have_text("49")
                token=page.locator("meta[name=rnb-token]").get_attribute("content")
                hdr={"Origin":origin,"Content-Type":"application/json","X-Rnb-Token":token}
                deny(origin,b'{"action":"open","path":"../outside.rs"}',hdr)
                deny(origin,b'{"action":"tree","path":"outside"}',hdr)

                page.set_viewport_size({"width":390,"height":850})
                assert page.evaluate("document.documentElement.scrollWidth <= innerWidth")
                if os.environ.get("RNB_LAB_PREVIEW"):
                    page.set_viewport_size({"width":1280,"height":950})
                    page.screenshot(path=os.environ["RNB_LAB_PREVIEW"],full_page=True)
                assert not faults,faults
                browser.close()
        finally:
            server.send_signal(signal.SIGINT)
            server.wait(timeout=12)
    print("PASS: Chromium Lab tree, two Cargo kernels, inline editing, stale marks, cache reuse, kernel-source rotation, tabs, path refusal, and mobile layout")

if __name__=="__main__":
    run()
