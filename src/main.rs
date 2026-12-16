mod auto;
mod graph;
mod lab;
mod notebook;
mod notebook_edit;
mod runner;
mod session;

use notebook::Notebook;
use runner::Stage;
use std::{
    env, fs,
    io::{self, BufRead, IsTerminal, Write},
    path::{Path, PathBuf},
    process::ExitCode,
};

const USAGE: &str = "Usage: rnb NOTEBOOK.rs [cells | run CELL]";
const DAG_HELP: &str = "Commands: cells, run CELL, set CELL JSON, show CELL, invalidate CELL, reset, help, quit. Names and 1-based indices are accepted.";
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

fn dag_repl(path: &Path, graph: graph::Graph) -> Result<ExitCode, String> {
    let input = io::stdin();
    let tty = input.is_terminal() && io::stdout().is_terminal();
    let styled =
        tty && env::var_os("NO_COLOR").is_none() && env::var("TERM").as_deref() != Ok("dumb");
    let mut notebook = session::Session::new(path, graph, styled);
    if tty {
        println!("{DAG_HELP}");
    }
    let mut lines = input.lock().lines();
    loop {
        if tty {
            print!("rnb> ");
            io::stdout().flush().map_err(|e| e.to_string())?;
        }
        let Some(line) = lines.next() else { break };
        let line = line.map_err(|e| e.to_string())?;
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        if matches!(line, "quit" | "exit") {
            break;
        }
        if line == "help" {
            println!("{DAG_HELP}");
            continue;
        }
        if line == "reset" {
            notebook.clear();
            continue;
        }

        let (cmd, args) = line.split_once(char::is_whitespace).unwrap_or((line, ""));
        let args = args.trim_start();
        let result = notebook.reload().and_then(|()| match (cmd, args) {
            ("cells", "") => {
                notebook.list();
                Ok(())
            }
            ("run", name) if !name.is_empty() => notebook.run(name),
            ("show", name) if !name.is_empty() => notebook.show(name),
            ("invalidate", name) if !name.is_empty() => notebook.invalidate(name),
            ("set", args) => {
                let (name, json) = args
                    .split_once(char::is_whitespace)
                    .ok_or("Use set CELL JSON")?;
                notebook.set(name, json.trim_start())
            }
            _ => Err(format!("Unknown or incomplete command. {DAG_HELP}")),
        });
        if let Err(error) = result {
            section("rnb", &error, "31", styled);
        }
    }
    Ok(ExitCode::SUCCESS)
}

fn cli() -> Result<ExitCode, String> {
    let mut args = env::args_os().skip(1);
    let file = args.next().ok_or(USAGE)?;
    if file == "lab" {
        lab::serve(args.collect())?;
        return Ok(ExitCode::SUCCESS);
    }
    if file == "--help" || file == "-h" {
        println!("{USAGE}\n{DAG_HELP}\nLegacy comment notebooks: {HELP}");
        return Ok(ExitCode::SUCCESS);
    }
    let file: PathBuf = file.into();
    // Resolve relative to the caller without following a possibly edited symlink;
    // runtime relative paths use the notebook's directory.
    let path = std::path::absolute(file).map_err(|e| e.to_string())?;
    let command = args.next();
    if command.as_deref() == Some(std::ffi::OsStr::new("auto-engine")) {
        let recipe = args.next().map(PathBuf::from);
        if args.next().is_some() {
            return Err(USAGE.into());
        }
        auto::engine(&path, recipe.as_deref())?;
        return Ok(ExitCode::SUCCESS);
    }
    if let Some(graph) = session::read_graph(&path)? {
        return match command {
            None => dag_repl(&path, graph),
            Some(cmd) if cmd == "cells" && args.next().is_none() => {
                session::Session::new(&path, graph, false).list();
                Ok(ExitCode::SUCCESS)
            }
            Some(cmd) if cmd == "run" => {
                let name = args
                    .next()
                    .and_then(|arg| arg.into_string().ok())
                    .ok_or(USAGE)?;
                if args.next().is_some() {
                    return Err(USAGE.into());
                }
                session::Session::new(&path, graph, false).run(&name)?;
                Ok(ExitCode::SUCCESS)
            }
            _ => Err(USAGE.into()),
        };
    }
    match command {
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
