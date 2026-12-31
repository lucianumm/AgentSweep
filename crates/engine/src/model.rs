//! What a scan reports. One residue is one thing a person can decide about: a
//! whole conversation with its attachments, a cache folder, an old version.
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Conversation,
    Checkpoint,
    Worktree,
    Attachment,
    Plan,
    Browser,
    Workspace,
    Backup,
    Cache,
    Index,
    Log,
    Temporary,
    OldVersion,
}
impl Kind {
    pub const ALL: [Kind; 13] = [
        Kind::Conversation,
        Kind::Checkpoint,
        Kind::Worktree,
        Kind::Attachment,
        Kind::Plan,
        Kind::Browser,
        Kind::Workspace,
        Kind::Backup,
        Kind::Cache,
        Kind::Index,
        Kind::Log,
        Kind::Temporary,
        Kind::OldVersion,
    ];
    pub fn slug(self) -> &'static str {
        match self {
            Kind::Conversation => "conversation",
            Kind::Checkpoint => "checkpoint",
            Kind::Worktree => "worktree",
            Kind::Attachment => "attachment",
            Kind::Plan => "plan",
            Kind::Browser => "browser",
            Kind::Workspace => "workspace",
            Kind::Backup => "backup",
            Kind::Cache => "cache",
            Kind::Index => "index",
            Kind::Log => "log",
            Kind::Temporary => "temporary",
            Kind::OldVersion => "old_version",
        }
    }
    pub fn parse(s: &str) -> Option<Self> {
        let s = s.replace('-', "_");
        Self::ALL.into_iter().find(|k| k.slug() == s)
    }
    /// The level when nothing else is known about the residue.
    pub fn level(self) -> Level {
        match self {
            Kind::Cache | Kind::Index | Kind::Log | Kind::Temporary | Kind::OldVersion => {
                Level::Safe
            }
            Kind::Worktree => Level::Work,
            _ => Level::History,
        }
    }
}
/// What a person gives up when the residue is gone for good.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Level {
    /// The agent creates it again, or nothing reads it any more.
    Safe,
    /// Past work that the agent can still reopen.
    History,
    /// May hold source code that exists nowhere else.
    Work,
}
impl Level {
    pub fn slug(self) -> &'static str {
        match self {
            Level::Safe => "safe",
            Level::History => "history",
            Level::Work => "work",
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Busy {
    /// A running process has it open, or runs from it.
    Open,
    /// The agent lists it as a live session.
    Live,
    /// Written moments ago.
    Recent,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Presence {
    Present,
    /// The folder is gone while the place that held it is still there.
    Missing,
    /// The folder is on a drive or a system that cannot be checked from here.
    Unknown,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Part {
    pub path: PathBuf,
    pub files: u64,
    pub bytes: u64,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Residue {
    pub id: String,
    pub agent: String,
    pub kind: Kind,
    pub level: Level,
    /// The project the agent was working on.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub project: Option<PathBuf>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub presence: Option<Presence>,
    /// The title of the conversation, or the first thing the person asked.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub task: Option<String>,
    /// The conversation it belonged to no longer exists.
    pub orphan: bool,
    pub parts: Vec<Part>,
    pub files: u64,
    pub bytes: u64,
    /// Newest change inside, in Unix seconds.
    pub modified: i64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub busy: Option<Busy>,
}
impl Residue {
    pub fn path(&self) -> &Path {
        &self.parts[0].path
    }
    /// Offered without asking the person to weigh anything.
    pub fn suggested(&self) -> bool {
        self.level == Level::Safe && self.busy.is_none()
    }
    pub fn fingerprint(&self) -> (u64, u64, i64) {
        (self.files, self.bytes, self.modified)
    }
    pub fn age_days(&self, now: i64) -> i64 {
        (now - self.modified).max(0) / 86_400
    }
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Project {
    pub path: Option<PathBuf>,
    pub name: Option<String>,
    pub presence: Option<Presence>,
    pub count: u64,
    pub bytes: u64,
    pub safe: u64,
    pub history: u64,
    pub busy: u64,
    pub modified: i64,
    pub agents: Vec<String>,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Scan {
    pub at: i64,
    pub millis: u64,
    pub residues: Vec<Residue>,
    pub projects: Vec<Project>,
    pub agents: Vec<AgentTotal>,
    pub files: u64,
    pub bytes: u64,
    pub safe: u64,
    /// Folders that could not be read.
    pub denied: Vec<PathBuf>,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct AgentTotal {
    pub agent: String,
    pub name: String,
    pub count: u64,
    pub bytes: u64,
}
pub fn now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs() as i64
}
/// One line, no control or direction characters, bounded length.
pub fn clean(text: &str, max: usize) -> String {
    let mut out = String::new();
    let mut gap = false;
    for c in text.chars() {
        if c.is_whitespace() {
            gap = !out.is_empty();
            continue;
        }
        if c.is_control()
            || matches!(c, '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2060}'..='\u{2069}' | '\u{feff}')
        {
            continue;
        }
        if gap {
            out.push(' ');
            gap = false;
        }
        out.push(c);
        if out.chars().count() >= max {
            out.push('…');
            break;
        }
    }
    out
}
