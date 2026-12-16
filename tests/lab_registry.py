"""Workspace and real Cargo kernel integration tests (no browser dependency)."""
import json
from pathlib import Path
import sys
import tempfile
import unittest

ROOT = Path(__file__).resolve().parent.parent
sys.path.insert(0,str(ROOT))
from lab import Lab
from registry import Workspace

def write(root,name,content):
    p=root/name
    p.parent.mkdir(parents=True,exist_ok=True)
    p.write_text(content,encoding="utf-8")

class LabTests(unittest.TestCase):
    def setUp(self):
        self.tmp=tempfile.TemporaryDirectory()
        self.addCleanup(self.tmp.cleanup)
        tmp=Path(self.tmp.name)
        self.workspace=tmp/"work"
        self.workspace.mkdir()
        self.artifacts=tmp/"runtime"
        self.artifacts.mkdir()

    def app(self):
        app=Lab(Workspace(self.workspace),ROOT/"target/debug/rnb",self.artifacts)
        self.addCleanup(app.close)
        return app

    def test_manifest_registry_projects_workspace_dependencies(self):
        r=self.workspace
        write(r,"Cargo.toml",'''[workspace]
members=["project","source"]
resolver="3"
[workspace.package]
edition="2024"
[workspace.dependencies]
meter={package="raw-meter",path="source",default-features=false,features=["wide"]}
''')
        write(r,"source/Cargo.toml",'''[package]
name="raw-meter"
version="0.1.0"
edition.workspace=true
[features]
default=[]
wide=[]
''')
        write(r,"source/src/lib.rs",'''#[cfg(feature="wide")]
pub fn volts() -> u32 { 9 }
''')
        write(r,"project/Cargo.toml",'''[package]
name="lab-demo"
version="0.1.0"
edition.workspace=true
[dependencies]
meter.workspace=true
[features]
default=["active"]
active=[]
''')
        write(r,"project/src/lib.rs",'''#[cfg(feature="active")]
pub fn adjust(x:u32) -> u32 { x + 4 }
''')
        notebook="""use lab_demo::adjust;
use meter::volts;
fn main() {
// %% load
let values = adjust(volts());
// %% output
println!("{values}");
}
"""
        write(r,"project/analysis.rs",notebook)
        a=self.app()
        state=a.request({"action":"open","path":"project/analysis.rs"})
        self.assertTrue(state["kernel"].startswith("cargo-"))
        self.assertEqual(len(a.registry.entries),3) # two packages + standalone, not virtual Cargo.toml
        command={"action":"run","path":"project/analysis.rs","revision":state["revision"],"kernel":state["kernel"],"cell":2}
        ready=a.request(command)
        self.assertTrue(ready["ok"],json.dumps(ready))
        self.assertEqual(ready["cells"][1]["output"]["stdout"],"13\n")
        self.assertEqual((r/"project/analysis.rs").read_text(),notebook)
        self.assertFalse((r/"target").exists())
        self.assertFalse((r/"project/target").exists())
        self.assertFalse((r/"Cargo.lock").exists()) # generated package never writes into the workspace
        self.assertEqual(a.request(command)["activity"],[{"cell":1,"status":"reused"},{"cell":2,"status":"ran"}])

    def test_path_guards_and_save_revision(self):
        r=self.workspace
        source="fn main() {\n// %% café 🚀\nlet x = 5;\nprintln!(\"{x}\");\n}\n"
        write(r,"n.rs",source)
        (r/"escape").symlink_to(r.parent)
        write(r,".identity","do not serve")
        a=self.app()
        self.assertEqual([e["path"] for e in a.request({"action":"start"})["entries"]],["n.rs"])
        for bad in ("../n.rs","escape","/tmp",".identity"):
            with self.assertRaises((ValueError,OSError)):
                a.request({"action":"open","path":bad})
        state=a.request({"action":"open","path":"n.rs"})
        self.assertEqual(state["kernel"],"std")
        self.assertGreater(state["cells"][0]["edit_from"], len(source[:source.index("let x")]))
        write(r,"n.rs",source+"\n")
        with self.assertRaisesRegex(ValueError,"Source changed"):
            a.request({"action":"save","path":"n.rs","kernel":"std","revision":state["revision"],"source":"fn main() {}"})
        self.assertEqual((r/"n.rs").read_text(),source+"\n")

    def test_rejects_unsupported_source_overrides_explicitly(self):
        r=self.workspace
        write(r,"Cargo.toml",'''[package]
name="kernel"
version="0.1.0"
edition="2021"
[patch.crates-io]
fake={path="patch"}
''')
        write(r,"src/lib.rs","")
        write(r,"n.rs","fn main() {}")
        a=self.app()
        no=a.request({"action":"open","path":"n.rs"})
        self.assertFalse(no["ok"])
        self.assertIn("[patch]", no["error"])
        self.assertIn("fn main()",no["source"])

if __name__=="__main__":
    unittest.main()
