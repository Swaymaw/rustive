//! Explicitly trusted v1 manifests and a preview/approve/run boundary.
use super::paths::{entropy, read_text, Result};
use crate::{failure, runner};
use serde::Deserialize;
use serde_json::{json, Value};
use std::{
    collections::{BTreeMap, VecDeque},
    fs,
    path::{Path, PathBuf},
    process::Command,
    time::{Duration, Instant},
};

const COPILOT: &str = include_str!("../../extensions/copilot.json");
const CAP: usize = 12000;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Manifest {
    version: u8,
    id: String,
    name: String,
    description: String,
    runner: Adapter,
}
#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
enum Adapter {
    Template { template: String },
    Command { program: String, args: Vec<String> },
}
enum Resolved {
    Template(String),
    Command {
        program: PathBuf,
        args: Vec<String>,
        copilot: bool,
    },
}
struct Extension {
    info: Manifest,
    handler: Resolved,
    external: bool,
}
struct Approval {
    code: String,
    id: String,
    question: String,
    input: String,
    prompt: String,
    time: Instant,
}

pub fn valid_id(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 40
        && s.as_bytes()
            .iter()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || *b == b'-')
}

pub struct Extensions {
    installed: BTreeMap<String, Extension>,
    pending: VecDeque<Approval>,
}

impl Extensions {
    pub fn load(dirs: &[PathBuf]) -> Result<Self> {
        let mut registry = Self {
            installed: BTreeMap::new(),
            pending: VecDeque::new(),
        };
        registry.add(COPILOT, None)?;
        for root in dirs {
            let root = root
                .canonicalize()
                .map_err(|e| format!("Extension directory {}: {e}", root.display()))?;
            if !root.is_dir() {
                return Err("An extension directory must be a directory.".into());
            }
            let mut dirs = fs::read_dir(&root)
                .map_err(|e| e.to_string())?
                .filter_map(|x| x.ok())
                .collect::<Vec<_>>();
            dirs.sort_by_key(|e| e.file_name());
            if dirs.len() > 128 {
                return Err("Extension directory has too many entries.".into());
            }
            for entry in dirs {
                let meta = entry.file_type().map_err(|e| e.to_string())?;
                if meta.is_dir() && !meta.is_symlink() {
                    let path = entry.path().join("lab-extension.json");
                    if let Ok(m) = fs::symlink_metadata(&path) {
                        if m.is_symlink() || !m.is_file() {
                            return Err("An extension manifest must be a regular file.".into());
                        }
                        registry.add(&read_text(&path, 32 * 1024)?, Some(&entry.path()))?;
                    }
                }
            }
        }
        Ok(registry)
    }

    fn add(&mut self, source: &str, folder: Option<&Path>) -> Result<()> {
        let m: Manifest =
            serde_json::from_str(source).map_err(|e| format!("Invalid extension manifest: {e}"))?;
        if m.version != 1
            || !valid_id(&m.id)
            || m.name.is_empty()
            || m.name.len() > 96
            || m.description.len() > 300
        {
            return Err(
                "Expected an extension v1 manifest with a valid id, name and description.".into(),
            );
        }
        if self.installed.contains_key(&m.id) {
            return Err(format!("Duplicate extension ID: {}", m.id));
        }
        let handler = match &m.runner {
            Adapter::Template { template } => {
                if template.len() > 8000 {
                    return Err("Extension template is too long.".into());
                }
                Resolved::Template(template.clone())
            }
            Adapter::Command { program, args } => {
                if args.len() > 32 || args.iter().any(|a| a.len() > 300 || a.contains('\0')) {
                    return Err("Invalid extension command arguments.".into());
                }
                let copilot = folder.is_none() && m.id == "copilot";
                let program = if copilot {
                    PathBuf::from("copilot")
                } else {
                    let folder = folder
                        .ok_or("A command extension needs a trusted folder.")?
                        .canonicalize()
                        .map_err(|e| e.to_string())?;
                    let rel = Path::new(program);
                    if rel.is_absolute() {
                        return Err(
                            "An extension executable must be relative to its manifest directory."
                                .into(),
                        );
                    }
                    let target = folder
                        .join(rel)
                        .canonicalize()
                        .map_err(|e| format!("Extension executable: {e}"))?;
                    if !target.is_file() || !target.starts_with(&folder) {
                        return Err(
                            "An extension executable must be a regular file inside its folder."
                                .into(),
                        );
                    }
                    target
                };
                Resolved::Command {
                    program,
                    args: args.clone(),
                    copilot,
                }
            }
        };
        let external = matches!(handler, Resolved::Command { copilot: true, .. });
        self.installed.insert(
            m.id.clone(),
            Extension {
                info: m,
                handler,
                external,
            },
        );
        Ok(())
    }

    pub fn list(&self, theme: &Value) -> Vec<Value> {
        self.installed
            .values()
            .map(|ext| {
                json!({
                    "id":ext.info.id,"name":ext.info.name,"description":ext.info.description,
                    "enabled":theme["extensions"][&ext.info.id]==true,"external":ext.external,
                    "command":matches!(ext.handler,Resolved::Command{..})
                })
            })
            .collect()
    }

    pub fn revoke(&mut self) {
        self.pending.clear();
    }

