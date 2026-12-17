use serde_json::{json, Value};
use std::{
    fs,
    io::{BufRead, BufReader, Write},
    path::{Path, PathBuf},
    process::{Child, ChildStdin, ChildStdout, Command, Stdio},
};

/// Share one compiled dependency environment across tests (and runs).
fn cache_dir() -> PathBuf {
    std::env::var_os("WORKBENCH_CACHE_DIR").map_or_else(
        || Path::new(env!("CARGO_MANIFEST_DIR")).join("target/test-env-cache"),
        PathBuf::from,
    )
}

static PROJECTS: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

struct Project(PathBuf);
impl Project {
    fn new() -> Self {
        // Clock resolution is coarse on some hosts (microseconds on macOS),
        // so parallel tests need a counter, not only a timestamp.
        let n = PROJECTS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let t = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let p = std::env::temp_dir().join(format!("rnb-auto-{}-{t}-{n}", std::process::id()));
        fs::create_dir(&p).unwrap();
        Self(p)
    }
    fn update(&self, text: &str) -> PathBuf {
        let p = self.0.join("notebook.rs");
        fs::write(&p, text).unwrap();
        p
    }
}
impl Drop for Project {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

struct Engine {
    child: Child,
    input: Option<ChildStdin>,
    output: BufReader<ChildStdout>,
}
impl Engine {
    fn start(path: &Path) -> Self {
        let mut child = Command::new(env!("CARGO_BIN_EXE_workbench-lab"))
            .arg(path)
            .arg("auto-engine")
            .env("WORKBENCH_CACHE_DIR", cache_dir())
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        Self {
            input: child.stdin.take(),
            output: BufReader::new(child.stdout.take().unwrap()),
            child,
        }
    }
    fn ask(&mut self, request: Value) -> Value {
        writeln!(self.input.as_mut().unwrap(), "{request}").unwrap();
        let mut line = String::new();
        assert_ne!(self.output.read_line(&mut line).unwrap(), 0);
        serde_json::from_str(&line).unwrap_or_else(|e| panic!("{e}: {line}"))
    }
    fn run(&mut self, n: usize) -> Value {
        self.ask(json!({"action":"run","cell":n}))
    }
    fn run_prerequisites(&mut self, n: usize) -> Value {
        self.ask(json!({"action":"run_with_prerequisites","cell":n}))
    }
}
impl Drop for Engine {
    fn drop(&mut self) {
        self.input.take();
        let _ = self.child.wait();
    }
}

#[test]
fn comment_cells_infer_values_and_do_not_replay_unrelated_work() {
    let dir = Project::new();
    let source = r####"fn main() {
    // %% Read once
    let data = std::fs::read_to_string("input").unwrap();
    println!("Read data");
    // %% Unrelated
    let other = r#"literal
    // %% false marker
"#;
    println!("{other}");
    // %% Parameters
    let limit = 2usize;
    // %% Result
    let result = data.lines().filter(|line| line.len() >= limit).count();
    println!("**{result}**");
}
"####;
    let path = dir.update(source);
    fs::write(dir.0.join("input"), "a\nab\nabc\n").unwrap();
    let standalone = dir.0.join(format!("plain{}", std::env::consts::EXE_SUFFIX));
    let checked = Command::new(std::env::var_os("RUSTC").unwrap_or_else(|| "rustc".into()))
        .arg(&path)
        .arg("-o")
        .arg(&standalone)
        .output()
        .unwrap();
    assert!(checked.status.success(), "{checked:?}");
    let full = Command::new(standalone)
        .current_dir(&dir.0)
        .output()
        .unwrap();
    assert!(String::from_utf8_lossy(&full.stdout).ends_with("**2**\n"));

