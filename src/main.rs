mod notebook;
mod runner;

use notebook::Notebook;
use runner::Stage;
use std::{
    env, fs,
    io::{self, BufRead, IsTerminal, Write},
    path::{Path, PathBuf},
    process::ExitCode,
};

const USAGE: &str = "Usage: rnb NOTEBOOK.rs [cells | run N]";
const HELP: &str = "Commands: cells, run N, help, quit. Each run starts a fresh process and replays earlier cells.";
// Prevent notebook output from injecting terminal controls in the REPL.
fn plain(body: &str) -> String {
    body.chars()
        .map(|ch| {
            if ch.is_control() && !matches!(ch, '\t' | '\n') {
                '�'
            } else {
                ch
            }
        })
        .collect()
}

fn section(label: &str, body: &str, color: &str, styled: bool) {
    if body.is_empty() {
        return;
    }
    if styled {
        println!("\x1b[{color}m[{label}]\x1b[0m");
    } else {
        println!("[{label}]");
    }
    print!("{}", plain(body));
    if !body.ends_with('\n') {
        println!();
    }
}

fn load(path: &Path) -> Result<Notebook, String> {
    Notebook::parse(fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?)
        .map_err(|e| format!("{}: {e}", path.display()))
}

fn list(path: &Path) -> Result<(), String> {
    for (i, cell) in load(path)?.cells.iter().enumerate() {
        let label = if cell.label.is_empty() {
            "(untitled)"
        } else {
            &cell.label
        };
        println!("{:>3}  line {:<5} {}", i + 1, cell.line, plain(label));
    }
    Ok(())
}

fn failure(stage: &Stage) -> String {
    stage
        .stop
        .map(str::to_owned)
        .unwrap_or_else(|| stage.status.to_string())
}

fn run(path: &Path, n: usize, interactive: bool, styled: bool) -> Result<ExitCode, String> {
    let prefix = load(path)?.prefix(n)?;
    let result = runner::execute(path, &prefix)?;
    let compiler = result.compiler;
    if interactive {
        section("compiler stdout", &compiler.stdout, "36", styled);
        section("compiler diagnostics", &compiler.stderr, "33", styled);
    } else {
        eprint!("{}{}", compiler.stdout, compiler.stderr);
    }
    if !compiler.success() {
        return Err(format!("Compilation failed: {}. If a later cell supplies a type, annotate it before this boundary.", failure(&compiler)));
    }
    let program = result.program.ok_or("No program was run")?;
    if interactive {
        section("stdout", &program.stdout, "36", styled);
        section("stderr", &program.stderr, "31", styled);
    } else {
        print!("{}", program.stdout);
        eprint!("{}", program.stderr);
    }
    if !program.success() {
        return Err(format!("Program failed: {}", failure(&program)));
    }
    Ok(ExitCode::SUCCESS)
}

fn cell_number(text: &str) -> Result<usize, String> {
    text.parse()
        .map_err(|_| "Use a positive cell number: run N".into())
}

fn repl(path: &Path) -> Result<ExitCode, String> {
    let input = io::stdin();
    let tty = input.is_terminal() && io::stdout().is_terminal();
    let styled =
        tty && env::var_os("NO_COLOR").is_none() && env::var("TERM").as_deref() != Ok("dumb");
    if tty {
        println!("{HELP}");
    }
    let mut lines = input.lock().lines();
    loop {
        if tty {
            print!("rnb> ");
            io::stdout().flush().map_err(|e| e.to_string())?;
        }
        let Some(line) = lines.next() else { break };
        let line = line.map_err(|e| e.to_string())?;
        let words: Vec<_> = line.split_whitespace().collect();
        let result = match words.as_slice() {
            [] => continue,
            ["quit" | "exit"] => break,
            ["help"] => {
                println!("{HELP}");
                continue;
            }
            ["cells"] => list(path),
            ["run", n] => cell_number(n)
                .and_then(|n| run(path, n, true, styled))
                .map(|_| ()),
            _ => Err(format!("Unknown command. {HELP}")),
        };
        if let Err(error) = result {
            section("rnb", &error, "31", styled);
        }
    }
    Ok(ExitCode::SUCCESS)
}

fn cli() -> Result<ExitCode, String> {
    let mut args = env::args_os().skip(1);
    let file = args.next().ok_or(USAGE)?;
    if file == "--help" || file == "-h" {
        println!("{USAGE}\n{HELP}");
        return Ok(ExitCode::SUCCESS);
    }
    let file: PathBuf = file.into();
    // Resolve relative to the caller without following a possibly edited symlink;
    // runtime relative paths use the notebook's directory.
    let path = std::path::absolute(file).map_err(|e| e.to_string())?;
    match args.next() {
        None => repl(&path),
        Some(cmd) if cmd == "cells" && args.next().is_none() => {
            list(&path)?;
            Ok(ExitCode::SUCCESS)
        }
        Some(cmd) if cmd == "run" => {
            let n = args
                .next()
                .and_then(|n| n.into_string().ok())
                .ok_or(USAGE)?;
            if args.next().is_some() {
                return Err(USAGE.into());
            }
            run(&path, cell_number(&n)?, false, false)
        }
        _ => Err(USAGE.into()),
    }
}

fn main() -> ExitCode {
    match cli() {
        Ok(code) => code,
        Err(error) => {
            eprintln!("rnb: {}", plain(&error));
            ExitCode::FAILURE
        }
    }
}
