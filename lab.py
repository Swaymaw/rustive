#!/usr/bin/env python3
"""Local Workbench Lab: browse one workspace and run Rust notebooks in Cargo kernels."""
import argparse
from collections import OrderedDict
import hashlib
import json
import os
from pathlib import Path
import subprocess
import signal
import tempfile
import threading

from registry import Registry, Workspace
from serve import App, Handler, Server, MAX_SOURCE

ROOT = Path(__file__).resolve().parent
ASSETS = {"/lab.js":("lab.js","text/javascript"),"/lab.css":("lab.css","text/css")}
MAX_SESSIONS = 10

def read_small(path, limit=MAX_SOURCE):
    if not path.is_file() or path.is_symlink():
        raise ValueError("Select a regular file inside the workspace.")
    with path.open("rb") as f:
        data = f.read(limit+1)
    if len(data)>limit:
        raise ValueError("File is too large to open in Lab.")
    return data

class Session(App):
    def __init__(self, path, executable, kernel, generation, temp, previous=None):
        super().__init__(path,executable)
        self.generation = generation
        self.previous = previous or {}
        self.last = {}
        self.kernel = None
        if kernel is not None:
            fd, name = tempfile.mkstemp(dir=temp, suffix=".json")
            with os.fdopen(fd,"w",encoding="utf-8") as f:
                json.dump(kernel,f)
            self.kernel = Path(name)

    def engine(self, data):
        if self.process is None:
            args = [self.executable,self.path,"auto-engine"]
            if self.kernel:
                args.append(self.kernel)
            self.process = subprocess.Popen(args,stdin=subprocess.PIPE,stdout=subprocess.PIPE,text=True,encoding="utf-8")
        return super().engine(data)

    def retire(self):
        self.close()
        if self.kernel:
            self.kernel.unlink(missing_ok=True)

class Lab:
    def __init__(self, workspace, executable, temp):
        from secrets import token_urlsafe
        self.workspace = workspace
        self.executable = executable
        self.temp = temp
        self.registry = Registry(workspace,temp)
        self.sessions = OrderedDict()
        self.token = token_urlsafe(32)
        self.lock = threading.Lock()

    def close(self):
        for session in self.sessions.values():
            session.retire()

    def session(self, path, key):
        skey = (path,key)
        recipe = self.registry.recipe(key,path)
        prior = self.sessions.pop(skey,None)
        if prior and prior.generation == recipe["generation"]:
            current = prior
        else:
            if prior:
                prior.retire()
            current = Session(path,self.executable,recipe["config"],recipe["generation"],self.temp,prior.last if prior else None)
        self.sessions[skey] = current
        while len(self.sessions)>MAX_SESSIONS:
            self.sessions.popitem(last=False)[1].retire()
        return current

    def request(self,data):
        with self.lock:
            action = data.get("action")
            rel = data.get("path","")
            if action in {"start","tree","rescan"}:
                if action=="rescan":
                    self.registry.discover()
                return {"ok":True,"root":self.workspace.root.name,"entries":self.workspace.listing(rel),
                        "kernels":[x.payload() for x in self.registry.entries.values()]}
            if action not in {"open","save","run","reset"}:
                raise ValueError("Unknown Lab command.")
            path = self.workspace.path(rel)
            if path.suffix!=".rs":
                if action!="open":
                    raise ValueError("Only Rust notebooks are editable or runnable in Lab.")
                content = read_small(path,128*1024)
                try:
                    text = content.decode("utf-8")
                except UnicodeError:
                    raise ValueError("Lab previews text files only.") from None
                if "\x00" in text:
                    raise ValueError("Lab previews text files only.")
                return {"ok":True,"path":rel,"name":path.name,"preview":text}
            key = data.get("kernel") or self.registry.default(rel)
            profile = self.registry.get(key)
            with path.open("rb") as f:
                raw = f.read(MAX_SOURCE+1)
            if len(raw)>MAX_SOURCE:
                raise ValueError("Notebook exceeds 1 MiB.")
            revision = hashlib.sha256(raw).hexdigest()
            if action!="open" and data.get("revision")!=revision:
                raise ValueError("Source changed on disk. Reopen the file before saving or running.")
            # Saving uses the same explicit revision-checked atomic editor,
            # regardless of whether the chosen Cargo kernel is currently buildable.
            if action=="save":
                editor = App(path,self.executable)
                editor.edit(data,raw,revision)
                raw,revision = editor.snapshot()
            source = raw.decode("utf-8")
            command = {"action":{"open":"state","save":"state","run":"run","reset":"reset"}[action],
                       "expected_source":source,"cell":data.get("cell")}
            try:
                session = self.session(path,key)
            except (ValueError, OSError) as error:
                # An unreadable/unresolved manifest must not trap the user in
                # an uneditable tab. Preview the source with the concrete error.
                return {"ok":False,"error":str(error),"kernel":key,"kernel_name":profile.label,
                        "path":rel,"name":path.name,"source":source,"revision":revision,"cells":[]}
            answer = session.engine(command)
            if hashlib.sha256(read_small(path)).hexdigest()!=revision:
                raise ValueError("Source changed during this action. Reopen it to show the current revision.")
            if action=="reset":
                session.previous.clear()
            for row in answer.get("cells",[]):
                old = session.previous.get(row["number"])
                if not row["cached"] and not row.get("last") and old and old["label"]==row["label"]:
                    row["last"] = old.get("last")
                    row["stale"] = bool(row["last"])
            session.last = {row["number"]:row for row in answer.get("cells",[])}
            answer.update(kernel=key,kernel_name=profile.label,path=rel,name=path.name,source=source,revision=revision,
                          generation=session.generation)
            return answer

class LabHandler(Handler):
    def do_GET(self):
        if not self.same_host():
            self.send_json(403, {"error":"Use the local address printed in the terminal."})
        elif self.path == "/":
            html = (ROOT/"lab_static/index.html").read_text().replace("{{TOKEN}}",self.server.app.token)
            self.send_bytes(200,html.encode("utf-8"),"text/html")
        elif self.path in ASSETS:
            name,mime = ASSETS[self.path]
            self.send_bytes(200,(ROOT/"lab_static"/name).read_bytes(),mime)
        else:
            self.send_json(404,{"error":"Not found."})

def main():
    # Explicit handlers also work when launched by a background shell job.
    signal.signal(signal.SIGINT, signal.default_int_handler)
    signal.signal(signal.SIGTERM, signal.default_int_handler)
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("workspace",type=Path)
    p.add_argument("--port",type=int,default=8765)
    p.add_argument("--binary",type=Path,default=ROOT/"target/debug"/("rnb.exe" if os.name=="nt" else "rnb"))
    args = p.parse_args()
    binary = args.binary.resolve()
    if not binary.is_file():
        p.error("Build the Rust engine first: cargo build --locked")
    workspace = Workspace(args.workspace)
    with tempfile.TemporaryDirectory(prefix="rnb-lab-") as tmp, Server(("127.0.0.1",args.port),LabHandler) as server:
        server.app = Lab(workspace,binary,Path(tmp))
        server.expected_host=f"127.0.0.1:{server.server_port}"
        server.origin=f"http://{server.expected_host}"
        print(f"Open {server.origin} for {workspace.root.name}. Only run workspaces you trust.",flush=True)
        try:
            server.serve_forever()
        except KeyboardInterrupt:
            pass
        finally:
            with server.app.lock:
                server.app.close()

if __name__=="__main__":
    main()
