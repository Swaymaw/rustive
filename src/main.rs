mod auto;
mod lab;
mod native;
mod notebook;
mod notebook_edit;
mod runner;

use runner::Stage;
use serde_json::{json, Value};
use std::{
    env,
    io::{self, BufRead, IsTerminal, Write},
    path::PathBuf,
    process::ExitCode,
};

const USAGE: &str = "Workbench Lab\n  workbench-lab lab [PATH] [--port PORT]\n  workbench-lab FILE.rs [--native] [--manifest-path Cargo.toml] [cells | run N | run-all]\n  workbench-lab --version";
const COMMANDS: &str = "Commands: cells, run N, run-all, reset, help, quit. Terminal and Lab share the same cached engine.";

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

pub(crate) fn failure(stage: &Stage) -> String {
    stage
        .stop
        .map(str::to_owned)
        .unwrap_or_else(|| stage.status.to_string())
}

fn format_command(command: &str, arg: Option<&str>) -> Result<Value, String> {
    match (command, arg) {
        ("cells", None) => Ok(json!({"action":"state"})),
        ("run", Some(n)) => Ok(
            json!({"action":"run","cell":n.parse::<u64>().map_err(|_|"Use a 1-based cell number.")?}),
        ),
        ("run-all", None) => Ok(json!({"action":"run_all"})),
        ("reset", None) => Ok(json!({"action":"reset"})),
        _ => Err(COMMANDS.into()),
    }
}

fn report(session: &mut auto::Session, cmd: Value) -> Result<(), String> {
    let listed = cmd["action"] == "state";
    let state = session.dispatch(cmd);
    if let Some(message) = state["diagnostics"].as_str().filter(|s| !s.is_empty()) {
        eprint!("{}", plain(message));
    }
    if state["ok"] != true {
        return Err(state["error"]
            .as_str()
            .unwrap_or("Notebook action failed.")
            .into());
    }
    let cells = state["cells"].as_array().ok_or("No notebook cells.")?;
    if listed {
        for c in cells {
            println!(
                "{:>3}  {:<9}  {}",
                c["number"].as_u64().unwrap_or_default(),
                c["kind"].as_str().unwrap_or_default(),
                plain(c["label"].as_str().unwrap_or_default())
            );
        }
        return Ok(());
    }
    for activity in state["activity"].as_array().into_iter().flatten() {
        if activity["status"] == "reused" {
            continue;
        }
        let i = activity["cell"]
            .as_u64()
            .and_then(|v| v.checked_sub(1))
            .and_then(|v| usize::try_from(v).ok())
            .ok_or("Invalid result cell.")?;
        let cell = cells.get(i).ok_or("Invalid result cell.")?;
        if let Some(s) = cell["output"]["stdout"].as_str() {
            print!("{}", plain(s));
        }
        if let Some(s) = cell["output"]["stderr"].as_str() {
            eprint!("{}", plain(s));
        }
        if let Some(s) = cell["output"]["error"].as_str() {
            return Err(s.into());
        }
    }
    Ok(())
}

fn repl(mut session: auto::Session) -> Result<(), String> {
    let input = io::stdin();
    let tty = input.is_terminal() && io::stdout().is_terminal();
    if tty {
        println!("{COMMANDS}");
    }
    let mut lines = input.lock().lines();
    loop {
        if tty {
            print!("workbench> ");
            io::stdout().flush().map_err(|e| e.to_string())?;
        }
        let Some(line) = lines.next() else { break };
        let line = line.map_err(|e| e.to_string())?;
        let mut words = line.split_whitespace();
        let Some(cmd) = words.next() else { continue };
        if matches!(cmd, "quit" | "exit") {
            break;
        }
        if cmd == "help" {
            println!("{COMMANDS}");
            continue;
        }
        let arg = words.next();
        let result = if words.next().is_some() {
            Err(COMMANDS.into())
        } else {
            format_command(cmd, arg).and_then(|j| report(&mut session, j))
        };
        if let Err(e) = result {
            eprintln!("workbench-lab: {}", plain(&e));
        }
    }
    Ok(())
}

fn cli() -> Result<(), String> {
    let mut args = env::args_os().skip(1);
    let Some(first) = args.next() else {
        println!("{USAGE}");
        return Ok(());
    };
    if first == "lab" {
        return lab::serve(args.collect());
    }
    if first == "--version" || first == "-V" {
        println!("Workbench Lab {}", env!("CARGO_PKG_VERSION"));
        return Ok(());
    }
    if first == "--help" || first == "-h" {
        println!("{USAGE}");
        return Ok(());
    }
    let path = std::path::absolute(PathBuf::from(first)).map_err(|e| e.to_string())?;
    let mut remaining = args.peekable();
    if remaining.peek().is_some_and(|v| v == "auto-engine") {
        remaining.next();
        let recipe = remaining.next().map(PathBuf::from);
        if remaining.next().is_some() {
            return Err(USAGE.into());
        }
        return auto::engine(&path, recipe.as_deref());
    }
    let mut prefer_native = false;
    let mut manifest = None;
    loop {
        match remaining.peek().and_then(|v| v.to_str()) {
            Some("--native") if !prefer_native => {
                remaining.next();
                prefer_native = true;
            }
            Some("--manifest-path") if manifest.is_none() => {
                remaining.next();
                manifest = Some(PathBuf::from(
                    remaining.next().ok_or("Missing Cargo.toml path.")?,
                ));
            }
            _ => break,
        }
    }
    let scratch = manifest
        .as_ref()
        .map(|_| runner::Scratch::new())
        .transpose()
        .map_err(|e| e.to_string())?;
    let recipe = manifest
        .as_ref()
        .zip(scratch.as_ref())
        .map(|(m, s)| lab::cli_cargo_recipe(&path, m, &s.0))
        .transpose()?;
    let mut session = auto::Session::new(&path, recipe.as_deref())?;
    session.prefer_native(prefer_native);
    let Some(command) = remaining.next() else {
        return repl(session);
    };
    let arg = remaining.next();
    if remaining.next().is_some() {
        return Err(USAGE.into());
    }
    let json = format_command(
        command.to_str().ok_or(USAGE)?,
        arg.as_deref().and_then(std::ffi::OsStr::to_str),
    )?;
    report(&mut session, json)
}

fn main() -> ExitCode {
    match cli() {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("workbench-lab: {}", plain(&e));
            ExitCode::FAILURE
        }
    }
}