    let mut engine = Engine::start(&path);
    let cold = engine.run(4);
    assert_eq!(
        cold["activity"],
        json!([{"cell":4,"status":"failed"}]),
        "{cold}"
    );
    assert_eq!(cold["cells"][0]["resident_stats"]["runs"], 0);
    assert!(cold["cells"][3]["output"]["stderr"]
        .as_str()
        .unwrap()
        .contains("missing or stale"));
    let first = engine.run_prerequisites(4);
    assert_eq!(first["ok"], true, "{first}");
    assert_eq!(first["cells"].as_array().unwrap().len(), 4);
    assert_eq!(
        first["activity"],
        json!([{"cell":1,"status":"ran"},{"cell":3,"status":"ran"},{"cell":4,"status":"ran"}]),
        "{first}"
    );
    assert_eq!(first["cells"][3]["output"]["stdout"], "**2**\n");
    fs::remove_file(dir.0.join("input")).unwrap();
    dir.update(&source.replace("let limit = 2usize;", "\n    let limit = 3usize;"));
    let next = engine.run_prerequisites(4);
    assert_eq!(
        next["activity"],
        json!([{"cell":1,"status":"reused"},{"cell":3,"status":"ran"},{"cell":4,"status":"ran"}]),
        "{next}"
    );
    assert_eq!(next["cells"][0]["resident_stats"]["runs"], 1);
    assert_eq!(next["cells"][3]["output"]["stdout"], "**1**\n");
    let warm = engine.run(4);
    assert_eq!(warm["activity"], json!([{"cell":4,"status":"ran"}]));
    engine.ask(json!({"action":"invalidate","cell":1}));
    let failed = engine.run(4);
    assert_eq!(failed["activity"], json!([{"cell":4,"status":"failed"}]));
    assert!(!failed["cells"][3]["cached"].as_bool().unwrap());
}

#[test]
fn lexing_and_shadowed_names_find_the_right_dependencies() {
    let dir = Project::new();
    let path = dir.update(
        r####"// %% outside
fn main() {
    let café = String::from("outer");
    /* nested /* before */
    // %% fake
    */
    // %% independent
    let text = r#"multiline
    // %% fake
"#;
    let count = {
        let café = "local";
        café.len()
    };
    println!("{text} {count}");
    // %% result
    let len = (|café: &str| café.len())(&café);
    for café in 0..len {
        print!("{café}");
    }
}
"####,
    );
    let mut engine = Engine::start(&path);
    let state = engine.run_prerequisites(3);
    assert_eq!(state["ok"], true, "{state}");
    assert_eq!(state["cells"].as_array().unwrap().len(), 3);
    assert_eq!(state["cells"][1]["deps"], json!([]));
    assert_eq!(state["cells"][2]["deps"], json!([1]));
    assert_eq!(state["cells"][2]["output"]["stdout"], "01234");
}

#[test]
fn compiler_diagnostics_are_attached_to_the_cell_that_caused_them() {
    let dir = Project::new();
    let path = dir.update("fn main() {\n// %% Native error\nlet value: u32 = \"not an integer\";\nprintln!(\"{value}\");\n}\n");
    let mut engine = Engine::start(&path);
    let invalid = engine.run(1);
    assert_eq!(invalid["ok"], true, "{invalid}");
    assert_eq!(invalid["activity"], json!([{"cell":1,"status":"failed"}]));
    assert!(
        invalid["cells"][0]["output"]["stderr"]
            .as_str()
            .unwrap()
            .contains("notebook.rs:3"),
        "{invalid}"
    );

    dir.update("fn main() {\n// %% source\nlet owned = String::from(\"abc\");\nlet borrowed = owned.as_str();\n// %% use\nprintln!(\"{borrowed}\");\n}\n");
    // A reference to another local is fine inside its cell, but cannot
    // outlive it; the consumer explains why instead of the producer failing.
    let borrowed = engine.run(1);
    assert_eq!(
        borrowed["activity"],
        json!([{"cell":1,"status":"ran"}]),
        "{borrowed}"
    );
    let consumer = engine.run(2);
    assert_eq!(consumer["activity"][0]["status"], "failed", "{consumer}");
    let error = consumer["cells"][1]["output"]["stderr"].as_str().unwrap();
    assert!(
        error.contains("`borrowed` from cell 1 cannot be shared") && error.contains("borrows data"),
        "{consumer}"
    );

    dir.update("fn main() {\n// %% source\nlet owned = String::from(\"abc\");\nlet borrowed = owned.clone();\n// %% use\nprintln!(\"{borrowed}\");\n}\n");
    let fixed = engine.run_prerequisites(2);
    assert_eq!(fixed["cells"][1]["output"]["stdout"], "abc\n", "{fixed}");
}

