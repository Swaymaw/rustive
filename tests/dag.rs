use std::{
    fs,
    io::{BufRead, BufReader, Write},
    path::{Path, PathBuf},
    process::{Child, ChildStdin, ChildStdout, Command, Stdio},
    sync::atomic::{AtomicU64, Ordering},
};

static NEXT: AtomicU64 = AtomicU64::new(0);
const NOTEBOOK: &str = r#"
fn cell_load() -> Vec<u32> {
    use std::io::Write;
    writeln!(std::fs::OpenOptions::new().create(true).append(true).open("loads").unwrap(), "read").unwrap();
    std::fs::read_to_string("data").unwrap()
        .split_whitespace().map(|v| v.parse().unwrap()).collect()
}
fn cell_threshold() -> u32 { 20 }
fn cell_count(load: Vec<u32>, threshold: u32) -> usize {
    load.into_iter().filter(|v| *v >= threshold).count()
}
fn cell_report(count: usize) -> String { format!("count={count}") }
fn cell_unrelated() { panic!("unrelated cell ran"); }
fn main() { println!("{}", cell_report(cell_count(cell_load(), cell_threshold()))); }
"#;

struct TestDir(PathBuf);
impl TestDir {
    fn new() -> Self {
        let id = NEXT.fetch_add(1, Ordering::Relaxed);
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let path =
            std::env::temp_dir().join(format!("rnb-dag-{}-{stamp}-{id}", std::process::id()));
        fs::create_dir(&path).unwrap();
        Self(path)
    }

    fn write(&self, source: &str) -> PathBuf {
        let file = self.0.join("graph.rs");
        fs::write(&file, source).unwrap();
        file
    }
}
impl Drop for TestDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

struct Repl {
    child: Child,
    input: ChildStdin,
    output: BufReader<ChildStdout>,
}
impl Repl {
    fn new(path: &Path) -> Self {
        let mut child = Command::new(env!("CARGO_BIN_EXE_rnb"))
            .arg(path)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let input = child.stdin.take().unwrap();
        let output = BufReader::new(child.stdout.take().unwrap());
        Self {
            child,
            input,
            output,
        }
    }

    fn until(&mut self, command: &str, expected: &str) -> String {
        writeln!(self.input, "{command}\nhelp").unwrap();
        let mut all = String::new();
        loop {
            let mut line = String::new();
            assert_ne!(self.output.read_line(&mut line).unwrap(), 0, "{all}");
            if line.starts_with("Commands: cells, run CELL,") {
                break;
            }
            all.push_str(&line);
        }
        assert!(all.contains(expected), "{command}: {all}");
        all
    }

    fn finish(&mut self) {
        writeln!(self.input, "quit").unwrap();
        assert!(self.child.wait().unwrap().success());
    }
}
impl Drop for Repl {
    fn drop(&mut self) {
        if self.child.try_wait().unwrap().is_none() {
            let _ = self.child.kill();
            let _ = self.child.wait();
        }
    }
}

#[test]
fn runs_only_selected_branch_and_preserves_load_across_tuning_and_edits() {
    let dir = TestDir::new();
    fs::write(dir.0.join("data"), "5 12 21 35 50").unwrap();
    let path = dir.write(NOTEBOOK);
    let mut repl = Repl::new(&path);
    let cold = repl.until("run 4", "[value report] \"count=3\"");
    assert!(cold.contains("[run] load") && !cold.contains("[run] unrelated"));
    assert_eq!(fs::read_to_string(dir.0.join("loads")).unwrap(), "read\n");

    let untouched = fs::read_to_string(&path).unwrap();
    fs::remove_file(dir.0.join("data")).unwrap();
    repl.until("set threshold 35", "[value threshold] 35");
    let tuned = repl.until("run 4", "[value report] \"count=2\"");
    assert!(tuned.contains("[reuse] load") && tuned.contains("[run] count"));
    let warm = repl.until("run report", "[value report] \"count=2\"");
    assert!(warm.contains("[reuse] count") && !warm.contains("[run] count"));
    repl.until("set threshold \"wrong type\"", "Cell threshold failed");
    repl.until("show threshold", "[value threshold] 35");
    assert_eq!(fs::read_to_string(&path).unwrap(), untouched);

    let edited = NOTEBOOK.replace("{ 20 }", "{ 49 }");
    dir.write(&edited);
    let changed = repl.until("run report", "[value report] \"count=1\"");
    assert!(changed.contains("[reuse] load") && changed.contains("[run] threshold"));
    assert_eq!(fs::read_to_string(dir.0.join("loads")).unwrap(), "read\n");

    // External data changes aren't inferred; invalidation uses the new file.
    fs::write(dir.0.join("data"), "100 110").unwrap();
    repl.until("invalidate load", "[invalidate] load");
    repl.until("show count", "count is not cached");
    repl.until("run report", "[value report] \"count=2\"");
    assert_eq!(
        fs::read_to_string(dir.0.join("loads")).unwrap(),
        "read\nread\n"
    );
    repl.until("reset", "[reset] cache cleared");
    repl.until("show load", "load is not cached");
    repl.finish();
}

