//! Explicitly trusted v1 manifests and a preview/approve/run boundary.
mod setup;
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
    setup: Option<setup::SetupSpec>,
    developer_override_env: Option<String>,
}
#[derive(Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
enum Adapter {
    Template { template: String },
    Command { program: String, args: Vec<String> },
    ManagedCommand { args: Vec<String> },
}
enum Resolved {
    Template(String),
    Command {
        program: Option<PathBuf>,
        args: Vec<String>,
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
    setup: setup::Manager,
}

impl Extensions {
    pub fn load(dirs: &[PathBuf], state: &Path) -> Result<Self> {
        let mut registry = Self {
            installed: BTreeMap::new(),
            pending: VecDeque::new(),
            setup: setup::Manager::new(state)?,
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
        if let Some(spec) = &m.setup {
            spec.validate()?;
        }
        if m.developer_override_env.as_ref().is_some_and(|key| {
            folder.is_some()
                || !key.starts_with("RNB_")
                || key.len() > 48
                || !key
                    .bytes()
                    .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit() || b == b'_')
        }) {
            return Err(
                "A developer executable override is allowed only on bundled manifests.".into(),
            );
        }
        let args_ok = |args: &[String]| {
            args.len() <= 32
                && args
                    .iter()
                    .all(|arg| arg.len() <= 300 && !arg.contains('\0'))
        };
        let handler = match &m.runner {
            Adapter::Template { template } => {
                if m.setup.is_some() || template.len() > 8000 {
                    return Err("Templates cannot install a provider or exceed 8,000 bytes.".into());
                }
                Resolved::Template(template.clone())
            }
            Adapter::Command { program, args } => {
                if !args_ok(args) || m.setup.as_ref().is_some_and(|s| s.install.is_some()) {
                    return Err("Invalid local extension command configuration.".into());
                }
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
                        "An extension executable must be a regular file inside its folder.".into(),
                    );
                }
                Resolved::Command {
                    program: Some(target),
                    args: args.clone(),
                }
            }
            Adapter::ManagedCommand { args } => {
                if !args_ok(args) || m.setup.as_ref().is_none_or(|s| s.install.is_none()) {
                    return Err(
                        "Managed extensions require a pinned installer and valid CLI arguments."
                            .into(),
                    );
                }
                Resolved::Command {
                    program: None,
                    args: args.clone(),
                }
            }
        };
        let external = m.setup.is_some();
        if external
            && !matches!(&handler, Resolved::Command { args, .. } if args.iter().filter(|a| a.as_str() == "{prompt}").count() == 1 && !args.iter().any(|a| matches!(a.as_str(),"{input}"|"{question}")))
        {
            return Err(
                "Provider commands must transmit only one reviewed prompt argument.".into(),
            );
        }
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
                    "command":matches!(ext.handler,Resolved::Command{..}),"setup":ext.info.setup.is_some(),
                    "ready":self.is_ready(ext)
                })
            })
            .collect()
    }

    fn developer_executable(ext: &Extension) -> Option<PathBuf> {
        ext.info
            .developer_override_env
            .as_deref()
            .and_then(std::env::var_os)
            .map(PathBuf::from)
            .filter(|p| p.is_absolute() && p.is_file())
    }

    fn executable(&self, ext: &Extension) -> Option<PathBuf> {
        Self::developer_executable(ext).or_else(|| match &ext.handler {
            Resolved::Command {
                program: Some(p), ..
            } => Some(p.clone()),
            Resolved::Command { program: None, .. } => self
                .setup
                .executable(&ext.info.id, ext.info.setup.as_ref()?),
            Resolved::Template(_) => None,
        })
    }

    fn is_ready(&self, ext: &Extension) -> bool {
        ext.info.setup.is_none()
            || Self::developer_executable(ext).is_some()
            || (self.executable(ext).is_some() && self.setup.connected(&ext.info.id))
    }

    pub fn setup(&mut self, request: &Value, _theme: &Value) -> Result<Value> {
        let id = request["id"].as_str().ok_or("Select an extension.")?;
        let ext = self.installed.get(id).ok_or("Unknown extension.")?;
        let spec = ext
            .info
            .setup
            .as_ref()
            .ok_or("This extension does not require setup.")?;
        let executable = self.executable(ext);
        if request["operation"] == "status" && Self::developer_executable(ext).is_some() {
            return Ok(json!({"ok":true,"id":id,"phase":"ready","installed":true}));
        }
        self.setup.setup(id, spec, executable, request)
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

    /// Consume an approval ticket and prepare the provider call. The call
    /// itself happens in [`Extensions::execute`], outside the Lab lock.
    pub fn approve(&mut self, cmd: &Value, theme: &Value) -> Result<Approved> {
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
        let a = self.pending.remove(i).expect("position is in range");
        if a.time.elapsed() > Duration::from_secs(300) || theme["extensions"][&a.id] != true {
            return Err("This approval has expired or the extension was disabled.".into());
        }
        let ext = &self.installed[&a.id];
        let name = ext.info.name.clone();
        let args = match &ext.handler {
            Resolved::Template(template) => {
                let output = template
                    .replace("{{question}}", &a.question)
                    .replace("{{input}}", &a.input);
                return Ok(Approved::Output { name, output });
            }
            Resolved::Command { args, .. } => args,
        };
        if !self.is_ready(ext) {
            return Err("Connect this provider in Settings before sending a prompt.".into());
        }
        let launched = self
            .executable(ext)
            .ok_or("The extension executable is not available.")?;
        let scratch = runner::Scratch::new().map_err(|e| e.to_string())?;
        let mut command = Command::new(launched);
        command.current_dir(&scratch.0);
        setup::process_env(&mut command);
        if let Some(spec) = &ext.info.setup {
            self.setup.patch_env(&mut command, &ext.info.id, spec);
        }
        for arg in args {
            command.arg(match arg.as_str() {
                "{prompt}" => &a.prompt,
                "{input}" => &a.input,
                "{question}" => &a.question,
                _ => arg,
            });
        }
        Ok(Approved::Command {
            name,
            command,
            scratch,
        })
    }

    /// Run an approved provider call. This needs no Lab state, so a slow
    /// provider does not block the file tree or other notebooks.
    pub fn execute(approved: Approved) -> Result<Value> {
        let (name, output) = match approved {
            Approved::Output { name, output } => (name, output),
            Approved::Command {
                name,
                command,
                scratch,
            } => {
                let run = runner::capture(command, &scratch.0, Duration::from_secs(75)).map_err(
                    |e| {
                        format!("Could not start {name}: {e}. Check the extension configuration in Settings.")
                    },
                )?;
                if !run.success() {
                    return Err(format!(
                        "{name} did not complete ({}): {}",
                        failure(&run),
                        run.stderr.chars().take(1400).collect::<String>()
                    ));
                }
                (name, run.stdout)
            }
        };
        Ok(json!({"ok":true,"name":name,"output":output.chars().take(40000).collect::<String>()}))
    }
}

/// An extension call that passed review and is ready to run.
pub enum Approved {
    Output {
        name: String,
        output: String,
    },
    Command {
        name: String,
        command: Command,
        scratch: runner::Scratch,
    },
}