#[test]
fn inferred_structural_values_and_shadowing_rebind_correctly() {
    let dir = Project::new();
    let path = dir.update(
        r#"fn main() {
    // %% first
    let (left, right) = (92u32, vec![1u8,2,3]);
    // %% second
    let left = left + 1;
    let combined = (left, right.clone());
    // %% report
    let x: (u32, Vec<u8>) = combined.clone();
    println!("{} {:?}", x.0, x.1);
}
"#,
    );
    let mut engine = Engine::start(&path);
    let result = engine.run_prerequisites(3);
    assert_eq!(result["ok"], true, "{result}");
    assert_eq!(result["cells"][0]["cached"], true);
    assert_eq!(result["cells"][1]["cached"], true);
    assert!(
        result["cells"][0]["values"].is_null(),
        "native values must not be serialized for preview"
    );
    assert_eq!(
        result["cells"][2]["output"]["stdout"], "93 [1, 2, 3]\n",
        "{result}"
    );
}

#[test]
fn a_changed_source_revision_is_not_executed() {
    let dir = Project::new();
    let old = "fn main() {\n// %% One\nprintln!(\"old\");\n}";
    let path = dir.update(old);
    let mut engine = Engine::start(&path);
    dir.update("fn main() {\n// %% One\nstd::fs::write(\"marker\", \"ran\").unwrap();\n}");
    let response = engine.ask(json!({"action":"run","cell":1,"expected_source":old}));
    assert_eq!(response["ok"], false);
    assert!(response["error"]
        .as_str()
        .unwrap()
        .contains("before the run"));
    assert!(!dir.0.join("marker").exists());
}

#[test]
fn running_before_or_after_an_unrelated_broken_cell_is_isolated() {
    let dir = Project::new();
    let source = "fn main() {\n// %% First\nprintln!(\"first\");\n// %% Broken\nlet bad: u32 = \"text\";\n// %% Independent\nprintln!(\"independent\");\n}\n";
    let path = dir.update(source);
    let mut engine = Engine::start(&path);
    let earlier = engine.run(1);
    assert_eq!(
        earlier["cells"][0]["output"]["stdout"], "first\n",
        "{earlier}"
    );
    let later = engine.run(3);
    assert_eq!(
        later["cells"][2]["output"]["stdout"], "independent\n",
        "{later}"
    );
    let broken = engine.run(2);
    assert_eq!(
        broken["activity"],
        json!([{"cell":2,"status":"failed"}]),
        "{broken}"
    );
    let diag = broken["cells"][1]["output"]["stderr"].as_str().unwrap();
    assert!(
        diag.contains("notebook.rs:5:") && diag.contains("mismatched types"),
        "{diag}"
    );
    assert!(broken["cells"][0]["output"]["error"].is_null());

    for bad in ["let bad = ;", "let bad = (", "let bad = {"] {
        dir.update(&source.replace("let bad: u32 = \"text\";", bad));
        let later = engine.run(3);
        assert_eq!(later["cells"].as_array().unwrap().len(), 3, "{later}");
        assert_eq!(
            later["cells"][2]["output"]["stdout"], "independent\n",
            "{later}"
        );
        let broken = engine.run(2);
        assert_eq!(
            broken["activity"],
            json!([{"cell":2,"status":"failed"}]),
            "{broken}"
        );
        assert!(
            broken["cells"][1]["output"]["stderr"]
                .as_str()
                .unwrap()
                .contains("line 5"),
            "{broken}"
        );
    }
}

#[test]
fn run_all_keeps_earlier_output_and_stops_at_first_compilation_error() {
    let dir = Project::new();
    let path = dir.update("fn main() {\n// %% First\nlet value = 42;\nprintln!(\"{value}\");\n// %% Broken\nlet _: &str = value;\n// %% Not run\nstd::fs::write(\"ran\", \"bad\").unwrap();\n}\n");
    let mut engine = Engine::start(&path);
    let state = engine.ask(json!({"action":"run_all"}));
    assert_eq!(
        state["activity"],
        json!([{"cell":1,"status":"ran"},{"cell":2,"status":"failed"}]),
        "{state}"
    );
    assert_eq!(state["cells"][0]["output"]["stdout"], "42\n", "{state}");
    assert!(state["cells"][0]["cached"].as_bool().unwrap());
    assert!(!dir.0.join("ran").exists());
}

