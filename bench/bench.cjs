"use strict";

const assert = require("node:assert/strict");
const {spawnSync} = require("node:child_process");
const {createHash} = require("node:crypto");
const fs = require("node:fs");
const os = require("node:os");
const path = require("node:path");
const {performance} = require("node:perf_hooks");
const {boot, ROOT} = require("../tests/support/lab.cjs");

const WORKLOADS = [4096, 100_000];
// The first session of each workload starts with an empty dependency cache;
// the rest reuse its compiled environment, like a second notebook would.
const COLD_SESSIONS = 4;
const WARM_EDITS = 20;
const RUN_ALL_SAMPLES = 5;

const consumer = threshold => `let (count, sum) = values.iter().copied().filter(|&x| x >= ${threshold}u32)
    .fold((0usize, 0u64), |(n, s), v| (n + 1, s + u64::from(v)));
println!("{} {}", count, sum);`;

const notebook = `use std::io::Write;
fn main() -> Result<(), Box<dyn std::error::Error>> {
// %% Load
let values: Vec<u32> = std::fs::read_to_string("data.txt")?.split_whitespace().map(str::parse).collect::<Result<_, _>>()?;
std::fs::OpenOptions::new().create(true).append(true).open("producer-runs.log")?.write_all(b"+")?;
// %% Report
${consumer(25)}
Ok(())
}
`;

function distribution(ms) {
  const sorted = [...ms].sort((a, b) => a - b);
  const nearest = p => sorted[Math.max(0, Math.ceil(p * sorted.length) - 1)];
  const middle = Math.floor(sorted.length / 2);
  const median = sorted.length % 2 ? sorted[middle] : (sorted[middle - 1] + sorted[middle]) / 2;
  return {n: ms.length, median_ms: round(median), p95_ms: round(nearest(.95)), min_ms: round(sorted[0]), max_ms: round(sorted.at(-1))};
}

const round = n => Number(n.toFixed(3));

function invokeVersion(bin) {
  const r = spawnSync(bin, ["--version"], {encoding:"utf8",timeout:10000});
  assert.equal(r.status,0,`Could not determine version from ${bin}: ${r.stderr || r.error || ""}`);
  return r.stdout.trim();
}

function expected(values, threshold) {
  let count = 0, sum = 0;
  for (const value of values) {
    if (value >= threshold) { count++; sum += value; }
  }
  return `${count} ${sum}`;
}

function assertActivity(state, cells) {
  assert.deepEqual(state.activity, cells.map(cell => ({cell,status:"ran"})), JSON.stringify(state));
}

async function session(values, warm) {
  const tmp = fs.mkdtempSync(path.join(os.tmpdir(), "wb-native-bench-"));
  const root = path.join(tmp,"project");
  const input = `${values.join(" ")}\n`;
  const marker = path.join(root,"producer-runs.log");
  fs.mkdirSync(root);
  fs.writeFileSync(path.join(root,"data.txt"),input);
  fs.writeFileSync(path.join(root,"bench.rs"),notebook);
  let lab;
  try {
    const begin = performance.now();
    lab = await boot(["--state-dir",path.join(tmp,"state"),"--root",root],tmp);
    const startup_ms = performance.now() - begin;
    const start = await lab.api("start");
    const file = start.entries[0].path + "/bench.rs";

    // Keep response decoding in the timed section; do not time the JS
    // reference calculation, assertions or checking the read-side marker.
    let revision;
    async function action(name, extra = {}) {
      const start = performance.now();
      const state = await lab.api(name,{path:file,revision,...extra});
      const ms = performance.now() - start;
      assert.equal(state.ok,true,JSON.stringify(state));
      revision = state.revision;
      return {state, ms};
    }
    const opened = await action("open");
    assert.equal(opened.state.resident?.available,true, "Expected Native Rust without an explicit kernel mode");
    assert.equal(opened.state.kernel,"std","Benchmark requires the default unprefixed std kernel");
    assert.ok(!fs.existsSync(marker),"Opening the file executed its producer");

    const cold = await action("run",{cell:1});
    assertActivity(cold.state,[1]);
    assert.equal(cold.state.cells[0].resident_stats.runs,1);
    assert.equal(fs.readFileSync(marker,"ascii"),"+");

    const result = {
      input_bytes:Buffer.byteLength(input), startup_ms:round(startup_ms), open_ms:round(opened.ms),
      cold_producer_ms:round(cold.ms), initial_producer_runs:cold.state.cells[0].resident_stats.runs,
      warm_consumer_edits:[], explicit_run_all:[]
    };
    if (!warm) return result;

    for (let i=0;i<WARM_EDITS;i++) {
      const threshold = 26 + i;
      const saved = await action("save_cell",{cell:2,source:consumer(threshold)+"\nOk(())"});
      const executed = await action("run",{cell:2});
      const {state} = executed;
      assertActivity(state,[2]);
      assert.equal(state.cells[1].output.stdout.trim(),expected(values,threshold));
      assert.equal(state.cells[0].resident_stats.runs,1);
      assert.equal(state.cells[1].resident_stats.runs,i+1);
      assert.equal(fs.readFileSync(marker,"ascii"),"+","Changing a consumer ran its producer");
      result.warm_consumer_edits.push({
        threshold, save_ms:round(saved.ms), run_ms:round(executed.ms),
        save_and_run_ms:round(saved.ms+executed.ms), producer_runs:state.cells[0].resident_stats.runs,
        consumer_runs:state.cells[1].resident_stats.runs, stdout:state.cells[1].output.stdout.trim()
      });
    }

    for (let i=0;i<RUN_ALL_SAMPLES;i++) {
      const execution = await action("run_all");
      assertActivity(execution.state,[1,2]);
      assert.equal(execution.state.cells[1].output.stdout.trim(),expected(values,25+WARM_EDITS));
      assert.equal(execution.state.cells[0].resident_stats.runs,2+i);
      assert.equal(fs.readFileSync(marker,"ascii"),"+".repeat(2+i));
      result.explicit_run_all.push({
        elapsed_ms:round(execution.ms), producer_runs:execution.state.cells[0].resident_stats.runs,
        stdout:execution.state.cells[1].output.stdout.trim()
      });
    }
    result.producer_runs_at_end = 1 + RUN_ALL_SAMPLES;
    return result;
  } finally {
    try { await lab?.close(); } finally { fs.rmSync(tmp,{recursive:true,force:true}); }
  }
}