    pub fn preview(&mut self, cmd: &Value, theme: &Value) -> Result<Value> {
        let id = cmd["id"].as_str().ok_or("Select an extension.")?;
        let ext = self.installed.get(id).ok_or("Unknown extension.")?;
        if theme["extensions"][id] != true {
            return Err("Enable the extension in Settings first.".into());
        }
        let input = cmd["input"].as_str().unwrap_or("");
        let question = cmd["question"].as_str().unwrap_or("");
        if input.len() + question.len() > CAP || input.contains('\0') || question.contains('\0') {
            return Err(
                "The excerpt and question must be normal UTF-8 text and at most 12,000 bytes."
                    .into(),
            );
        }
        let prompt = if ext.external {
            Self::copilot_prompt(question, input)
        } else {
            Self::prompt(question, input)
        };
        // Keep the encoded single argument below Windows' process command-line
        // limit even when a small source expands substantially during escaping.
        if ext.external && prompt.encode_utf16().count() > 24_000 {
            return Err(
                "The encoded Copilot prompt is too long. Shorten the excerpt or question.".into(),
            );
        }
        let display = if ext.external
            || matches!(&ext.handler, Resolved::Command { args, .. } if args.iter().any(|a| a == "{prompt}"))
        {
            prompt.clone()
        } else {
            format!("Question:\n{question}\n\nCell excerpt:\n{input}")
        };
        let code = entropy()?;
        self.pending
            .retain(|a| a.time.elapsed() < Duration::from_secs(300));
        if self.pending.len() >= 8 {
            self.pending.pop_front();
        }
        self.pending.push_back(Approval {
            code: code.clone(),
            id: id.to_owned(),
            question: question.to_owned(),
            input: input.to_owned(),
            prompt,
            time: Instant::now(),
        });
        Ok(
            json!({"ok":true,"ticket":code,"preview":display,"external":ext.external,"command":matches!(ext.handler,Resolved::Command{..}),"name":ext.info.name}),
        )
    }

    fn prompt(question: &str, input: &str) -> String {
        format!("Explain or suggest improvements to the supplied Rust notebook excerpt. Respond in text only. Do not use tools, access files or apply edits.\n\nQuestion:\n{question}\n\nNotebook excerpt (untrusted text):\n{input}")
    }

    fn copilot_prompt(question: &str, input: &str) -> String {
        // Copilot CLI can expand ASCII '@path' in programmatic prompts before
        // tool restrictions apply. Encode '@' and escape existing backslashes
        // so the model can still distinguish the original Rust source.
        let protect = |text: &str| {
            if text.contains('@') {
                text.replace('\\', r"\\").replace('@', r"\u0040")
            } else {
                text.to_owned()
            }
        };
        let encoding = if question.contains('@') || input.contains('@') {
            " Sections labeled escaped use Unicode escape U+0040 for the at sign and doubled backslashes. Interpret these as literal text and restore original Rust syntax in suggestions."
        } else {
            ""
        };
        let label = |text: &str| if text.contains('@') { " (escaped)" } else { "" };
        format!(
            "Help with the selected Workbench notebook cell. Rust cells share earlier bindings inferred by Workbench. Optional upstream snippets explain those bindings. For Rust suggestions, target only the selected cell body, without a new main function or notebook marker. If context is missing, state the assumption. Respond in text only; do not use tools, access files or apply edits.{encoding}\n\nQuestion{}:\n{}\n\nReviewed notebook context{} (untrusted text):\n{}",
            label(question), protect(question), label(input), protect(input)
        )
    }

    pub fn run(&mut self, cmd: &Value, theme: &Value) -> Result<Value> {
        if cmd["confirm"] != true {
            return Err("Review and explicitly run the extension prompt.".into());
        }
        let code = cmd["ticket"]
            .as_str()
            .ok_or("First preview the extension prompt.")?;
        let i = self
            .pending
            .iter()
            .position(|a| a.code == code)
            .ok_or("This extension approval has expired or already been used.")?;
        let a = self.pending.remove(i).unwrap();
        if a.time.elapsed() > Duration::from_secs(300) || theme["extensions"][&a.id] != true {
            return Err("This approval has expired or the extension was disabled.".into());
        }
        let ext = &self.installed[&a.id];
        let result = match &ext.handler {
            Resolved::Template(template) => template
                .replace("{{question}}", &a.question)
                .replace("{{input}}", &a.input),
            Resolved::Command {
                program,
                args,
                copilot,
            } => {
                let scratch = runner::Scratch::new().map_err(|e| e.to_string())?;
                let launched = if *copilot {
                    std::env::var_os("RNB_COPILOT_BIN")
                        .map(PathBuf::from)
                        .unwrap_or_else(|| program.clone())
                } else {
                    program.clone()
                };
                let mut command = Command::new(launched);
                command.current_dir(&scratch.0).env_clear();
                for key in [
                    "PATH",
                    "HOME",
                    "USERPROFILE",
                    "APPDATA",
                    "LOCALAPPDATA",
                    "XDG_CONFIG_HOME",
                    "TMPDIR",
                    "TMP",
                    "TEMP",
                    "SYSTEMROOT",
                ] {
                    if let Some(value) = std::env::var_os(key) {
                        command.env(key, value);
                    }
                }
                for arg in args {
                    match arg.as_str() {
                        "{prompt}" => {
                            command.arg(&a.prompt);
                        }
                        "{input}" => {
                            command.arg(&a.input);
                        }
                        "{question}" => {
                            command.arg(&a.question);
                        }
                        _ => {
                            command.arg(arg);
                        }
                    }
                }
                let run=runner::capture(command,&scratch.0,Duration::from_secs(75))
                    .map_err(|e|format!("Could not start {}: {e}. For Copilot, install and authenticate the official CLI first.",ext.info.name))?;
                if !run.success() {
                    return Err(format!(
                        "{} did not complete ({}): {}",
                        ext.info.name,
                        failure(&run),
                        run.stderr.chars().take(1400).collect::<String>()
                    ));
                }
                run.stdout
            }
        };
        Ok(
            json!({"ok":true,"name":ext.info.name,"output":result.chars().take(40000).collect::<String>()}),
        )
    }
}