#[test]
fn syntax_error_in_referenced_producer_and_runtime_error_in_dependency_are_local() {
    let dir = Project::new();
    let source = "fn main() {\n// %% Producer\nlet a = ;\n// %% Consumer\nprintln!(\"{a}\");\n}\n";
    let path = dir.update(source);
    let mut engine = Engine::start(&path);
    let state = engine.run_prerequisites(2);
    assert_eq!(state["cells"][1]["inputs"], json!({"1":["a"]}), "{state}");
    assert_eq!(
        state["activity"],
        json!([{"cell":1,"status":"failed"}]),
        "{state}"
    );
    assert!(state["cells"][0]["output"]["stderr"]
        .as_str()
        .unwrap()
        .contains("Rust syntax"));
    dir.update(&source.replace("let a = ;", "let a = \"nope\".parse::<u32>().unwrap();"));
    let state = engine.run_prerequisites(2);
    assert_eq!(
        state["activity"],
        json!([{"cell":1,"status":"failed"}]),
        "{state}"
    );
    assert!(
        state["cells"][0]["output"]["stderr"]
            .as_str()
            .unwrap()
            .contains("notebook.rs:3:"),
        "{state}"
    );
    assert!(state["cells"][1]["output"].is_null());
}

#[test]
fn append_preserves_cell_outputs_and_reuses_upstream_work() {
    let dir = Project::new();
    let source = "fn main() {\n// %% Load\nlet a = std::fs::read_to_string(\"input\").unwrap();\n// %% Display\nprintln!(\"{a}\");\n}\n";
    let path = dir.update(source);
    fs::write(dir.0.join("input"), "cached").unwrap();
    let mut engine = Engine::start(&path);
    let state = engine.run_prerequisites(2);
    assert_eq!(state["cells"][1]["output"]["stdout"], "cached\n", "{state}");
    fs::remove_file(dir.0.join("input")).unwrap();
    dir.update(&source.replace("}\n", "// %% New cell\n\n}\n"));
    let state = engine.ask(json!({"action":"state"}));
    assert!(state["cells"][0]["cached"].as_bool().unwrap(), "{state}");
    assert_eq!(state["cells"][1]["output"]["stdout"], "cached\n", "{state}");
    let state = engine.run(2);
    assert_eq!(
        state["activity"],
        json!([{"cell":2,"status":"ran"}]),
        "{state}"
    );
}

#[test]
fn defaulted_producer_type_requires_annotation_not_replay() {
    let dir = Project::new();
    let source = "fn main() {\n// %% Producer\nlet limit = 2;\n// %% Consumer\nlet size: usize = limit;\nprintln!(\"{size}\");\n}\n";
    let path = dir.update(source);
    let mut engine = Engine::start(&path);
    let produced = engine.run(1);
    assert_eq!(
        produced["activity"],
        json!([{"cell":1,"status":"ran"}]),
        "{produced}"
    );
    let mismatch = engine.run(2);
    assert_eq!(
        mismatch["activity"],
        json!([{"cell":2,"status":"failed"}]),
        "{mismatch}"
    );
    assert_eq!(mismatch["cells"][0]["resident_stats"]["runs"], 1);
    let diagnostic = mismatch["cells"][1]["output"]["stderr"].as_str().unwrap();
    assert!(
        diagnostic.contains("incompatible native type") && diagnostic.contains("2usize"),
        "{mismatch}"
    );

    dir.update(&source.replace("let limit = 2;", "let limit = 2usize;"));
    let stale = engine.run(2);
    assert_eq!(
        stale["activity"],
        json!([{"cell":2,"status":"failed"}]),
        "{stale}"
    );
    assert_eq!(stale["cells"][0]["resident_stats"]["runs"], 1);
    assert_eq!(
        engine.run(1)["activity"],
        json!([{"cell":1,"status":"ran"}])
    );
    let corrected = engine.run(2);
    assert_eq!(
        corrected["activity"],
        json!([{"cell":2,"status":"ran"}]),
        "{corrected}"
    );
    assert_eq!(corrected["cells"][0]["resident_stats"]["runs"], 2);
    assert_eq!(corrected["cells"][1]["output"]["stdout"], "2\n");
}