async function main() {
  const app = process.env.RNB_BINARY || path.join(ROOT, "target", "debug", "workbench-lab"+(process.platform==="win32"?".exe":""));
  const env = {
    app_version:invokeVersion(app), app_binary_sha256:createHash("sha256").update(fs.readFileSync(app)).digest("hex"),
    rustc:invokeVersion("rustc"), cargo:invokeVersion("cargo"),
    profile:process.env.RNB_BENCH_PROFILE || "unspecified (the supplied executable was measured)",
    node:process.version, platform:process.platform, arch:process.arch, kernel:os.release(),
    cpu:os.cpus()[0]?.model || "unknown", logical_available:os.availableParallelism()
  };
  const workloads = [];
  for (const items of WORKLOADS) {
    const values=Array.from({length:items},(_,i)=>(i*17)%100);
    const sessions=[];
    const cache=fs.mkdtempSync(path.join(os.tmpdir(),"wb-bench-cache-"));
    process.env.WORKBENCH_CACHE_DIR=cache;
    try {
      for(let i=0;i<COLD_SESSIONS;i++) {
        // Run the edit sequence only in the last session. Sessions never
        // share a worker; only the compiled dependency environment is reused.
        sessions.push(await session(values,i===COLD_SESSIONS-1));
      }
    } finally { fs.rmSync(cache,{recursive:true,force:true}); }
    const hot=sessions.at(-1);
    workloads.push({
      items, input_bytes:hot.input_bytes, sessions,
      summary:{
        startup:distribution(sessions.map(s=>s.startup_ms)),
        open:distribution(sessions.map(s=>s.open_ms)),
        empty_cache_producer:distribution([sessions[0].cold_producer_ms]),
        cached_environment_producer:distribution(sessions.slice(1).map(s=>s.cold_producer_ms)),
        warm_consumer_save:distribution(hot.warm_consumer_edits.map(s=>s.save_ms)),
        warm_consumer_run:distribution(hot.warm_consumer_edits.map(s=>s.run_ms)),
        warm_consumer_edit_and_run:distribution(hot.warm_consumer_edits.map(s=>s.save_and_run_ms)),
        explicit_run_all:distribution(hot.explicit_run_all.map(s=>s.elapsed_ms)),
      }
    });
  }
  console.log(JSON.stringify({
    schema_version:2,
    boundary:"Node loopback Lab HTTP API, including request and response JSON, native worker compilation/loading and actual cell execution; no browser rendering",
    measured_at:new Date().toISOString(),environment:env,workloads
  },null,2));
}

main().catch(error=>{console.error(error);process.exitCode=1;});
