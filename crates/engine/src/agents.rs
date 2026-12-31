//! What each agent leaves on disk. Only the locations written here are ever
//! offered. Credentials, settings, memory, skills and plugins have no entry.
use crate::{
    live::Live,
    meta::{self, Meta},
    model::{Kind, Level},
    places::{Places, children, is_dir, name},
};
use rayon::prelude::*;
use serde_json::Value;
use std::{
    collections::{BTreeMap, HashMap, HashSet},
    fs,
    path::{Path, PathBuf},
};

pub const AGENTS: [(&str, &str); 24] = [
    ("claude-code", "Claude Code"),
    ("codex", "Codex"),
    ("gemini", "Gemini CLI"),
    ("antigravity", "Antigravity"),
    ("qwen", "Qwen Code"),
    ("opencode", "OpenCode"),
    ("copilot", "GitHub Copilot"),
    ("cursor", "Cursor"),
    ("windsurf", "Windsurf"),
    ("trae", "Trae"),
    ("kiro", "Kiro"),
    ("cline", "Cline"),
    ("roo", "Roo Code"),
    ("kilo", "Kilo Code"),
    ("continue", "Continue"),
    ("aider", "Aider"),
    ("goose", "Goose"),
    ("crush", "Crush"),
    ("amp", "Amp"),
    ("droid", "Factory Droid"),
    ("kimi", "Kimi CLI"),
    ("pi", "Pi"),
    ("zed", "Zed"),
    ("playwright-mcp", "Playwright MCP"),
];
pub fn label(id: &str) -> &str {
    AGENTS.iter().find(|a| a.0 == id).map_or(id, |a| a.1)
}

#[derive(Clone, Copy, Debug)]
pub enum Read {
    Transcript,
    Document(&'static [&'static str], &'static [&'static str]),
    Yaml(&'static [&'static str], &'static [&'static str]),
}
impl Read {
    pub fn run(self, p: &Path) -> Meta {
        match self {
            Read::Transcript => meta::transcript(p),
            Read::Document(t, f) => meta::document(p, t, f),
            Read::Yaml(t, f) => meta::yaml(p, t, f),
        }
    }
}
/// How a folder name stands for a project.
#[derive(Clone, Debug)]
pub enum Hint {
    /// Every character other than letters and digits became a dash.
    Dashes(String),
    Hash(String),
}
#[derive(Clone, Debug)]
pub struct Draft {
    pub agent: &'static str,
    pub kind: Kind,
    pub level: Level,
    pub project: Option<PathBuf>,
    pub hint: Option<Hint>,
    pub task: Option<String>,
    pub orphan: bool,
    pub paths: Vec<PathBuf>,
    pub read: Option<(PathBuf, Read)>,
    pub session: Option<String>,
    /// The parts do not depend on each other. One in use is left out alone.
    pub loose: bool,
}
impl Draft {
    pub fn new(agent: &'static str, kind: Kind, paths: Vec<PathBuf>) -> Self {
        Self {
            agent,
            kind,
            level: kind.level(),
            project: None,
            hint: None,
            task: None,
            orphan: false,
            paths,
            read: None,
            session: None,
            loose: false,
        }
    }
}
/// Collects drafts for one agent.
struct Bag {
    agent: &'static str,
    out: Vec<Draft>,
}
impl Bag {
    fn new(agent: &'static str) -> Self {
        Self { agent, out: vec![] }
    }
    fn add(&mut self, kind: Kind, paths: impl IntoIterator<Item = PathBuf>) -> Option<&mut Draft> {
        let safe = kind.level() == Level::Safe;
        let paths: Vec<_> = paths
            .into_iter()
            .filter(|p| real(p) && !(safe && holds_secrets(p)))
            .collect();
        if paths.is_empty() {
            return None;
        }
        self.out.push(Draft::new(self.agent, kind, paths));
        self.out.last_mut()
    }
    /// Independent items of one kind, shown as a single line.
    fn loose(
        &mut self,
        kind: Kind,
        paths: impl IntoIterator<Item = PathBuf>,
    ) -> Option<&mut Draft> {
        let d = self.add(kind, paths)?;
        d.loose = true;
        Some(d)
    }
    fn inside(&mut self, kind: Kind, dir: &Path) {
        self.loose(kind, files(dir));
    }
    fn talk(&mut self, paths: Vec<PathBuf>, session: &str, source: &Path, read: Read) {
        if let Some(d) = self.add(Kind::Conversation, paths) {
            d.session = (!session.is_empty()).then(|| session.into());
            d.read = Some((source.into(), read));
        }
    }
    /// Installed versions other than the newest and the ones a launcher points to.
    fn versions(&mut self, dir: &Path, launchers: &[PathBuf]) {
        let mut all: Vec<_> = files(dir)
            .into_iter()
            .filter(|p| name(p).starts_with(|c: char| c.is_ascii_digit()))
            .collect();
        all.sort_by_key(|p| version(name(p)));
        all.pop();
        let used: Vec<_> = launchers
            .iter()
            .chain([&dir.join("current")])
            .filter_map(|l| fs::canonicalize(l).ok())
            .collect();
        all.retain(|p| fs::canonicalize(p).is_ok_and(|p| !used.iter().any(|u| u.starts_with(&p))));
        self.loose(Kind::OldVersion, all);
    }
    /// A checkout made by `git worktree`, with its branch and main repository.
    fn worktree(&mut self, dir: PathBuf) {
        let link = fs::read_to_string(dir.join(".git")).unwrap_or_default();
        let Some(admin) = link.trim().strip_prefix("gitdir:").map(str::trim) else {
            return;
        };
        let admin = dir.join(admin);
        let main = admin
            .ancestors()
            .nth(3)
            .filter(|_| admin.parent().is_some_and(|p| name(p) == "worktrees"))
            .map(Path::to_path_buf);
        let branch = fs::read_to_string(admin.join("HEAD"))
            .ok()
            .and_then(|h| h.trim().strip_prefix("ref: refs/heads/").map(String::from));
        let fallback = name(&dir).to_string();
        if let Some(d) = self.add(Kind::Worktree, [dir]) {
            d.project = main;
            d.task = meta::title(&branch.unwrap_or(fallback));
        }
    }
    fn worktrees(&mut self, dir: &Path) {
        for a in files(dir) {
            if a.join(".git").is_file() {
                self.worktree(a);
                continue;
            }
            for b in files(&a) {
                if b.join(".git").is_file() {
                    self.worktree(b)
                }
            }
        }
    }
}
/// A last guard: a folder with sign-ins or a database is no cache, whatever its name.
fn holds_secrets(dir: &Path) -> bool {
    [
        "auth.json",
        "mcp-auth.json",
        ".credentials.json",
        "credentials.json",
        "oauth_creds.json",
        "opencode.db",
        "settings.json",
        "config.toml",
    ]
    .iter()
    .any(|n| dir.join(n).exists())
}
fn real(p: &Path) -> bool {
    fs::symlink_metadata(p)
        .is_ok_and(|m| crate::places::ordinary(&m) && (m.is_dir() || m.is_file()))
}
fn files(dir: &Path) -> Vec<PathBuf> {
    let mut v: Vec<_> = children(dir).into_iter().map(|e| e.path()).collect();
    v.sort();
    v
}
fn version(s: &str) -> Vec<u64> {
    s.split(|c: char| !c.is_ascii_digit())
        .filter_map(|n| n.parse().ok())
        .collect()
}
fn ext(p: &Path) -> &str {
    p.extension().and_then(|e| e.to_str()).unwrap_or_default()
}
fn stem(p: &Path) -> &str {
    p.file_stem().and_then(|e| e.to_str()).unwrap_or_default()
}
/// The UUID that starts or ends a file name.
fn uuid(s: &str) -> Option<&str> {
    let ok = |t: &str| {
        t.len() == 36
            && t.bytes().enumerate().all(|(i, b)| match i {
                8 | 13 | 18 | 23 => b == b'-',
                _ => b.is_ascii_hexdigit(),
            })
    };
    let head = s.get(..36).filter(|t| ok(t));
    head.or_else(|| s.get(s.len().checked_sub(36)?..).filter(|t| ok(t)))
}