#[test]
fn inline_declarations_publish_on_run_and_preserve_unrelated_native_values() {
    let dir = Project::new();
    let notebook = r#"fn main() {
    // %% Open file
    let mut input = std::fs::File::open("letters").unwrap();
    // %% Definitions
    use std::path::PathBuf;
    struct Config(PathBuf);
    impl Config { fn describe(&self) -> String { format!("old:{}", self.0.display()) } }
    // %% Create
    let config = Config(PathBuf::from("data"));
    // %% Display
    println!("{}", config.describe());
    // %% Read file
    let mut byte = [0];
    std::io::Read::read_exact(&mut input, &mut byte).unwrap();
    println!("{}", byte[0] as char);
}
"#;
    let path = dir.update(notebook);
    fs::write(dir.0.join("letters"), "ABC").unwrap();
    let mut engine = Engine::start(&path);
    let not_yet = engine.run(3);
    assert_eq!(not_yet["activity"][0]["status"], "failed", "{not_yet}");
    assert_eq!(not_yet["cells"][1]["resident_stats"]["runs"], 0);
    for n in [1, 2, 3] {
        let result = engine.run(n);
        assert_eq!(result["activity"][0]["status"], "ran", "{result}");
    }
    let first = engine.run(4);
    assert_eq!(
        first["cells"][3]["output"]["stdout"], "old:data\n",
        "{first}"
    );
    let initial = engine.run(5);
    assert_eq!(initial["cells"][4]["output"]["stdout"], "A\n", "{initial}");
    dir.update(&notebook.replace("struct Config(PathBuf);", "struct Config(Missing);"));
    let broken = engine.run(2);
    assert_eq!(broken["activity"][0]["status"], "failed", "{broken}");
    let diagnostic = broken["cells"][1]["output"]["stderr"].as_str().unwrap();
    assert!(
        diagnostic.contains("Missing") && diagnostic.contains("notebook.rs:6:"),
        "{diagnostic}"
    );
    let old = engine.run(4);
    assert_eq!(old["cells"][3]["output"]["stdout"], "old:data\n", "{old}");
    dir.update(&notebook.replace("old:{}", "new:{}"));
    let publish = engine.run(2);
    assert_eq!(publish["activity"][0]["status"], "ran", "{publish}");
    let obsolete = engine.run(4);
    assert!(
        obsolete["cells"][3]["output"]["stderr"]
            .as_str()
            .unwrap()
            .contains("incompatible native type"),
        "{obsolete}"
    );
    assert_eq!(obsolete["cells"][2]["resident_stats"]["runs"], 1);
    let changed = engine.run(5);
    assert_eq!(changed["cells"][4]["output"]["stdout"], "B\n", "{changed}");
    assert_eq!(
        changed["resident"]["generation"],
        initial["resident"]["generation"]
    );
    assert_eq!(changed["cells"][0]["resident_stats"]["runs"], 1);
    let recreated = engine.run(3);
    assert_eq!(recreated["activity"][0]["status"], "ran", "{recreated}");
    let current = engine.run(4);
    assert_eq!(
        current["cells"][3]["output"]["stdout"], "new:data\n",
        "{current}"
    );
    // Rechecking unchanged declarations must not create a new type.
    assert_eq!(engine.run(2)["activity"][0]["status"], "ran");
    assert_eq!(engine.run(4)["cells"][3]["output"]["stdout"], "new:data\n");
}

