use std::{
    fs,
    io::{BufRead, BufReader, Write},
    path::{Path, PathBuf},
    process::{Command, Output, Stdio},
    sync::atomic::{AtomicU32, Ordering},
};

static NEXT: AtomicU32 = AtomicU32::new(0);

struct Case(PathBuf);
impl Case {
    fn new() -> Self {
        let path = std::env::temp_dir().join(format!(
            "rnb-tests-{}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&path).unwrap();
        Self(path)
    }

    fn source(&self, text: &str) -> PathBuf {
        let path = self.0.join("my notebook.rs");
        fs::write(&path, text).unwrap();
        path
    }
}
impl Drop for Case {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn cli(path: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_rnb"))
        .arg(path)
        .args(args)
        .output()
        .unwrap()
}
fn stderr(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).into_owned()
}

#[test]
fn same_file_is_plain_rust_and_cell_2_skips_later_cell() {
    let case = Case::new();
    let path = case.0.join("notebook.rs");
    let file = include_str!("../examples/basics.rs");
    fs::write(&path, file).unwrap();

    let exe = case
        .0
        .join(format!("notebook{}", std::env::consts::EXE_SUFFIX));
    let compile = Command::new(std::env::var_os("RUSTC").unwrap_or_else(|| "rustc".into()))
        .arg(&path)
        .arg("-o")
        .arg(&exe)
        .output()
        .unwrap();
    assert!(compile.status.success(), "{}", stderr(&compile));
    let standalone = Command::new(exe).output().unwrap();
    assert!(standalone.status.success());
    assert_eq!(standalone.stdout, b"value=4\nlater\n");
    assert_eq!(standalone.stderr, b"n=2\n");

    let prefix = cli(&path, &["run", "2"]);
    assert!(prefix.status.success(), "{}", stderr(&prefix));
    assert_eq!(prefix.stdout, b"value=4\n");
    assert_eq!(prefix.stderr, b"n=2\n");
    assert_eq!(fs::read_to_string(path).unwrap(), file);
}

#[test]
fn rustc_reports_move_on_original_line() {
    let case = Case::new();
    let path = case.source("fn main() {\n// %% setup\nlet x = String::from(\"é\");\ndrop(x);\n// %% fail\nprintln!(\"{x}\");\n}\n");
    let result = cli(&path, &["run", "2"]);
    let diagnostics = stderr(&result);
    assert!(!result.status.success());
    assert!(diagnostics.contains("E0382"), "{diagnostics}");
    assert!(
        diagnostics.contains(&format!("{}:6:", path.display())),
        "{diagnostics}"
    );
    assert!(result.stdout.is_empty());
}

#[test]
fn later_type_hint_is_not_run_implicitly() {
    let case = Case::new();
    let args = ["run", "1"];
    let file = "fn main() {\n// %% first\nlet mut xs = Vec::new();\n// %% second\nxs.push(1_u8);\nprintln!(\"later\");\n}";
    let path = case.source(file);
    let first = cli(&path, &args);
    assert!(!first.status.success());
    assert!(stderr(&first).contains("E0282"));
    assert!(first.stdout.is_empty());
    let output = cli(&path, &["run", "2"]);
    assert!(output.status.success(), "{}", stderr(&output));
    assert_eq!(output.stdout, b"later\n");

    case.source(&file.replace("xs = Vec::new()", "xs: Vec<u8> = Vec::new()"));
    let fixed = cli(&path, &args);
    assert!(fixed.status.success(), "{}", stderr(&fixed));
    assert!(fixed.stdout.is_empty());
}

#[test]
fn repl_recovers_from_syntax_error_then_panic_and_replays() {
    let case = Case::new();
    let path = case.source(include_str!("../examples/basics.rs"));
    let mut session = Command::new(env!("CARGO_BIN_EXE_rnb"))
        .arg(&path)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut input = session.stdin.take().unwrap();
    let mut output = BufReader::new(session.stdout.take().unwrap());
    let mut line = String::new();
    writeln!(input, "cells").unwrap();
    for label in ["borrow", "move and shadow", "later"] {
        line.clear();
        output.read_line(&mut line).unwrap();
        assert!(line.contains(label), "{line}");
    }

    case.source("fn main() { let = ; }");
    writeln!(input, "run 1").unwrap();
    for fragment in ["[rnb]", "Notebook syntax"] {
        line.clear();
        output.read_line(&mut line).unwrap();
        assert!(line.contains(fragment), "{line}");
    }

    case.source("fn main() {\n// %% edited\neprintln!(\"before\");\npanic!(\"test panic\");\n}\n");
    writeln!(input, "run 1").unwrap();
    let mut panic_text = String::new();
    loop {
        line.clear();
        assert!(output.read_line(&mut line).unwrap() > 0);
        panic_text.push_str(&line);
        if line.starts_with("Program failed:") {
            break;
        }
    }
    for fragment in ["[stderr]", "before", "test panic"] {
        assert!(panic_text.contains(fragment), "{panic_text}");
    }

    case.source(
        "fn main() {\n// %% edited again\nprintln!(\"fresh\");\neprintln!(\"detail\");\n}\n",
    );
    writeln!(input, "run 1\nrun 1\nquit").unwrap();
    let mut tail = String::new();
    std::io::Read::read_to_string(&mut output, &mut tail).unwrap();
    assert_eq!(tail, "[stdout]\nfresh\n[stderr]\ndetail\n".repeat(2));
    assert!(session.wait().unwrap().success());
}

#[test]
fn timed_out_program_is_stopped() {
    let case = Case::new();
    let path = case.source("fn main() { std::thread::sleep(std::time::Duration::from_secs(30)); }");
    let result = cli(&path, &["run", "1"]);
    assert!(!result.status.success());
    assert!(stderr(&result).contains("timed out"));
}

#[test]
fn preserves_nested_scope_includes_false_markers_and_helpers() {
    let case = Case::new();
    let path = case.source(
        r####"fn main() {
    // %% calculate
    let text = r###"first
// %% fake
third"###;
    let n = {
        // %% nested
        text.lines().count()
    };
    /* outer /* nested */
// %% hidden
    */
    // %% report
    println!("{}", add(n));
    // %% not executed
    unreachable!();
}
fn add(n: usize) -> usize { n + 1 }
"####,
    );
    let cells = cli(&path, &["cells"]);
    assert!(cells.status.success(), "{}", stderr(&cells));
    assert_eq!(String::from_utf8_lossy(&cells.stdout).lines().count(), 3);
    let run = cli(&path, &["run", "2"]);
    assert!(run.status.success(), "{}", stderr(&run));
    assert_eq!(run.stdout, b"4\n");
}

#[test]
fn rerunning_replays_prior_side_effects() {
    let case = Case::new();
    let path = case.source(
        r#"fn main() {
    // %% side effect
    use std::io::Write;
    let mut file = std::fs::OpenOptions::new().append(true).create(true).open("counter").unwrap();
    writeln!(file, "repeat").unwrap();
    // %% target
    println!("target");
    // %% future
    std::fs::write("future", "").unwrap();
}"#,
    );
    for _ in 0..2 {
        let out = cli(&path, &["run", "2"]);
        assert!(out.status.success(), "{}", stderr(&out));
        assert_eq!(out.stdout, b"target\n");
    }
    assert_eq!(
        fs::read(case.0.join("counter")).unwrap(),
        b"repeat\nrepeat\n"
    );
    assert!(!case.0.join("future").exists());
}