/// Every known location in the profile.
pub fn profile(p: &Places, live: &Live) -> Vec<Draft> {
    type Job<'a> = Box<dyn Fn() -> Vec<Draft> + Send + Sync + 'a>;
    let mut jobs: Vec<Job> = vec![
        Box::new(|| claude(&p.moved("CLAUDE_CONFIG_DIR", ".claude"), Some(p), live)),
        Box::new(|| codex(&p.moved("CODEX_HOME", ".codex"))),
        Box::new(|| gemini(&p.home.join(".gemini"))),
        Box::new(|| qwen(&p.home.join(".qwen"))),
        Box::new(|| opencode(p)),
        Box::new(|| copilot(&p.moved("COPILOT_HOME", ".copilot"))),
        Box::new(|| cursor(p)),
        Box::new(|| others(p)),
        Box::new(|| cline(&p.home.join(".cline").join("data"), "cline")),
    ];
    for (folder, agent) in [
        ("Code", None),
        ("Code - Insiders", None),
        ("VSCodium", None),
        ("Cursor", Some("cursor")),
        ("Windsurf", Some("windsurf")),
        ("Trae", Some("trae")),
        ("Kiro", Some("kiro")),
        ("Antigravity", Some("antigravity")),
        ("Claude", Some("claude-code")),
    ] {
        jobs.push(Box::new(move || editor(&p.config.join(folder), agent)));
    }
    for server in [".vscode-server", ".cursor-server", ".windsurf-server"] {
        jobs.push(Box::new(move || {
            editor_user(&p.home.join(server).join("data").join("User"), None)
        }));
    }
    jobs.par_iter().flat_map_iter(|j| j()).collect()
}
/// An agent folder found somewhere else, such as a second profile.
pub fn elsewhere(dir: &Path, live: &Live) -> Vec<Draft> {
    match name(dir) {
        ".claude" if is_dir(&dir.join("projects")) => claude(dir, None, live),
        ".codex" if is_dir(&dir.join("sessions")) => codex(dir),
        ".gemini" if is_dir(&dir.join("tmp")) => gemini(dir),
        ".qwen" if is_dir(&dir.join("projects")) => qwen(dir),
        ".copilot" if is_dir(&dir.join("session-state")) => copilot(dir),
        _ => vec![],
    }
}
/// What agents leave inside a project folder.
pub fn project(dir: &Path) -> Vec<Draft> {
    let mut claude = Bag::new("claude-code");
    claude.worktrees(&dir.join(".claude").join("worktrees"));
    let mut qwen = Bag::new("qwen");
    qwen.worktrees(&dir.join(".qwen").join("worktrees"));
    let mut aider = Bag::new("aider");
    for v in 1..=9 {
        aider.add(Kind::Cache, [dir.join(format!(".aider.tags.cache.v{v}"))]);
    }
    aider.add(
        Kind::Conversation,
        [
            ".aider.chat.history.md",
            ".aider.input.history",
            ".aider.llm.history",
        ]
        .map(|n| dir.join(n)),
    );
    let mut crush = Bag::new("crush");
    let own = dir.join(".crush");
    crush.add(Kind::Log, [own.join("logs")]);
    crush.add(
        Kind::Conversation,
        ["crush.db", "crush.db-wal", "crush.db-shm"].map(|n| own.join(n)),
    );
    let mut out: Vec<_> = [claude, qwen, aider, crush]
        .into_iter()
        .flat_map(|b| b.out)
        .collect();
    for d in &mut out {
        d.project.get_or_insert_with(|| dir.into());
    }
    out
}
pub fn dashes(p: &Path) -> String {
    p.to_string_lossy()
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .collect()
}
/// Finds the folder behind a dashed name by walking only the folders that fit.
pub fn undash(slug: &str) -> Option<PathBuf> {
    fn walk(at: &Path, rest: &str, budget: &mut u32) -> Option<PathBuf> {
        if rest.is_empty() {
            return Some(at.into());
        }
        *budget = budget.checked_sub(1)?;
        let mut fits: Vec<(usize, PathBuf)> = children(at)
            .into_iter()
            .filter_map(|e| {
                let n = dashes(Path::new(&e.file_name()));
                let tail = rest.strip_prefix(&n)?;
                let whole = tail.is_empty() || tail.starts_with('-');
                (whole && is_dir(&e.path())).then(|| (n.len(), e.path()))
            })
            .collect();
        fits.sort_by_key(|f| std::cmp::Reverse(f.0));
        fits.into_iter().find_map(|(n, p)| {
            walk(
                &p,
                rest[n..].strip_prefix('-').unwrap_or(&rest[n..]),
                budget,
            )
        })
    }
    let b = slug.as_bytes();
    let (root, rest) = if cfg!(windows) {
        if b.len() < 3 || &b[1..3] != b"--" {
            return None;
        }
        (
            format!("{}:\\", b[0].to_ascii_uppercase() as char),
            &slug[3..],
        )
    } else {
        ("/".into(), slug.strip_prefix('-').unwrap_or(slug))
    };
    (!rest.is_empty())
        .then(|| walk(Path::new(&root), rest, &mut 400))
        .flatten()
}