#[test]
fn declarations_and_executable_rust_can_share_a_normal_cell() {
    let dir = Project::new();
    let path = dir.update(
        r#"fn main() {
    // %% Normal cell
    use std::path::PathBuf as Path;
    struct Config { path: Path }
    impl Config { fn make(path: Path) -> Self { Config { path } } }
    let config = Config::make(Path::from("hello"));
    // %% Consumer
    println!("{}:{}", config.path.display(), Path::from("world").display());
}
"#,
    );
    let mut engine = Engine::start(&path);
    let run = engine.ask(json!({"action":"run_all"}));
    assert_eq!(
        run["cells"][1]["output"]["stdout"], "hello:world\n",
        "{run}"
    );
    assert_eq!(run["cells"][0]["kind"], "rust");
    assert_eq!(run["cells"][1]["kind"], "rust");
}

#[test]
fn ordinary_moves_and_macros_work_inside_cells_and_on_inputs() {
    let dir = Project::new();
    fs::write(dir.0.join("lines.txt"), "a\nb\nc\n").unwrap();
    let path = dir.update(
        r#"use std::io::{BufRead, BufReader};
fn main() {
    // %% Move within a cell
    let s = String::from("hi");
    let t = s;
    let reader = BufReader::new(std::fs::File::open("lines.txt").unwrap());
    let count = reader.lines().count();
    // %% Produce
    let k: i32 = 5;
    let mut v: Vec<u32> = vec![1, 2];
    // %% Macros and mutation on inputs
    assert_eq!(k, 5);
    assert!(matches!(t.as_str(), "hi"));
    let w = vec![k; 2];
    v.push(3);
    println!("{w:?} {v:?} {t} {count}");
    // %% Later reader
    println!("{} {}", w.len(), v.len());
}
"#,
    );
    let mut engine = Engine::start(&path);
    let state = engine.ask(json!({"action":"run_all"}));
    let steps = state["activity"].as_array().unwrap();
    assert!(steps.iter().all(|s| s["status"] == "ran"), "{state}");
    assert_eq!(
        state["cells"][2]["output"]["stdout"],
        "[5, 5] [1, 2, 3] hi 3\n"
    );
    // The mutation of `v` persists in its producer's slot.
    assert_eq!(state["cells"][3]["output"]["stdout"], "2 3\n");
}

#[test]
fn inputs_survive_errors_and_panics_and_consumed_inputs_are_explained() {
    let dir = Project::new();
    let path = dir.update(
        r#"fn main() -> Result<(), Box<dyn std::error::Error>> {
    // %% Produce
    let model = String::from("expensive");
    let data: Vec<i32> = vec![1, 2, 3];
    // %% Error after borrowing
    println!("using {model}");
    let bad: i32 = "x".parse()?;
    // %% Panic after borrowing
    println!("{}", data.len());
    panic!("boom");
    // %% Still there
    println!("{model} {data:?}");
    // %% Consume
    let owned = model;
    println!("owned {owned}");
    // %% Needs model again
    println!("{}", model.len());
    Ok(())
}
"#,
    );
    let mut engine = Engine::start(&path);
    assert_eq!(engine.run(1)["activity"][0]["status"], "ran");
    assert_eq!(engine.run(2)["activity"][0]["status"], "failed");
    let panicked = engine.run(3);
    assert_eq!(panicked["activity"][0]["status"], "failed", "{panicked}");
    assert!(panicked["cells"][2]["output"]["stderr"]
        .as_str()
        .unwrap()
        .contains("boom"));
    let kept = engine.run(4);
    assert_eq!(
        kept["cells"][3]["output"]["stdout"], "expensive [1, 2, 3]\n",
        "{kept}"
    );
    assert_eq!(
        engine.run(5)["cells"][4]["output"]["stdout"],
        "owned expensive\n"
    );
    let moved = engine.run(6);
    let error = moved["cells"][5]["output"]["stderr"].as_str().unwrap();
    assert!(
        error.contains("`model` from cell 1 was moved by cell 5"),
        "{moved}"
    );
    // Run prerequisites recreates exactly the producer whose value is gone.
    let recovered = engine.run_prerequisites(6);
    assert_eq!(
        recovered["activity"],
        json!([{"cell":1,"status":"ran"},{"cell":6,"status":"ran"}]),
        "{recovered}"
    );
    assert_eq!(recovered["cells"][5]["output"]["stdout"], "9\n");
    assert_eq!(recovered["cells"][0]["resident_stats"]["runs"], 2);
}
