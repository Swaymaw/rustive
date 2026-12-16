"""Discover trusted Cargo packages and generate notebook kernel build recipes."""
from dataclasses import dataclass
from pathlib import Path, PurePosixPath
import hashlib
import json
import os
import re
import subprocess
import tomllib

IGNORED = {"target", "node_modules", "__pycache__", "vendor", "venv"}
SOURCE_NAMES = {"Cargo.toml", "Cargo.lock", "rust-toolchain", "rust-toolchain.toml", "build.rs"}
MAX_SCAN = 30000

def q(value):
    return json.dumps(str(value), ensure_ascii=False)

def array(values):
    return "[" + ", ".join(q(v) for v in values) + "]"

class Workspace:
    def __init__(self, root):
        self.root = root.resolve(strict=True)
        if not self.root.is_dir():
            raise ValueError("Choose a workspace directory.")

    def path(self, rel, *, folder=False):
        if not isinstance(rel, str) or "\\" in rel or "\x00" in rel:
            raise ValueError("Invalid workspace path.")
        p = PurePosixPath(rel)
        if p.is_absolute() or any(x == ".." or x.startswith(".") or x in IGNORED for x in p.parts):
            raise ValueError("Path is outside the browsable workspace.")
        current = self.root
        for part in p.parts:
            current /= part
            if current.is_symlink():
                raise ValueError("Symlinks are not browsable.")
        result = current.resolve(strict=True)
        if not result.is_relative_to(self.root) or (folder and not result.is_dir()):
            raise ValueError("Path is outside the browsable workspace.")
        return result

    def listing(self, rel):
        p = self.path(rel, folder=True)
        rows = []
        for child in p.iterdir():
            if child.is_symlink() or child.name.startswith(".") or child.name in IGNORED:
                continue
            if not (child.is_file() or child.is_dir()):
                continue
            kind = "folder" if child.is_dir() else "rust" if child.suffix == ".rs" else "manifest" if child.name == "Cargo.toml" else "file"
            rows.append({"name":child.name,"kind":kind,"path":child.relative_to(self.root).as_posix()})
        return sorted(rows,key=lambda row:(row["kind"]!="folder",row["name"].casefold()))[:400]

@dataclass(frozen=True)
class Kernel:
    id: str
    label: str
    rel: str | None

    def payload(self):
        return {"id":self.id,"name":self.label,"manifest":self.rel}