#[test]
fn standalone_rustc_and_branch_failure_keep_healthy_upstream() {
    let dir = TestDir::new();
    fs::write(dir.0.join("data"), "5 25").unwrap();
    let path = dir.write(NOTEBOOK);
    let exe = dir.0.join(format!("graph{}", std::env::consts::EXE_SUFFIX));
    let compile = Command::new(std::env::var_os("RUSTC").unwrap_or_else(|| "rustc".into()))
        .arg(&path)
        .arg("-o")
        .arg(&exe)
        .output()
        .unwrap();
    assert!(
        compile.status.success(),
        "{}",
        String::from_utf8_lossy(&compile.stderr)
    );
    let standalone = Command::new(&exe).current_dir(&dir.0).output().unwrap();
    assert_eq!(standalone.stdout, b"count=1\n");

    let mut repl = Repl::new(&path);
    repl.until("run 4", "[value report] \"count=1\"");
    fs::remove_file(dir.0.join("data")).unwrap();
    dir.write(&NOTEBOOK.replace("format!(\"count={count}\")", "panic!(\"broken {count}\")"));
    let failed = repl.until("run 4", "Cell report failed");
    assert!(failed.contains("[reuse] count") && failed.contains("[stderr]"));
    repl.until("show report", "report is not cached");
    dir.write(NOTEBOOK);
    let fixed = repl.until("run 4", "[value report] \"count=1\"");
    assert!(fixed.contains("[reuse] load") && fixed.contains("[reuse] count"));
    assert_eq!(
        fs::read_to_string(dir.0.join("loads")).unwrap(),
        "read\nread\n"
    );
    repl.finish();
}

#[test]
fn validates_graph_without_running_rust() {
    let dir = TestDir::new();
    for (source, expected) in [
        (
            "fn cell_a() {} fn cell_b() { cell_a(); } fn main() {}",
            "Hidden cell reference cell_a",
        ),
        (
            "fn cell_a(b: u32) -> u32 { b } fn main() {}",
            "missing cell b",
        ),
        (
            "fn cell_a(b: u32) -> u32 { b } fn cell_b(a: u32) -> u32 { a } fn main() {}",
            "a -> b -> a",
        ),
        (
            "fn cell_a() {} fn cell_a() {} fn main() {}",
            "Duplicate cell: a",
        ),
    ] {
        let output = Command::new(env!("CARGO_BIN_EXE_rnb"))
            .arg(dir.write(source))
            .arg("cells")
            .output()
            .unwrap();
        assert!(!output.status.success());
        assert!(String::from_utf8_lossy(&output.stderr).contains(expected));
    }
}

#[test]
fn forward_references_and_diamond_execute_shared_cell_once() {
    let dir = TestDir::new();
    let path = dir.write(
        r#"
fn cell_total(left: u64, right: u64) -> u64 { left + right }
fn cell_left(seed: u64) -> u64 { seed * 2 }
fn cell_right(seed: u64) -> u64 { seed + 1 }
fn cell_seed() -> u64 { println!("seed called"); 10 }
fn main() { let s = cell_seed(); println!("{}", cell_total(cell_left(s), cell_right(s))); }
"#,
    );
    let mut repl = Repl::new(&path);
    let result = repl.until("run 1", "[value total] 31");
    assert_eq!(result.matches("[run] seed").count(), 1);
    repl.until("set seed 1", "[value seed] 1");
    let result = repl.until("run total", "[value total] 4");
    assert!(!result.contains("seed called"));
    repl.finish();
}

#[test]
fn rustc_rejects_incompatible_types_on_dag_edges() {
    let dir = TestDir::new();
    let path = dir.write(
        r#"
fn cell_a() -> u32 { 10 }
fn cell_b(a: u64) -> u64 { a * 2 }
fn main() { println!("{}", cell_b(cell_a().into())); }
"#,
    );
    // A manually converted standalone program is valid, but an implicit
    // conversion is not allowed on a DAG edge just because both are JSON ints.
    let output = Command::new(env!("CARGO_BIN_EXE_rnb"))
        .arg(path)
        .args(["run", "b"])
        .output()
        .unwrap();
    assert!(!output.status.success());
    let msg = String::from_utf8_lossy(&output.stdout);
    assert!(msg.contains("expected `u64`, found `u32`"), "{msg}");
    assert!(!msg.contains("[run] a"), "{msg}");
}
