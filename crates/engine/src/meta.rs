//! Reads the title and the project of a conversation from the ends of its file.
//! Nothing else from the content is kept.
use crate::model::clean;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{
    fs::File,
    io::{Read, Seek, SeekFrom},
    path::{Path, PathBuf},
};

const HEAD: u64 = 96 * 1024;
const LONG_HEAD: u64 = 1024 * 1024;
const TAIL: u64 = 32 * 1024;
pub const TITLE: usize = 110;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Meta {
    pub title: Option<String>,
    pub cwd: Option<PathBuf>,
}
fn slice(f: &mut File, from: u64, len: u64) -> String {
    let mut buf = vec![];
    let _ = f.seek(SeekFrom::Start(from));
    let _ = f.take(len).read_to_end(&mut buf);
    String::from_utf8_lossy(&buf).into_owned()
}
/// The value of `"key": "…"`, wherever it first appears.
fn field(text: &str, key: &str) -> Option<String> {
    let mark = format!("\"{key}\"");
    let mut rest = text;
    while let Some(at) = rest.find(&mark) {
        rest = &rest[at + mark.len()..];
        let Some(v) = rest.trim_start().strip_prefix(':').map(str::trim_start) else {
            continue;
        };
        if !v.starts_with('"') {
            continue;
        }
        let mut one = serde_json::Deserializer::from_str(v).into_iter::<String>();
        if let Some(Ok(s)) = one.next()
            && !s.trim().is_empty()
        {
            return Some(s);
        }
    }
    None
}
/// A path as written by the client, or a `file://` address.
pub fn folder(raw: &str) -> Option<PathBuf> {
    let mut s = raw.trim().to_string();
    if let Some(rest) = s.strip_prefix("file://") {
        let mut out = vec![];
        let b = rest.as_bytes();
        let mut i = 0;
        while i < b.len() {
            let hex = rest
                .get(i + 1..i + 3)
                .and_then(|h| u8::from_str_radix(h, 16).ok());
            match (b[i], hex) {
                (b'%', Some(v)) => {
                    out.push(v);
                    i += 3
                }
                (c, _) => {
                    out.push(c);
                    i += 1
                }
            }
        }
        s = String::from_utf8(out).ok()?;
        // file:///c%3A/dev/app
        if s.as_bytes().get(2) == Some(&b':') && s.starts_with('/') {
            s = s[1..].replace('/', "\\");
        }
    }
    let mut c = s.chars();
    let drive = matches!((c.next(), c.next()), (Some(d), Some(':')) if d.is_ascii_alphabetic());
    if drive {
        s[..1].make_ascii_uppercase();
    }
    if !(drive || s.starts_with('/') || s.starts_with("\\\\")) || s.chars().any(char::is_control) {
        return None;
    }
    let trimmed = s.trim_end_matches(['/', '\\']);
    let bare = trimmed.is_empty() || (drive && trimmed.len() == 2);
    Some(PathBuf::from(if bare { &s } else { trimmed }))
}
/// Text the person typed, without what clients add around it.
fn asked(v: &Value) -> Option<String> {
    let raw = match v {
        Value::String(s) => s.clone(),
        Value::Array(parts) => parts
            .iter()
            .filter(|p| {
                p["type"]
                    .as_str()
                    .is_none_or(|t| matches!(t, "text" | "input_text"))
            })
            .filter_map(|p| p["text"].as_str().or(p.as_str()))
            .find(|t| title(t).is_some())?
            .into(),
        _ => return None,
    };
    title(&raw)
}
pub fn title(raw: &str) -> Option<String> {
    let mut s = raw.trim();
    // <task>…</task> and <command-message>…</command-message> hold what was asked.
    for tag in ["task", "command-message", "user_query", "feedback"] {
        if let Some(rest) = s.strip_prefix(&format!("<{tag}>")) {
            s = rest.split(&format!("</{tag}>")).next()?.trim();
        }
    }
    let noise = [
        "<",
        "Caveat:",
        "# AGENTS.md",
        "# Context from",
        "[Request interrupted",
        "This session is being continued",
        "{",
    ];
    if s.is_empty() || noise.iter().any(|n| s.starts_with(n)) {
        return None;
    }
    let line = clean(s, TITLE);
    (!line.is_empty()).then_some(line)
}
fn text<'a>(v: &'a Value, keys: &[&str]) -> Option<&'a str> {
    keys.iter()
        .find_map(|k| v[*k].as_str())
        .filter(|s| !s.trim().is_empty())
}
#[derive(Default)]
struct Lines {
    chosen: Option<String>,
    named: Option<String>,
    summary: Option<String>,
    first: Option<String>,
    cwd: Option<PathBuf>,
}
impl Lines {
    /// One record of a transcript. Clients differ in names, not in shape.
    fn read(&mut self, v: &Value) {
        let inner = if v["payload"].is_object() {
            &v["payload"]
        } else if v["data"].is_object() {
            &v["data"]
        } else {
            v
        };
        if self.cwd.is_none() {
            let raw = text(
                inner,
                &["cwd", "working_dir", "workdir", "workspaceDirectory"],
            )
            .or_else(|| text(v, &["cwd"]))
            .or_else(|| inner["context"]["cwd"].as_str());
            self.cwd = raw.and_then(folder);
        }
        let kind = v["type"].as_str().unwrap_or_default();
        let sub = inner["type"].as_str().unwrap_or_default();
        match kind {
            "custom-title" => {
                self.chosen = text(v, &["customTitle"])
                    .and_then(title)
                    .or(self.chosen.take())
            }
            "ai-title" | "session_info" => {
                self.named = text(v, &["aiTitle", "name"])
                    .and_then(title)
                    .or(self.named.take())
            }
            "summary" | "session_start" | "session.start" => {
                if let Some(t) = text(v, &["summary", "sessionTitle", "title"]) {
                    self.summary = title(t).or(self.summary.take())
                }
            }
            _ => {}
        }
        for holder in [&v["$set"], v] {
            if let Some(t) = holder["summary"].as_str().and_then(title) {
                self.summary = Some(t)
            }
        }
        if let Some(t) = v["description"].as_str().and_then(title)
            && v["working_dir"].is_string()
        {
            self.summary = Some(t)
        }
        if self.first.is_some() || v["isMeta"] == true || v["isSidechain"] == true {
            return;
        }
        let user = kind == "user"
            || kind == "user.message"
            || sub == "user_message"
            || inner["role"] == "user"
            || v["message"]["role"] == "user";
        if user {
            self.first = [
                &inner["message"]["content"],
                &inner["message"]["parts"],
                &inner["message"],
                &inner["content"],
            ]
            .into_iter()
            .find_map(asked);
        }
    }
    fn done(self) -> Meta {
        Meta {
            title: self.chosen.or(self.named).or(self.summary).or(self.first),
            cwd: self.cwd,
        }
    }
}
/// A JSON Lines transcript.
pub fn transcript(path: &Path) -> Meta {
    let Ok(mut f) = File::open(path) else {
        return Meta::default();
    };
    let size = f.metadata().map(|m| m.len()).unwrap_or(0);
    let mut lines = Lines::default();
    let mut head = slice(&mut f, 0, HEAD);
    for pass in 0..2 {
        for l in head.lines() {
            if let Ok(v) = serde_json::from_str::<Value>(l) {
                lines.read(&v)
            }
        }
        if pass == 1 || size <= HEAD || (lines.cwd.is_some() && lines.first.is_some()) {
            break;
        }
        head = slice(&mut f, 0, LONG_HEAD);
    }
    if lines.cwd.is_none() {
        lines.cwd = ["cwd", "working_dir"]
            .iter()
            .find_map(|k| field(&head, k))
            .and_then(|s| folder(&s));
    }
    if size > HEAD {
        let tail = slice(&mut f, size - TAIL.min(size), TAIL);
        for l in tail.lines().skip(1) {
            if let Ok(v) = serde_json::from_str::<Value>(l) {
                lines.read(&v)
            }
        }
    }
    lines.done()
}
/// One JSON document. Large files are searched, not parsed.
pub fn document(path: &Path, titles: &[&str], folders: &[&str]) -> Meta {
    let Ok(mut f) = File::open(path) else {
        return Meta::default();
    };
    let size = f.metadata().map(|m| m.len()).unwrap_or(0);
    let head = slice(&mut f, 0, HEAD);
    let tail = if size > HEAD {
        slice(&mut f, size - TAIL.min(size), TAIL)
    } else {
        String::new()
    };
    let find = |keys: &[&str]| {
        keys.iter()
            .find_map(|k| field(&head, k).or_else(|| field(&tail, k)))
    };
    Meta {
        title: titles
            .iter()
            .find_map(|k| find(&[k]).and_then(|t| title(&t))),
        cwd: find(folders).and_then(|s| folder(&s)),
    }
}
/// `key: value` lines, as in `workspace.yaml`.
pub fn yaml(path: &Path, titles: &[&str], folders: &[&str]) -> Meta {
    let Ok(mut f) = File::open(path) else {
        return Meta::default();
    };
    let s = slice(&mut f, 0, TAIL);
    let get = |keys: &[&str]| {
        keys.iter().find_map(|k| {
            s.lines().find_map(|l| {
                let v = l.strip_prefix(k)?.strip_prefix(':')?.trim();
                let v = v.trim_matches(['"', '\'']);
                (!v.is_empty() && !matches!(v, "|" | ">" | "|-" | ">-" | "null"))
                    .then(|| v.to_string())
            })
        })
    };
    Meta {
        title: get(titles).and_then(|t| title(&t)),
        cwd: get(folders).and_then(|p| folder(&p)),
    }
}
/// The first heading or line of a Markdown file.
pub fn heading(path: &Path) -> Option<String> {
    let mut f = File::open(path).ok()?;
    let s = slice(&mut f, 0, 4096);
    s.lines()
        .map(|l| l.trim_start_matches('#').trim())
        .find(|l| !l.is_empty())
        .and_then(title)
}
pub fn json(path: &Path) -> Option<Value> {
    let f = File::open(path).ok()?;
    if f.metadata().ok()?.len() > 32 * 1024 * 1024 {
        return None;
    }
    let mut s = String::new();
    f.take(32 * 1024 * 1024).read_to_string(&mut s).ok()?;
    serde_json::from_str(&s).ok()
}
#[cfg(test)]
mod tests {
    use super::*;
    fn read(lines: &str) -> Meta {
        let f = tempfile::NamedTempFile::new().unwrap();
        std::fs::write(f.path(), lines).unwrap();
        transcript(f.path())
    }
    #[test]
    fn titles_and_projects_from_each_client() {
        let claude = read(
            r#"{"type":"queue-operation"}
{"type":"user","isMeta":true,"cwd":"/dev/web","message":{"role":"user","content":"Caveat: ignore"}}
{"type":"user","cwd":"/dev/web","message":{"role":"user","content":[{"type":"text","text":"<system-reminder>x</system-reminder>"},{"type":"text","text":"Fix the\n login"}]}}
"#,
        );
        assert_eq!(claude.title.as_deref(), Some("Fix the login"));
        assert_eq!(claude.cwd, Some("/dev/web".into()));
        let named = read(
            r#"{"type":"ai-title","aiTitle":"Login by OAuth"}
{"type":"user","message":{"role":"user","content":"hello"}}
{"type":"custom-title","customTitle":"OAuth"}
{"type":"ai-title","aiTitle":"Later"}
"#,
        );
        assert_eq!(named.title.as_deref(), Some("OAuth"));
        let codex = read(
            r#"{"timestamp":"t","type":"session_meta","payload":{"id":"1","cwd":"/dev/api"}}
{"type":"response_item","payload":{"type":"message","role":"user","content":[{"type":"input_text","text":"<environment_context>x"}]}}
{"type":"event_msg","payload":{"type":"user_message","message":"Add invoices"}}
"#,
        );
        assert_eq!(codex.title.as_deref(), Some("Add invoices"));
        assert_eq!(codex.cwd, Some("/dev/api".into()));
        let gemini = read(
            r#"{"sessionId":"a","projectHash":"b","startTime":"x"}
{"id":"1","type":"user","content":[{"text":"List the routes"}]}
{"$set":{"summary":"Route list"}}
"#,
        );
        assert_eq!(gemini.title.as_deref(), Some("Route list"));
    }
    #[test]
    fn a_long_first_record_still_gives_the_project() {
        let long = "x".repeat(300_000);
        let m = read(&format!(
            "{{\"type\":\"session_meta\",\"payload\":{{\"base\":\"{long}\",\"cwd\":\"/dev/big\"}}}}\n{{\"type\":\"event_msg\",\"payload\":{{\"type\":\"user_message\",\"message\":\"Go\"}}}}\n"
        ));
        assert_eq!(m.cwd, Some("/dev/big".into()));
        assert_eq!(m.title.as_deref(), Some("Go"));
    }
    #[test]
    fn addresses_become_paths() {
        assert_eq!(
            folder("file:///home/ana/a%20b/"),
            Some("/home/ana/a b".into())
        );
        assert_eq!(folder("file:///c%3A/dev/app"), Some("C:\\dev\\app".into()));
        assert_eq!(folder("vscode-remote://x/y"), None);
        assert_eq!(folder("relative"), None);
        assert_eq!(folder("/"), Some("/".into()));
    }
    #[test]
    fn hostile_text_stays_on_one_plain_line() {
        assert_eq!(
            title("a\u{202e}b\u{1b}[31m\r\nc").as_deref(),
            Some("ab[31m c")
        );
        assert_eq!(title("<environment_context>"), None);
    }
}
