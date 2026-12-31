//! The terminal interface. `agentsweep mcp` serves the same engine to agents.
mod mcp;

use anyhow::{Result, ensure};
use clap::{ArgAction, Args, Parser, Subcommand, ValueEnum, error::ErrorKind};
use engine::{
    Fault, Filter, Held, Kind, Lang, Level, Outcome, Places, Residue, Scan, Vault, agents, fault,
    scan,
};
use serde_json::json;
use std::{
    io::{self, BufWriter, IsTerminal, Write},
    path::PathBuf,
    process::ExitCode,
    sync::atomic::AtomicBool,
};

#[derive(Parser)]
#[command(name = "agentsweep", version, disable_help_subcommand = true)]
struct Cli {
    /// Interface language: pt or en
    #[arg(long, global = true, value_name = "pt|en")]
    lang: Option<String>,
    /// Print JSON
    #[arg(long, global = true)]
    json: bool,
    #[command(subcommand)]
    command: Option<Cmd>,
}
#[derive(Subcommand)]
enum Cmd {
    /// List what agents left behind, by project and task
    Scan {
        #[command(flatten)]
        filter: Pick,
        #[command(flatten)]
        wide: Wide,
        /// Show every item
        #[arg(long)]
        all: bool,
    },
    /// Explain one item: what it is, where it is and what cleaning it means
    Show {
        id: String,
        #[command(flatten)]
        wide: Wide,
    },
    /// Move items to quarantine
    Clean {
        /// IDs from `scan`
        ids: Vec<String>,
        #[command(flatten)]
        filter: Pick,
        #[command(flatten)]
        wide: Wide,
        /// Do not ask
        #[arg(long, short)]
        yes: bool,
    },
    /// List what is in quarantine
    Quarantine,
    /// Put items back where they were
    Restore {
        ids: Vec<String>,
        #[arg(long)]
        all: bool,
    },
    /// Delete quarantined items for good
    Purge {
        ids: Vec<String>,
        #[arg(long)]
        all: bool,
        /// Only items held for at least this many days
        #[arg(long, value_name = "DAYS")]
        held_for: Option<i64>,
        /// Do not ask
        #[arg(long, short)]
        yes: bool,
    },
    /// List supported agents and which ones were found
    Agents,
    /// Serve AgentSweep to coding agents over MCP
    Mcp {
        /// Print how to connect an agent, then exit
        #[arg(long, value_name = "CLIENT", num_args = 0..=1, default_missing_value = "all")]
        setup: Option<String>,
        /// Leave out the titles of conversations
        #[arg(long)]
        no_titles: bool,
    },
}
#[derive(Args, Default)]
struct Pick {
    /// Project name or path
    #[arg(long, short)]
    project: Option<String>,
    /// Agent, such as claude-code or codex
    #[arg(long, short)]
    agent: Option<String>,
    /// Type, such as conversation, cache, log or worktree
    #[arg(long, short)]
    kind: Option<String>,
    /// Only what can be cleaned without losing anything
    #[arg(long, conflicts_with = "level")]
    safe: bool,
    #[arg(long)]
    level: Option<LevelArg>,
    /// Only what has not changed for this many days
    #[arg(long, value_name = "DAYS")]
    older_than: Option<i64>,
    /// Only what belonged to projects that no longer exist
    #[arg(long)]
    deleted_projects: bool,
}
#[derive(Clone, Copy, ValueEnum)]
enum LevelArg {
    Safe,
    History,
    Work,
}
#[derive(Args, Default)]
struct Wide {
    /// Also search these folders for projects and other profiles
    #[arg(long, value_name = "FOLDER", action = ArgAction::Append)]
    search: Vec<PathBuf>,
    /// Also search every local drive
    #[arg(long)]
    everywhere: bool,
}
impl Wide {
    fn options(&self) -> Result<scan::Options> {
        let mut search = if self.everywhere {
            scan::drives()
        } else {
            vec![]
        };
        for p in &self.search {
            search.push(std::path::absolute(p)?);
            ensure!(p.is_dir(), Fault("missing"));
        }
        Ok(scan::Options { search })
    }
}
impl Pick {
    fn filter(&self) -> Result<Filter> {
        let agent = self.agent.as_ref().map(|a| a.to_lowercase());
        ensure!(
            agent
                .as_ref()
                .is_none_or(|a| agents::AGENTS.iter().any(|x| x.0 == a)),
            Fault("arguments")
        );
        let kind = match &self.kind {
            Some(k) => Some(Kind::parse(k).ok_or(Fault("arguments"))?),
            None => None,
        };
        let level = self
            .safe
            .then_some(Level::Safe)
            .or(self.level.map(|l| match l {
                LevelArg::Safe => Level::Safe,
                LevelArg::History => Level::History,
                LevelArg::Work => Level::Work,
            }));
        Ok(Filter {
            project: self.project.clone(),
            agent,
            kind,
            level,
            older_than_days: self.older_than,
            deleted_projects: self.deleted_projects,
        })
    }
    fn any(&self) -> bool {
        self.project.is_some()
            || self.agent.is_some()
            || self.kind.is_some()
            || self.safe
            || self.level.is_some()
            || self.older_than.is_some()
            || self.deleted_projects
    }
}
struct App {
    lang: Lang,
    json: bool,
    places: Places,
}
fn out() -> BufWriter<io::StdoutLock<'static>> {
    BufWriter::new(io::stdout().lock())
}
/// The home folder as `~`.
pub fn short(places: &Places, p: &std::path::Path) -> String {
    let s = match p.strip_prefix(&places.home) {
        Ok(rest) if !rest.as_os_str().is_empty() => {
            format!("~{}{}", std::path::MAIN_SEPARATOR, rest.display())
        }
        _ => p.display().to_string(),
    };
    engine::model::clean(&s, 600)
}
impl App {
    fn t(&self, k: &str) -> &'static str {
        self.lang.t(k)
    }
    fn fill(&self, key: &str, n: usize, bytes: u64) -> String {
        self.t(key)
            .replace("{n}", &self.lang.count(n as u64))
            .replace("{size}", &self.lang.size(bytes))
    }
    fn scan(&self, wide: &Wide) -> Result<Scan> {
        scan::run(
            &self.places,
            &wide.options()?,
            &AtomicBool::new(false),
            &Default::default(),
        )
    }
    fn line(&self, r: &Residue, now: i64) -> String {
        let l = self.lang;
        let mut name = l.kind(r.kind).to_string();
        if let Some(t) = &r.task {
            name = format!("{name}: {t}")
        }
        let mut s = format!(
            "  {}  {:>8}  {:<13}  {:<14}  {}",
            r.id,
            l.size(r.bytes),
            l.age(r.age_days(now)),
            agents::label(&r.agent),
            name
        );
        if let Some(b) = r.busy {
            s += &format!("  [{}]", l.busy(b))
        }
        s
    }
    fn report(&self, scan: &Scan, all: bool) -> Result<()> {
        let mut w = out();
        if self.json {
            serde_json::to_writer_pretty(&mut w, scan)?;
            return Ok(writeln!(w)?);
        }
        if scan.residues.is_empty() {
            return Ok(writeln!(w, "{}", self.t("cli.empty"))?);
        }
        let time = if scan.millis < 1000 {
            format!("{} ms", scan.millis)
        } else {
            let s = format!("{:.1} s", scan.millis as f64 / 1000.);
            if self.lang == Lang::Pt {
                s.replace('.', ",")
            } else {
                s
            }
        };
        writeln!(
            w,
            "{}",
            self.t("cli.total")
                .replace("{size}", &self.lang.size(scan.bytes))
                .replace("{files}", &self.lang.count(scan.files))
                .replace("{time}", &time)
        )?;
        writeln!(w, "{}", self.fill("cli.safe", 0, scan.safe))?;
        const PROJECTS: usize = 12;
        const ITEMS: usize = 6;
        let (mut hidden, mut hidden_bytes) = (0, 0);
        for (i, p) in scan.projects.iter().enumerate() {
            let mine = scan.residues.iter().filter(|r| r.project == p.path);
            if !all && i >= PROJECTS {
                hidden += p.count as usize;
                hidden_bytes += p.bytes;
                continue;
            }
            let title = match &p.path {
                Some(path) => short(&self.places, path),
                None => self.t("cli.no_project").into(),
            };
            writeln!(w, "\n{title}  {}", self.lang.size(p.bytes))?;
            if let Some(note) = p.presence.and_then(|p| self.lang.presence(p)) {
                writeln!(w, "  {note}")?;
            }
            for (j, r) in mine.enumerate() {
                if !all && j >= ITEMS {
                    hidden += 1;
                    hidden_bytes += r.bytes;
                } else {
                    writeln!(w, "{}", self.line(r, scan.at))?;
                }
            }
        }
        writeln!(w)?;
        if hidden > 0 {
            writeln!(w, "{}", self.fill("cli.more", hidden, hidden_bytes))?;
        }
        if !scan.denied.is_empty() {
            writeln!(w, "{}", self.fill("cli.denied", scan.denied.len(), 0))?;
        }
        if scan.safe > 0 {
            writeln!(w, "{}", self.t("cli.next"))?;
        }
        Ok(())
    }
    fn show(&self, scan: &Scan, id: &str) -> Result<()> {
        let r = scan
            .residues
            .iter()
            .find(|r| r.id == id)
            .ok_or(Fault("missing"))?;
        let mut w = out();
        if self.json {
            serde_json::to_writer_pretty(&mut w, r)?;
            return Ok(writeln!(w)?);
        }
        let l = self.lang;
        writeln!(w, "{}", self.line(r, scan.at).trim_start())?;
        writeln!(w, "{}", l.level(r.level))?;
        if let Some(p) = &r.project {
            let note = r.presence.and_then(|p| l.presence(p));
            let note = note.map(|n| format!("  ({n})")).unwrap_or_default();
            writeln!(w, "{}{note}", short(&self.places, p))?;
        }
        writeln!(w, "{}\n", l.about(r.kind, r.orphan))?;
        for p in &r.parts {
            writeln!(
                w,
                "  {:>8}  {}",
                l.size(p.bytes),
                short(&self.places, &p.path)
            )?;
        }
        Ok(())
    }
    fn ask(&self, yes: bool) -> Result<bool> {
        if yes {
            return Ok(true);
        }
        if !io::stdin().is_terminal() {
            eprintln!("{}", self.t("cli.need_yes"));
            return Ok(false);
        }
        print!("{}", self.t("cli.confirm"));
        io::stdout().flush()?;
        let mut s = String::new();
        io::stdin().read_line(&mut s)?;
        Ok(matches!(
            s.trim().to_lowercase().as_str(),
            "s" | "sim" | "y" | "yes"
        ))
    }
    fn clean(&self, ids: &[String], pick: &Pick, wide: &Wide, yes: bool) -> Result<u8> {
        if ids.is_empty() && !pick.any() {
            eprintln!("{}", self.t("cli.choose"));
            return Ok(2);
        }
        let filter = pick.filter()?;
        let scan = self.scan(wide)?;
        for id in ids {
            ensure!(scan.residues.iter().any(|r| r.id == *id), Fault("missing"));
        }
        let (idle, busy): (Vec<_>, Vec<_>) = scan
            .residues
            .into_iter()
            .filter(|r| (ids.is_empty() || ids.contains(&r.id)) && filter.accepts(r, scan.at))
            // Code leaves only when it was asked for by name or by type.
            .filter(|r| {
                r.level != Level::Work
                    || !ids.is_empty()
                    || filter.level == Some(Level::Work)
                    || filter.kind == Some(Kind::Worktree)
            })
            .partition(|r| r.busy.is_none());
        ensure!(!idle.is_empty() || !busy.is_empty(), Fault("nothing"));
        if !self.json || !yes {
            let mut w = BufWriter::new(io::stderr().lock());
            for r in &idle {
                writeln!(w, "{}", self.line(r, scan.at))?;
            }
            let bytes = idle.iter().map(|r| r.bytes).sum();
            writeln!(w, "{}", self.fill("cli.plan", idle.len(), bytes))?;
            if !busy.is_empty() {
                writeln!(w, "{}", self.fill("cli.skipped", busy.len(), 0))?;
            }
        }
        if idle.is_empty() {
            return Ok(5);
        }
        if !self.ask(yes)? {
            return Ok(4);
        }
        let done = engine::clean(&self.places, &idle, "person")?;
        self.outcome(&done, "cli.moved")
    }
    fn outcome(&self, done: &[Outcome], key: &str) -> Result<u8> {
        let ok: Vec<_> = done.iter().filter(|o| o.error.is_none()).collect();
        let bytes = ok.iter().map(|o| o.bytes).sum();
        if self.json {
            println!(
                "{}",
                serde_json::to_string_pretty(&json!({"items": done, "bytes": bytes}))?
            );
        } else {
            for o in done {
                if let Some(e) = &o.error {
                    eprintln!("  {}  {}", o.id, self.lang.error(e))
                }
            }
            if !ok.is_empty() {
                println!("{}", self.fill(key, ok.len(), bytes));
            }
        }
        Ok(if ok.len() == done.len() { 0 } else { 5 })
    }
    fn held(&self, list: &[Held]) -> Result<()> {
        let mut w = out();
        if self.json {
            serde_json::to_writer_pretty(&mut w, list)?;
            return Ok(writeln!(w)?);
        }
        if list.is_empty() {
            return Ok(writeln!(w, "{}", self.t("cli.quarantine_empty"))?);
        }
        let now = engine::now();
        for h in list {
            let l = self.lang;
            let r = &h.residue;
            let task = r
                .task
                .as_ref()
                .map(|t| format!(": {t}"))
                .unwrap_or_default();
            let by = if h.by == "agent" {
                format!("  ({})", self.t("cli.by_agent"))
            } else {
                String::new()
            };
            writeln!(
                w,
                "  {}  {:>8}  {:<13}  {}{task}{by}\n    {}",
                h.id,
                l.size(r.bytes),
                l.age((now - h.at) / 86_400),
                l.kind(r.kind),
                short(&self.places, r.path())
            )?;
        }
        let bytes = list.iter().map(|h| h.residue.bytes).sum();
        writeln!(
            w,
            "{}",
            self.fill("cli.quarantine_total", list.len(), bytes)
        )?;
        Ok(())
    }
    fn chosen(&self, ids: &[String], all: bool) -> Result<Vec<Held>> {
        let list = Vault::list(&self.places);
        for id in ids {
            ensure!(list.iter().any(|h| h.id == *id), Fault("missing"));
        }
        let v: Vec<_> = list
            .into_iter()
            .filter(|h| all || ids.contains(&h.id))
            .collect();
        ensure!(!v.is_empty(), Fault("nothing"));
        Ok(v)
    }
    fn settle(
        &self,
        list: Vec<Held>,
        act: impl Fn(&Vault, &str) -> Result<Held>,
    ) -> Result<Vec<Outcome>> {
        let vault = Vault::open(&self.places)?;
        Ok(list
            .into_iter()
            .map(|h| Outcome {
                bytes: h.residue.bytes,
                error: act(&vault, &h.id).err().map(|e| fault(&e).into()),
                id: h.id,
            })
            .collect())
    }
    fn run(&self, cmd: Cmd) -> Result<u8> {
        match cmd {
            Cmd::Scan { filter, wide, all } => {
                let pick = filter.filter()?;
                let full = self.scan(&wide)?;
                let mut s = full;
                if filter.any() {
                    let (at, millis, denied) = (s.at, s.millis, std::mem::take(&mut s.denied));
                    s = scan::summary(
                        s.residues
                            .into_iter()
                            .filter(|r| pick.accepts(r, at))
                            .collect(),
                    );
                    (s.at, s.millis, s.denied) = (at, millis, denied);
                }
                self.report(&s, all)?;
            }
            Cmd::Show { id, wide } => self.show(&self.scan(&wide)?, &id)?,
            Cmd::Clean {
                ids,
                filter,
                wide,
                yes,
            } => return self.clean(&ids, &filter, &wide, yes),
            Cmd::Quarantine => self.held(&Vault::list(&self.places))?,
            Cmd::Restore { ids, all } => {
                let list = self.chosen(&ids, all)?;
                let done = self.settle(list.clone(), |v, id| v.restore(id))?;
                if self.json {
                    return self.outcome(&done, "cli.restored");
                }
                let mut code = 0;
                for (h, o) in list.iter().zip(&done) {
                    let at = short(&self.places, h.residue.path());
                    match &o.error {
                        None => println!("{}", self.t("cli.restored").replace("{name}", &at)),
                        Some(e) => {
                            eprintln!("  {at}  {}", self.lang.error(e));
                            code = 5
                        }
                    }
                }
                return Ok(code);
            }
            Cmd::Purge {
                ids,
                all,
                held_for,
                yes,
            } => {
                let mut list = self.chosen(&ids, all || held_for.is_some())?;
                if let Some(days) = held_for {
                    let now = engine::now();
                    list.retain(|h| (now - h.at) / 86_400 >= days);
                    ensure!(!list.is_empty(), Fault("nothing"));
                }
                let bytes = list.iter().map(|h| h.residue.bytes).sum();
                if !self.json {
                    self.held(&list)?;
                    println!("{}", self.fill("cli.purge_plan", list.len(), bytes));
                }
                if !self.ask(yes)? {
                    return Ok(4);
                }
                let done = self.settle(list, |v, id| v.purge(id))?;
                return self.outcome(&done, "cli.purged");
            }
            Cmd::Agents => {
                let scan = self.scan(&Wide::default())?;
                let row = |id: &str| scan.agents.iter().find(|a| a.agent == id);
                if self.json {
                    let list: Vec<_> = agents::AGENTS
                        .iter()
                        .map(|(id, name)| json!({"agent": id, "name": name, "bytes": row(id).map(|a| a.bytes)}))
                        .collect();
                    println!("{}", serde_json::to_string_pretty(&list)?);
                    return Ok(0);
                }
                for (id, name) in agents::AGENTS {
                    let note = row(id)
                        .map(|a| format!("{} {}", self.lang.size(a.bytes), self.t("cli.found")))
                        .unwrap_or_default();
                    println!("  {id:<15} {name:<16} {note}");
                }
            }
            Cmd::Mcp {
                setup: Some(client),
                ..
            } => mcp::setup(&client)?,
            Cmd::Mcp { no_titles, .. } => mcp::serve(&self.places, !no_titles)?,
        }
        Ok(0)
    }
}
fn exit(code: &str) -> u8 {
    match code {
        "arguments" | "missing" | "nothing" => 2,
        "busy" | "busy_file" | "changed" | "collision" | "uncommitted" | "git" => 5,
        _ => 6,
    }
}
fn main() -> ExitCode {
    let given = std::env::args()
        .skip_while(|a| !a.starts_with("--lang"))
        .take(2)
        .collect::<Vec<_>>();
    let early = given.first().and_then(|a| match a.split_once('=') {
        Some((_, v)) => Lang::parse(v),
        None => given.get(1).and_then(|v| Lang::parse(v)),
    });
    let detected = early.unwrap_or_else(Lang::detect);
    let cli = match Cli::try_parse() {
        Ok(c) => c,
        Err(e) if matches!(e.kind(), ErrorKind::DisplayHelp | ErrorKind::DisplayVersion) => {
            let _ = e.print();
            return ExitCode::SUCCESS;
        }
        Err(e) => {
            let _ = e.print();
            return ExitCode::from(2);
        }
    };
    let lang = match &cli.lang {
        Some(l) => match Lang::parse(l) {
            Some(l) => l,
            None => {
                eprintln!("{}: --lang {l}", detected.t("cli.arguments"));
                return ExitCode::from(2);
            }
        },
        None => detected,
    };
    let json = cli.json;
    let command = cli.command.unwrap_or(Cmd::Scan {
        filter: Pick::default(),
        wide: Wide::default(),
        all: false,
    });
    let result = engine::places().and_then(|places| App { lang, json, places }.run(command));
    match result {
        Ok(code) => ExitCode::from(code),
        // A closed pipe, as in `agentsweep | head`.
        Err(e)
            if e.downcast_ref::<io::Error>()
                .is_some_and(|e| e.kind() == io::ErrorKind::BrokenPipe) =>
        {
            ExitCode::SUCCESS
        }
        Err(e) => {
            let code = fault(&e);
            let text = if code == "arguments" {
                lang.t("cli.arguments")
            } else {
                lang.error(code)
            };
            if json {
                eprintln!("{}", json!({"error": code, "message": text}));
            } else {
                eprintln!("{text}");
            }
            ExitCode::from(exit(code))
        }
    }
}