fn claude(base: &Path, own: Option<&Places>, live: &Live) -> Vec<Draft> {
    let mut b = Bag::new("claude-code");
    // Files that carry the ID of the conversation they belong to.
    let mut side: BTreeMap<String, Vec<(Kind, PathBuf)>> = BTreeMap::new();
    let mut named = vec![];
    for (folder, kind) in [
        ("file-history", Kind::Checkpoint),
        ("session-env", Kind::Temporary),
        ("debug", Kind::Log),
        ("tasks", Kind::Plan),
        ("todos", Kind::Plan),
        ("uploads", Kind::Attachment),
        ("image-cache", Kind::Attachment),
        ("dev-mods", Kind::Temporary),
    ] {
        for p in files(&base.join(folder)) {
            match uuid(name(&p)).or_else(|| uuid(stem(&p))) {
                Some(id) => side.entry(id.into()).or_default().push((kind, p)),
                None if kind == Kind::Plan => named.push(p),
                None => {}
            }
        }
    }
    let mut talks: BTreeMap<String, (String, Vec<PathBuf>)> = BTreeMap::new();
    let mut agents = vec![];
    let mut set_aside = vec![];
    for dir in files(&base.join("projects")) {
        let slug = name(&dir).to_string();
        for p in files(&dir) {
            let n = name(&p).to_string();
            if n.contains(".orphaned-") || n.contains(".superseded-") {
                set_aside.push(p);
            } else if ext(&p) == "jsonl" && uuid(stem(&p)).is_some() && n.len() == 42 {
                talks
                    .entry(stem(&p).into())
                    .or_insert((slug.clone(), vec![]))
                    .1
                    .insert(0, p);
            } else if n.len() == 36 && uuid(&n).is_some() {
                side.entry(n).or_default().push((Kind::Attachment, p));
            } else if n.starts_with("agent-") && ext(&p) == "jsonl" {
                agents.push(p);
            }
        }
    }
    let owners: Vec<_> = agents
        .par_iter()
        .map(|p| meta::document(p, &["sessionId"], &[]).title)
        .collect();
    let mut lost: BTreeMap<Kind, Vec<PathBuf>> = BTreeMap::new();
    for (p, id) in agents.into_iter().zip(owners) {
        match id.and_then(|id| talks.get_mut(&id)) {
            Some(t) => t.1.push(p),
            None => lost.entry(Kind::Conversation).or_default().push(p),
        }
    }
    if let Some(places) = own {
        for root in claude_temp(places) {
            for slug in files(&root) {
                for p in files(&slug) {
                    if let Some(id) = uuid(name(&p)) {
                        side.entry(id.into())
                            .or_default()
                            .push((Kind::Temporary, p))
                    }
                }
            }
        }
    }
    for (id, (slug, mut paths)) in talks {
        let main = paths[0].clone();
        paths.extend(
            side.remove(&id)
                .unwrap_or_default()
                .into_iter()
                .map(|s| s.1),
        );
        b.talk(paths, &id, &main, Read::Transcript);
        if let Some(d) = b.out.last_mut() {
            d.hint = Some(Hint::Dashes(slug));
        }
    }
    for (id, parts) in side {
        if live.has_session(&id) {
            continue;
        }
        for (k, p) in parts {
            lost.entry(k).or_default().push(p)
        }
    }
    for (kind, paths) in lost {
        if let Some(d) = b.loose(kind, paths) {
            d.orphan = true;
            d.level = Level::Safe;
        }
    }
    b.loose(Kind::Backup, set_aside);
    b.loose(
        Kind::Plan,
        named.into_iter().chain(files(&base.join("plans"))),
    );
    b.inside(Kind::Attachment, &base.join("paste-cache"));
    b.inside(Kind::Temporary, &base.join("shell-snapshots"));
    b.loose(
        Kind::Backup,
        ["skills", "plugins"].map(|n| base.join(n).join(".trash")),
    );
    b.loose(
        Kind::Cache,
        [
            "cache",
            "statsig",
            "telemetry",
            "logs",
            "child-logs",
            "downloads",
        ]
        .map(|n| base.join(n)),
    );
    if let Some(p) = own {
        let mcp = if cfg!(windows) {
            p.cache.join("claude-cli-nodejs").join("Cache")
        } else {
            p.cache.join("claude-cli-nodejs")
        };
        for dir in files(&mcp) {
            let slug = name(&dir).to_string();
            if let Some(d) = b.add(Kind::Log, [dir]) {
                d.hint = Some(Hint::Dashes(slug));
            }
        }
        b.add(Kind::Temporary, [p.cache.join("claude").join("staging")]);
        for data in p.xdg(&p.data, ".local/share", "claude") {
            b.versions(
                &data.join("versions"),
                &[
                    p.home.join(".local/bin/claude"),
                    p.home.join(".local/bin/claude.exe"),
                ],
            );
        }
    }
    b.out
}
fn claude_temp(p: &Places) -> Vec<PathBuf> {
    #[cfg(unix)]
    // SAFETY: getuid has no preconditions and cannot fail.
    let n = format!("claude-{}", unsafe { libc::getuid() });
    #[cfg(not(unix))]
    let n = "claude".to_string();
    vec![p.temp.join(n)]
}
fn codex(base: &Path) -> Vec<Draft> {
    let mut b = Bag::new("codex");
    let mut names: HashMap<String, String> = HashMap::new();
    if let Ok(s) = fs::read_to_string(base.join("session_index.jsonl")) {
        for v in s
            .lines()
            .filter_map(|l| serde_json::from_str::<Value>(l).ok())
        {
            if let (Some(id), Some(n)) = (v["id"].as_str(), v["thread_name"].as_str()) {
                names.insert(id.into(), n.into());
            }
        }
    }
    let mut side: HashMap<String, Vec<PathBuf>> = HashMap::new();
    let mut rest = vec![];
    for folder in ["shell_snapshots", "generated_images", "attachments"] {
        for p in files(&base.join(folder)) {
            match uuid(name(&p)).or_else(|| uuid(stem(&p))) {
                Some(id) => side.entry(id.into()).or_default().push(p),
                None => rest.push(p),
            }
        }
    }
    let mut rolls = files(&base.join("archived_sessions"));
    for y in files(&base.join("sessions")) {
        for m in files(&y) {
            for d in files(&m) {
                rolls.extend(files(&d))
            }
        }
    }
    for p in rolls {
        let plain = name(&p).trim_end_matches(".zst").trim_end_matches(".jsonl");
        if !plain.starts_with("rollout-") {
            continue;
        }
        let Some(id) = uuid(plain).map(String::from) else {
            continue;
        };
        let mut paths = vec![p.clone()];
        paths.extend(side.remove(&id).unwrap_or_default());
        b.talk(paths, &id, &p, Read::Transcript);
        if let Some(d) = b.out.last_mut() {
            d.task = names.get(&id).and_then(|n| meta::title(n));
        }
    }
    if let Some(d) = b.loose(Kind::Temporary, side.into_values().flatten().chain(rest)) {
        d.orphan = true;
    }
    b.worktrees(&base.join("worktrees"));
    b.loose(
        Kind::Cache,
        ["cache", "models_cache.json", ".tmp", "tmp"].map(|n| base.join(n)),
    );
    let logs = files(base)
        .into_iter()
        .filter(|p| name(p).starts_with("logs_") && name(p).contains(".sqlite"));
    b.add(Kind::Log, [base.join("log")].into_iter().chain(logs));
    b.versions(
        &base.join("packages/standalone/releases"),
        &[base.join("packages/standalone/current")],
    );
    b.out
}
fn gemini(base: &Path) -> Vec<Draft> {
    let mut b = Bag::new("gemini");
    let mut known: HashMap<String, PathBuf> = HashMap::new();
    if let Some(v) = meta::json(&base.join("projects.json"))
        && let Some(map) = v["projects"].as_object()
    {
        for (path, id) in map {
            if let (Some(id), Some(p)) = (id.as_str(), meta::folder(path)) {
                known.insert(id.into(), p);
            }
        }
    }
    let owner = |dir: &Path| {
        let id = name(dir).to_string();
        let marked = fs::read_to_string(dir.join(".project_root"))
            .ok()
            .and_then(|s| meta::folder(&s));
        let hash = (id.len() == 64).then(|| Hint::Hash(id.clone()));
        (marked.or_else(|| known.get(&id).cloned()), hash)
    };
    for dir in files(&base.join("tmp")).into_iter().filter(|d| d.is_dir()) {
        let (project, hint) = owner(&dir);
        let start = b.out.len();
        if name(&dir) == "bin" {
            b.add(Kind::Cache, [dir]);
            continue;
        }
        for p in files(&dir.join("chats")) {
            // session-<time>-<first characters of the ID>.json
            let id = stem(&p).rsplit('-').next().unwrap_or_default().to_string();
            let read = if ext(&p) == "jsonl" {
                Read::Transcript
            } else {
                Read::Document(&["summary", "text", "content"], &[])
            };
            let mut paths = vec![p.clone()];
            if id.len() == 8 {
                paths.extend(
                    files(&dir).into_iter().filter(|x| {
                        uuid(name(x)).is_some_and(|u| u.starts_with(&id)) && x.is_dir()
                    }),
                );
            }
            b.talk(paths, "", &p, read);
        }
        b.add(Kind::Checkpoint, [dir.join("checkpoints")]);
        b.loose(
            Kind::Temporary,
            ["tool-outputs", "tool_output", "images", "otel"].map(|n| dir.join(n)),
        );
        b.add(Kind::Log, [dir.join("logs")]);
        b.add(Kind::Plan, [dir.join("plans")]);
        for d in &mut b.out[start..] {
            d.project = project.clone();
            d.hint = hint.clone();
        }
    }
    for dir in files(&base.join("history")) {
        let (project, hint) = owner(&dir);
        if let Some(d) = b.add(Kind::Checkpoint, [dir]) {
            d.project = project;
            d.hint = hint;
        }
    }
    let mut a = Bag::new("antigravity");
    for folder in ["antigravity", "antigravity-cli"] {
        let root = base.join(folder);
        let mut brains: BTreeMap<String, PathBuf> = files(&root.join("brain"))
            .into_iter()
            .filter_map(|p| Some((uuid(name(&p))?.to_string(), p)))
            .collect();
        for p in files(&root.join("conversations")) {
            let Some(id) = uuid(stem(&p)).map(String::from) else {
                continue;
            };
            let brain = brains.remove(&id);
            let task = brain.as_ref().and_then(|b| {
                ["task.md", "implementation_plan.md", "walkthrough.md"]
                    .iter()
                    .find_map(|n| meta::heading(&b.join(n)))
            });
            if let Some(d) = a.add(Kind::Conversation, [p].into_iter().chain(brain)) {
                d.session = Some(id);
                d.task = task;
            }
        }
        if let Some(d) = a.loose(Kind::Plan, brains.into_values()) {
            d.orphan = true;
        }
        a.inside(Kind::Attachment, &root.join("browser_recordings"));
    }
    b.out.append(&mut a.out);
    b.out
}
fn qwen(base: &Path) -> Vec<Draft> {
    let mut b = Bag::new("qwen");
    let mut debug: BTreeMap<String, PathBuf> = files(&base.join("debug"))
        .into_iter()
        .filter_map(|p| Some((uuid(stem(&p))?.to_string(), p)))
        .collect();
    for dir in files(&base.join("projects")) {
        for p in files(&dir.join("chats")) {
            if ext(&p) != "jsonl" {
                continue;
            }
            let id = stem(&p).to_string();
            b.talk(
                [p.clone()].into_iter().chain(debug.remove(&id)).collect(),
                &id,
                &p,
                Read::Transcript,
            );
            if let Some(d) = b.out.last_mut() {
                d.hint = Some(Hint::Dashes(name(&dir).into()));
            }
        }
    }
    if let Some(d) = b.loose(Kind::Log, debug.into_values()) {
        d.orphan = true;
    }
    for dir in files(&base.join("tmp")) {
        for (kind, folder) in [
            (Kind::Checkpoint, "checkpoints"),
            (Kind::Temporary, "tool-results"),
        ] {
            if let Some(d) = b.add(kind, [dir.join(folder)]) {
                d.hint = Some(Hint::Hash(name(&dir).into()));
            }
        }
    }
    b.out
}
fn sqlite(path: &Path) -> Option<rusqlite::Connection> {
    use rusqlite::{Connection, OpenFlags};
    if !path.is_file() {
        return None;
    }
    let mut uri = String::from(if cfg!(windows) { "file:///" } else { "file:" });
    for c in path.to_str()?.replace('\\', "/").chars() {
        match c {
            '%' => uri.push_str("%25"),
            '?' => uri.push_str("%3f"),
            '#' => uri.push_str("%23"),
            c => uri.push(c),
        }
    }
    // A closed database is read without creating any file beside it.
    let open = path.with_file_name(format!("{}-shm", name(path))).exists();
    uri.push_str(if open { "?mode=ro" } else { "?immutable=1" });
    Connection::open_with_flags(
        uri,
        OpenFlags::SQLITE_OPEN_READ_ONLY
            | OpenFlags::SQLITE_OPEN_URI
            | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )
    .ok()
}
fn opencode(p: &Places) -> Vec<Draft> {
    let mut b = Bag::new("opencode");
    for base in p.xdg(&p.data, ".local/share", "opencode") {
        let store = base.join("storage");
        let mut owner: HashMap<String, PathBuf> = HashMap::new();
        for f in files(&store.join("project")) {
            if let Some(v) = meta::json(&f)
                && let Some(w) = v["worktree"].as_str().and_then(meta::folder)
            {
                owner.insert(stem(&f).into(), w);
            }
        }
        for f in files(&base) {
            if name(&f).starts_with("opencode")
                && ext(&f) == "db"
                && let Some(db) = sqlite(&f)
                && let Ok(mut q) = db.prepare("SELECT id, worktree FROM project")
                && let Ok(rows) =
                    q.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))
            {
                for (id, w) in rows.flatten() {
                    if let Some(w) = meta::folder(&w) {
                        owner.insert(id, w);
                    }
                }
            }
        }
        let of = |id: &str| owner.get(id).filter(|p| p.parent().is_some()).cloned();
        let database = files(&base).iter().any(|f| ext(f) == "db");
        for dir in files(&store.join("session")) {
            for f in files(&dir) {
                let id = stem(&f).to_string();
                let messages = store.join("message").join(&id);
                let mut paths = vec![f.clone(), messages.clone()];
                paths.extend(
                    files(&messages)
                        .iter()
                        .map(|m| store.join("part").join(stem(m))),
                );
                if !database {
                    paths.push(store.join("session_diff").join(format!("{id}.json")));
                }
                b.talk(paths, &id, &f, Read::Document(&["title"], &["directory"]));
                if let Some(d) = b.out.last_mut() {
                    d.project = of(name(&dir));
                }
            }
        }
        for dir in files(&base.join("snapshot")) {
            let project = of(name(&dir));
            if let Some(d) = b.add(Kind::Checkpoint, [dir]) {
                d.project = project;
            }
        }
        b.worktrees(&base.join("worktree"));
        b.inside(Kind::Log, &base.join("log"));
        b.inside(Kind::Temporary, &base.join("tool-output"));
        b.add(Kind::Cache, [base.join("bin")]);
    }
    let data = p.xdg(&p.data, ".local/share", "opencode");
    for dir in p.xdg(&p.cache, ".cache", "opencode") {
        if data.contains(&dir) {
            // Windows, or variables that point data and cache to the same place.
            b.loose(
                Kind::Cache,
                ["models.json", "version", "packages", "node_modules"].map(|n| dir.join(n)),
            );
        } else {
            b.add(Kind::Cache, [dir]);
        }
    }
    b.out
}
fn copilot(base: &Path) -> Vec<Draft> {
    let mut b = Bag::new("copilot");
    for p in files(&base.join("session-state")) {
        if p.is_dir() {
            let yaml = p.join("workspace.yaml");
            let (source, read) = if yaml.is_file() {
                (yaml, Read::Yaml(&["name", "summary"], &["cwd", "git_root"]))
            } else {
                (p.join("events.jsonl"), Read::Transcript)
            };
            b.talk(vec![p.clone()], name(&p), &source, read);
        } else if ext(&p) == "jsonl" {
            b.talk(vec![p.clone()], stem(&p), &p, Read::Transcript);
        }
    }
    b.inside(Kind::Log, &base.join("logs"));
    for platform in files(&base.join("pkg")) {
        b.versions(&platform, &[]);
    }
    b.out
}
fn cursor(p: &Places) -> Vec<Draft> {
    let mut b = Bag::new("cursor");
    let base = p.home.join(".cursor");
    for dir in files(&base.join("projects")) {
        let start = b.out.len();
        for t in files(&dir.join("agent-transcripts")) {
            let inner = t.join(format!("{}.jsonl", name(&t)));
            let source = if t.is_dir() { inner } else { t.clone() };
            b.talk(vec![t.clone()], stem(&t), &source, Read::Transcript);
        }
        b.loose(
            Kind::Temporary,
            ["terminals", "agent-tools"].map(|n| dir.join(n)),
        );
        b.add(Kind::Attachment, [dir.join("assets")]);
        let slug = format!("{}{}", if cfg!(windows) { "" } else { "-" }, name(&dir));
        for d in &mut b.out[start..] {
            d.hint = Some(Hint::Dashes(slug.clone()));
        }
    }
    for dir in files(&base.join("chats")) {
        for t in files(&dir) {
            let id = name(&t).to_string();
            if let Some(d) = b.add(Kind::Conversation, [t]) {
                d.session = Some(id);
                d.hint = Some(Hint::Hash(name(&dir).into()));
            }
        }
    }
    b.worktrees(&base.join("worktrees"));
    for data in p.xdg(&p.data, ".local/share", "cursor-agent") {
        b.versions(
            &data.join("versions"),
            &["agent", "cursor-agent"].map(|n| p.home.join(".local/bin").join(n)),
        );
    }
    b.out
}
/// A desktop app built on Electron. In an ordinary editor only what its agent
/// extensions wrote is looked at.
fn editor(dir: &Path, agent: Option<&'static str>) -> Vec<Draft> {
    let mut out = editor_user(&dir.join("User"), agent);
    if let Some(agent) = agent {
        let mut b = Bag::new(agent);
        b.add(
            Kind::Cache,
            [
                "Cache",
                "CachedData",
                "Code Cache",
                "GPUCache",
                "DawnCache",
                "DawnGraphiteCache",
                "DawnWebGPUCache",
                "ShaderCache",
                "GrShaderCache",
                "CachedExtensionVSIXs",
                "component_crx_cache",
            ]
            .map(|n| dir.join(n)),
        );
        b.add(
            Kind::Log,
            [
                "logs",
                "Crashpad/completed",
                "Crashpad/pending",
                "Crashpad/reports",
            ]
            .map(|n| dir.join(n)),
        );
        out.append(&mut b.out);
    }
    out
}
fn editor_user(user: &Path, agent: Option<&'static str>) -> Vec<Draft> {
    const CHAT: Read = Read::Document(&["customTitle", "text"], &[]);
    let mut b = Bag::new(agent.unwrap_or("copilot"));
    let global = user.join("globalStorage");
    for dir in files(&user.join("workspaceStorage")) {
        let Some(v) = meta::json(&dir.join("workspace.json")) else {
            continue;
        };
        let Some(project) = ["folder", "workspace"]
            .iter()
            .find_map(|k| v[*k].as_str())
            .and_then(meta::folder)
        else {
            continue;
        };
        if crate::places::presence(&project) == crate::model::Presence::Missing {
            if let Some(d) = b.add(Kind::Workspace, [dir]) {
                d.project = Some(project);
            }
            continue;
        }
        let start = b.out.len();
        for p in files(&dir.join("chatSessions")) {
            let edits = dir.join("chatEditingSessions").join(stem(&p));
            b.talk(vec![p.clone(), edits], "", &p, CHAT);
        }
        for d in &mut b.out[start..] {
            d.project = Some(project.clone());
        }
    }
    for p in files(&global.join("emptyWindowChatSessions")) {
        b.talk(vec![p.clone()], "", &p, CHAT);
    }
    b.add(
        Kind::Cache,
        [
            "commandEmbeddings.json",
            "settingEmbeddings.json",
            "toolEmbeddingsCache.bin",
        ]
        .map(|n| global.join("github.copilot-chat").join(n)),
    );
    for (id, agent) in [
        ("saoudrizwan.claude-dev", "cline"),
        ("rooveterinaryinc.roo-cline", "roo"),
        ("kilocode.kilo-code", "kilo"),
    ] {
        b.out.append(&mut cline(&global.join(id), agent));
    }
    b.out
}
fn cline(base: &Path, agent: &'static str) -> Vec<Draft> {
    let mut b = Bag::new(agent);
    let mut index: HashMap<String, (Option<String>, Option<PathBuf>)> = HashMap::new();
    let mut learn = |v: &Value| {
        if let Some(id) = v["id"].as_str() {
            let cwd = v["cwdOnTaskInitialization"]
                .as_str()
                .or(v["workspace"].as_str());
            index.insert(
                id.into(),
                (
                    v["task"].as_str().and_then(meta::title),
                    cwd.and_then(meta::folder),
                ),
            );
        }
    };
    for f in ["state/taskHistory.json", "tasks/_index.json"] {
        if let Some(v) = meta::json(&base.join(f)) {
            let list = v.as_array().or_else(|| v["entries"].as_array());
            list.into_iter().flatten().for_each(&mut learn)
        }
    }
    for dir in files(&base.join("tasks"))
        .into_iter()
        .filter(|p| p.is_dir())
    {
        let id = name(&dir).to_string();
        let mut known = index.get(&id).cloned();
        if known.is_none()
            && let Some(v) = meta::json(&dir.join("history_item.json"))
        {
            known = Some((
                v["task"].as_str().and_then(meta::title),
                v["workspace"].as_str().and_then(meta::folder),
            ));
        }
        let source = dir.join("ui_messages.json");
        b.talk(vec![dir], &id, &source, Read::Document(&["text"], &[]));
        if let (Some(d), Some((task, cwd))) = (b.out.last_mut(), known) {
            d.task = task;
            d.project = cwd;
        }
    }
    for dir in files(&base.join("checkpoints")) {
        // The shadow repository names the folder it follows.
        let project = fs::read_to_string(dir.join(".git").join("config"))
            .unwrap_or_default()
            .lines()
            .find_map(|l| {
                l.trim()
                    .strip_prefix("worktree")?
                    .trim()
                    .strip_prefix('=')
                    .and_then(meta::folder)
            });
        if let Some(d) = b.add(Kind::Checkpoint, [dir]) {
            d.project = project;
        }
    }
    b.loose(Kind::Cache, [base.join("cache")]);
    b.out
}
/// Agents with one or two locations each.
fn others(p: &Places) -> Vec<Draft> {
    let h = |s: &str| p.home.join(s);
    let mut out = vec![];
    let mut done = |b: Bag| out.extend(b.out);

    let mut b = Bag::new("continue");
    let base = p.moved("CONTINUE_GLOBAL_DIR", ".continue");
    let mut index: HashMap<String, (Option<String>, Option<PathBuf>)> = HashMap::new();
    if let Some(Value::Array(list)) = meta::json(&base.join("sessions/sessions.json")) {
        for v in &list {
            if let Some(id) = v["sessionId"].as_str() {
                index.insert(
                    id.into(),
                    (
                        v["title"].as_str().and_then(meta::title),
                        v["workspaceDirectory"].as_str().and_then(meta::folder),
                    ),
                );
            }
        }
    }
    for f in files(&base.join("sessions")) {
        if ext(&f) != "json" || name(&f) == "sessions.json" {
            continue;
        }
        let known = index.remove(stem(&f));
        b.talk(
            vec![f.clone()],
            stem(&f),
            &f,
            Read::Document(&["title"], &["workspaceDirectory"]),
        );
        if let (Some(d), Some((task, cwd))) = (b.out.last_mut(), known) {
            d.task = task;
            d.project = cwd;
        }
    }
    b.add(
        Kind::Index,
        ["lancedb", "index.sqlite", "autocompleteCache.sqlite"].map(|n| base.join("index").join(n)),
    );
    b.add(Kind::Log, [base.join("logs")]);
    b.add(
        Kind::Cache,
        [base.join(".utils/.chromium-browser-snapshots")],
    );
    done(b);

    let mut b = Bag::new("aider");
    b.add(Kind::Cache, [h(".aider/caches")]);
    done(b);

    let mut b = Bag::new("goose");
    let (data, state) = if cfg!(windows) {
        let root = p.config.join("Block").join("goose");
        (root.join("data"), root.join("data"))
    } else {
        (p.data.join("goose"), p.state.join("goose"))
    };
    for f in files(&data.join("sessions")) {
        if ext(&f) == "jsonl" {
            b.talk(vec![f.clone()], stem(&f), &f, Read::Transcript);
        }
    }
    b.inside(Kind::Log, &state.join("logs"));
    done(b);

    let mut b = Bag::new("amp");
    for data in p.xdg(&p.data, ".local/share", "amp") {
        for f in files(&data.join("threads")) {
            if ext(&f) == "json" {
                b.talk(
                    vec![f.clone()],
                    stem(&f),
                    &f,
                    Read::Document(&["title", "text"], &["uri"]),
                );
            }
        }
    }
    for cache in p.xdg(&p.cache, ".cache", "amp") {
        b.add(Kind::Log, [cache.join("logs")]);
    }
    done(b);

    let mut b = Bag::new("droid");
    for dir in files(&h(".factory/sessions")) {
        for f in files(&dir) {
            if ext(&f) == "jsonl" {
                let extra = f.with_extension("settings.json");
                b.talk(vec![f.clone(), extra], stem(&f), &f, Read::Transcript);
                if let Some(d) = b.out.last_mut() {
                    d.hint = Some(Hint::Dashes(name(&dir).into()));
                }
            }
        }
    }
    b.add(Kind::Log, [h(".factory/logs")]);
    done(b);

    let mut b = Bag::new("kimi");
    let base = p.moved("KIMI_SHARE_DIR", ".kimi");
    for dir in files(&base.join("sessions")) {
        for s in files(&dir) {
            let state = s.join("state.json");
            b.talk(
                vec![s.clone()],
                stem(&s),
                &state,
                Read::Document(&["custom_title"], &[]),
            );
            if let Some(d) = b.out.last_mut() {
                d.hint = Some(Hint::Hash(name(&dir).into()));
            }
        }
    }
    b.add(Kind::Log, [base.join("logs")]);
    done(b);

    let mut b = Bag::new("pi");
    for dir in files(&h(".pi/agent/sessions")) {
        for f in files(&dir) {
            if ext(&f) == "jsonl" {
                b.talk(
                    vec![f.clone()],
                    uuid(stem(&f)).unwrap_or_default(),
                    &f,
                    Read::Transcript,
                );
            }
        }
    }
    done(b);

    let mut b = Bag::new("windsurf");
    let base = h(".codeium/windsurf");
    for f in files(&base.join("cascade")) {
        let id = stem(&f).to_string();
        let brain = base.join("brain").join(&id);
        let task = ["plan.md", "task.md"]
            .iter()
            .find_map(|n| meta::heading(&brain.join(n)));
        if let Some(d) = b.add(Kind::Conversation, [f, brain]) {
            d.session = Some(id);
            d.task = task;
        }
    }
    done(b);

    let mut b = Bag::new("zed");
    let data = p.data.join(if cfg!(windows) { "Zed" } else { "zed" });
    b.add(Kind::Log, ["logs", "hang_traces"].map(|n| data.join(n)));
    b.add(Kind::Cache, [data.join("node").join("cache")]);
    done(b);

    let mut b = Bag::new("crush");
    b.add(Kind::Log, [p.data.join("crush").join("logs")]);
    done(b);

    let mut b = Bag::new("playwright-mcp");
    let mut found = files(&p.cache.join("ms-playwright-mcp"));
    found.extend(
        files(&p.cache.join("ms-playwright"))
            .into_iter()
            .filter(|f| name(f).starts_with("mcp-")),
    );
    for f in found {
        let title = name(&f).to_string();
        if let Some(d) = b.add(Kind::Browser, [f]) {
            d.task = Some(title);
        }
    }
    done(b);
    out
}
/// Folder names worth stopping at in a wide search.
pub fn marks_project(entry: &str) -> bool {
    entry.starts_with(".aider.") || matches!(entry, ".crush" | ".claude" | ".qwen")
}
pub fn marks_agent(entry: &str) -> bool {
    matches!(
        entry,
        ".claude" | ".codex" | ".gemini" | ".qwen" | ".copilot"
    )
}
/// Projects named by any draft, for matching hashed folder names.
pub fn named_projects(drafts: &[Draft]) -> HashSet<PathBuf> {
    drafts.iter().filter_map(|d| d.project.clone()).collect()
}
