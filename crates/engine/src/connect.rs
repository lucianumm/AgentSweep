//! How to connect each client to the MCP server. AgentSweep prints this and
//! leaves the settings of the client to the person.
use serde::Serialize;
use serde_json::{Value, json};
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, Serialize)]
pub struct Client {
    pub id: &'static str,
    pub name: &'static str,
    /// The settings file to edit. Without one, `text` is a command to run.
    pub file: Option<&'static str>,
    pub text: String,
}
/// The command line program next to the running one.
pub fn cli() -> PathBuf {
    let name = format!("agentsweep{}", std::env::consts::EXE_SUFFIX);
    let Ok(exe) = std::env::current_exe() else {
        return name.into();
    };
    let dir = exe.parent().unwrap_or(Path::new(""));
    // On Windows the names of both programs differ only in case.
    [dir.join("cli").join(&name), dir.join(&name)]
        .into_iter()
        .find(|p| p.is_file() && *p != exe)
        .unwrap_or_else(|| name.into())
}
pub fn clients(exe: &Path) -> Vec<Client> {
    let exe = exe.to_string_lossy();
    let exe: &str = &exe;
    let run = if exe.contains(' ') {
        format!("\"{exe}\"")
    } else {
        exe.into()
    };
    let pretty = |v: Value| serde_json::to_string_pretty(&v).unwrap_or_default();
    let usual = || pretty(json!({"mcpServers": {"agentsweep": {"command": exe, "args": ["mcp"]}}}));
    let command = |id, name, text: String| Client {
        id,
        name,
        file: None,
        text,
    };
    let file = |id, name, file, text: String| Client {
        id,
        name,
        file: Some(file),
        text,
    };
    vec![
        command(
            "claude-code",
            "Claude Code",
            format!("claude mcp add --scope user agentsweep -- {run} mcp"),
        ),
        command(
            "codex",
            "Codex",
            format!("codex mcp add agentsweep -- {run} mcp"),
        ),
        command(
            "gemini",
            "Gemini CLI",
            format!("gemini mcp add --scope user agentsweep {run} mcp"),
        ),
        file("cursor", "Cursor", "~/.cursor/mcp.json", usual()),
        file(
            "windsurf",
            "Windsurf",
            "~/.codeium/windsurf/mcp_config.json",
            usual(),
        ),
        file(
            "vscode",
            "VS Code",
            ".vscode/mcp.json",
            pretty(
                json!({"servers": {"agentsweep": {"type": "stdio", "command": exe, "args": ["mcp"]}}}),
            ),
        ),
        file(
            "opencode",
            "OpenCode",
            "~/.config/opencode/opencode.json",
            pretty(
                json!({"mcp": {"agentsweep": {"type": "local", "command": [exe, "mcp"], "enabled": true}}}),
            ),
        ),
        file("json", "MCP", "mcp.json", usual()),
    ]
}