class Registry:
    def __init__(self, workspace, session_root):
        self.work = workspace
        self.session_root = session_root
        self.entries = {}
        self.metadata = {}
        self.discover()

    def discover(self):
        found = {"std":Kernel("std","Standalone Rust",None)}
        scanned = 0
        for base, dirs, files in os.walk(self.work.root):
            dirs[:] = sorted(d for d in dirs if not d.startswith(".") and d not in IGNORED and not (Path(base)/d).is_symlink())
            scanned += len(files)+1
            if scanned > MAX_SCAN:
                break
            if "Cargo.toml" not in files:
                continue
            manifest = Path(base)/"Cargo.toml"
            if manifest.is_symlink():
                continue
            rel = manifest.relative_to(self.work.root).as_posix()
            try:
                with manifest.open("rb") as f:
                    pkg = tomllib.load(f).get("package", {})
                name = pkg.get("name")
                if isinstance(name,str):
                    key = "cargo-" + hashlib.sha256(rel.encode()).hexdigest()[:20]
                    label = f"{name} · {Path(rel).parent.as_posix()}"
                    found[key] = Kernel(key,label,rel)
            except (OSError, ValueError):
                continue
        self.entries = found

    def default(self, rel):
        path = PurePosixPath(rel).parent
        matching = [k for k in self.entries.values() if k.rel and (path == PurePosixPath(k.rel).parent or PurePosixPath(k.rel).parent in path.parents)]
        return max(matching,key=lambda k:len(PurePosixPath(k.rel).parts)).id if matching else "std"

    def get(self, key):
        if key not in self.entries:
            raise ValueError("The selected kernel is no longer in the registry. Rescan Cargo packages.")
        return self.entries[key]

    def cargo_metadata(self, manifest):
        command = [os.environ.get("CARGO","cargo"),"metadata","--offline","--no-deps","--format-version","1","--manifest-path",str(manifest)]
        try:
            result = subprocess.run(command,cwd=manifest.parent,text=True,capture_output=True,timeout=30)
        except subprocess.TimeoutExpired:
            raise ValueError("Cargo metadata took too long.") from None
        if result.returncode:
            raise ValueError("Could not read Cargo kernel metadata:\n"+result.stderr[:4000])
        return json.loads(result.stdout)

    def recipe(self, key, notebook=None):
        entry = self.get(key)
        if entry.rel is None:
            return {"generation":"std", "config":None}
        manifest = self.work.path(entry.rel)
        # Metadata is cheap to reuse, but different manifests (including a
        # virtual workspace root) must be picked up before a recipe is made.
        closest = [p / "Cargo.toml" for p in [manifest.parent, *manifest.parent.parents]
                   if p.is_relative_to(self.work.root)]
        h = hashlib.sha256()
        for file in [*closest, *(p.parent / "Cargo.lock" for p in closest)]:
            if file.is_file():
                h.update(file.read_bytes())
        metadata_key = (key,h.hexdigest())
        if metadata_key not in self.metadata:
            self.metadata = {k:v for k,v in self.metadata.items() if k[0]!=key}
            self.metadata[metadata_key] = self.cargo_metadata(manifest)
        doc = self.metadata[metadata_key]
        package = next((p for p in doc["packages"] if Path(p["manifest_path"]).resolve()==manifest),None)
        if package is None:
            raise ValueError("Choose a package Cargo.toml, not a virtual workspace manifest.")
        workspace_root = Path(doc["workspace_root"]).resolve()
        if not workspace_root.is_relative_to(self.work.root):
            raise ValueError("Open the enclosing Cargo workspace to use this kernel.")
        root_manifest = workspace_root / "Cargo.toml"
        if root_manifest.is_file():
            with root_manifest.open("rb") as f:
                policy = tomllib.load(f)
            if policy.get("patch") or policy.get("replace"):
                raise ValueError("Workspace [patch] and [replace] overrides cannot be projected safely in v0.4.")
        lib = next((t for t in package["targets"] if any(k in {"lib","rlib","proc-macro","dylib"} for k in t["kind"])),None)
        dep_rows = [d for d in package["dependencies"] if d.get("kind") is None]
        target_names = set()
        dep_names = set()
        for dep in dep_rows:
            if dep["target"] is None:
                dep_names.add(dep.get("rename") or dep["name"])
            else:
                target_names.add(dep.get("rename") or dep["name"])
        # Aliased internal transport names are only needed when the package
        # really uses the same crate under another name.
        normalized = {n.replace("-","_") for n in dep_names | target_names}
        if normalized & {"__rnb_transport"}:
            raise ValueError("Reserved dependency name: __rnb_transport.")
        if lib and lib["name"].replace("-","_") in normalized:
            raise ValueError("Package library name collides with a direct dependency.")
        rows = {}
        for dep in dep_rows:
            name = dep.get("rename") or dep["name"]
            vals = []
            if dep.get("rename"):
                vals.append("package = "+q(dep["name"]))
            if dep.get("path"):
                vals.append("path = "+q(dep["path"]))
                if dep["req"] != "*":
                    vals.append("version = "+q(dep["req"]))
            elif dep.get("source","") and dep["source"].startswith("git+"):
                # Metadata does not preserve all git/subdirectory directives
                # faithfully. Refuse instead of choosing a different crate.
                raise ValueError(f"Git dependency {name!r} cannot be projected faithfully in v0.4.")
            else:
                vals.append("version = "+q(dep["req"]))
                if dep.get("registry") or (dep.get("source") and dep["source"] not in {
                    "registry+https://github.com/rust-lang/crates.io-index",
                    "sparse+https://index.crates.io/",
                }):
                    raise ValueError(f"Alternate registry for {name!r} is not supported in this kernel.")
            if dep["optional"]:
                vals.append("optional = true")
            if not dep["uses_default_features"]:
                vals.append("default-features = false")
            if dep["features"]:
                vals.append("features = "+array(dep["features"]))
            rows.setdefault(dep["target"], []).append(q(name)+" = {"+", ".join(vals)+"}")
        if lib:
            rows.setdefault(None,[]).append(q(lib["name"])+" = {package = "+q(package["name"])+", path = "+q(manifest.parent)+"}")
        rows.setdefault(None,[]).append('"__rnb_transport" = {path = "__rnb_transport"}')
        sections = []
        for target, entries in rows.items():
            sections.append("[dependencies]" if target is None else "[target."+q(target)+".dependencies]")
            sections.extend(sorted(entries))
        if package["features"]:
            sections.append("[features]")
            sections.extend(q(k)+" = "+array(v) for k,v in sorted(package["features"].items()))
        edition = package["edition"]
        if edition not in {"2018","2021","2024"}:
            raise ValueError("Lab kernels currently support Cargo editions 2018, 2021 and 2024.")
        # Preserve generation isolation when local packages, feature
        # configuration, toolchain override, or the lock seed changes.
        h.update("\n".join(sections).encode())
        inputs = {Path(p["manifest_path"]).parent.resolve() for p in doc["packages"]}
        inputs.update(Path(d["path"]).resolve() for d in dep_rows if d.get("path"))
        if any(not p.is_relative_to(self.work.root) for p in inputs):
            raise ValueError("Local Cargo packages must be inside the opened Lab workspace.")
        seen = set()
        for p in sorted(inputs):
            for here, folders, files in os.walk(p):
                folders[:] = [x for x in sorted(folders) if not x.startswith(".") and x not in IGNORED
                              and (Path(here)/x).resolve() not in inputs and not (Path(here)/x).is_symlink()]
                for name in sorted(files):
                    item = Path(here)/name
                    if item == notebook or item in seen or item.is_symlink() or (not name.endswith(".rs") and name not in SOURCE_NAMES):
                        continue
                    # Ordinary opened notebooks invalidate cells by content;
                    # Cargo source/config revisions rotate a whole kernel.
                    if name.endswith(".rs") and not any(part in {"src","build"} for part in item.relative_to(p).parts) and name!="build.rs":
                        continue
                    seen.add(item)
                    if len(seen)>MAX_SCAN:
                        raise ValueError("Kernel source scan is too large. Open a narrower workspace.")
                    st = item.stat()
                    h.update(f"{item}:{st.st_mtime_ns}:{st.st_size}\n".encode())
                    if name in SOURCE_NAMES:
                        h.update(item.read_bytes())
            cargo_dir = p/".cargo"
            for name in ("config","config.toml"):
                f = cargo_dir/name
                if f.is_file() and not f.is_symlink():
                    h.update(f.read_bytes())
        generation = h.hexdigest()
        target = self.session_root / "targets" / key
        lock = workspace_root / "Cargo.lock"
        config = {"edition":edition,"sections":"\n".join(sections)+"\n","cwd":str(manifest.parent),
                  "target":str(target),"lock":str(lock) if lock.is_file() else None,"label":entry.label}
        return {"generation":generation,"config":config}
