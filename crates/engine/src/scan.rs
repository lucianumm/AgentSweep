//! Goes straight to the folders agents use, in parallel. Files are measured from
//! directory entries, never opened, except for the title of a conversation.
use crate::{
    agents::{self, Draft, Hint},
    live::Live,
    meta::Meta,
    model::*,
    places::{Places, children, is_dir, name, ordinary, presence},
};
use anyhow::{Result, ensure};
use md5::Digest as _;
use rayon::prelude::*;
use sha2::Sha256;
use std::{
    collections::{BTreeMap, HashMap, HashSet},
    fs,
    path::{Path, PathBuf},
    sync::{
        Mutex,
        atomic::{AtomicBool, AtomicU64, Ordering::Relaxed},
    },
    time::{Instant, UNIX_EPOCH},
};

const RECENT: i64 = 3600;
const RECENT_KNOWN: i64 = 600;

#[derive(Clone, Debug, Default)]
pub struct Options {
    /// Folders to search for projects and agent folders in other places.
    pub search: Vec<PathBuf>,
}
#[derive(Default)]
pub struct Progress {
    pub files: AtomicU64,
    pub bytes: AtomicU64,
    pub folders: AtomicU64,
}
#[derive(Clone, Copy, Default)]
struct Size {
    files: u64,
    bytes: u64,
    newest: i64,
}
impl Size {
    fn join(self, o: Size) -> Size {
        Size {
            files: self.files + o.files,
            bytes: self.bytes.saturating_add(o.bytes),
            newest: self.newest.max(o.newest),
        }
    }
}
fn seconds(m: &fs::Metadata) -> i64 {
    m.modified()
        .ok()
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map_or(0, |d| d.as_secs() as i64)
}
struct Meter<'a> {
    stop: &'a AtomicBool,
    progress: &'a Progress,
    denied: Mutex<Vec<PathBuf>>,
}
impl Meter<'_> {
    fn file(&self, m: &fs::Metadata) -> Size {
        self.progress.files.fetch_add(1, Relaxed);
        self.progress.bytes.fetch_add(m.len(), Relaxed);
        Size {
            files: 1,
            bytes: m.len(),
            newest: seconds(m),
        }
    }
    fn path(&self, p: &Path) -> Size {
        match fs::symlink_metadata(p) {
            Ok(m) if m.is_dir() && ordinary(&m) => {
                let s = self.dir(p);
                if s.files == 0 {
                    Size {
                        newest: seconds(&m),
                        ..s
                    }
                } else {
                    s
                }
            }
            Ok(m) if m.is_file() => self.file(&m),
            _ => Size::default(),
        }
    }
    fn dir(&self, p: &Path) -> Size {
        if self.stop.load(Relaxed) {
            return Size::default();
        }
        let entries = match fs::read_dir(p) {
            Ok(e) => e,
            Err(_) => {
                if let Ok(mut d) = self.denied.lock() {
                    d.push(p.into())
                }
                return Size::default();
            }
        };
        self.progress.folders.fetch_add(1, Relaxed);
        let mut own = Size::default();
        let mut below = vec![];
        for e in entries.flatten() {
            // The directory entry already has this on Windows.
            match e.metadata() {
                Ok(m) if m.is_dir() && ordinary(&m) => below.push(e.path()),
                Ok(m) if m.is_file() => own = own.join(self.file(&m)),
                _ => {}
            }
        }
        own.join(
            below
                .par_iter()
                .map(|d| self.dir(d))
                .reduce(Size::default, Size::join),
        )
    }
}

/// The project a working folder belongs to: the repository, and for a temporary
/// checkout the repository it came from.
fn root_of(cwd: &Path, places: &Places) -> PathBuf {
    let text = cwd.to_string_lossy().replace('\\', "/");
    for mark in ["/.claude/worktrees/", "/.qwen/worktrees/"] {
        if let Some(at) = text.find(mark) {
            return cwd
                .to_str()
                .and_then(|s| s.get(..at))
                .map_or_else(|| cwd.into(), PathBuf::from);
        }
    }
    for a in cwd.ancestors() {
        if places.home.starts_with(a) {
            break;
        }
        let git = a.join(".git");
        if git.is_dir() {
            return a.into();
        }
        if git.is_file() {
            let main = fs::read_to_string(&git).ok().and_then(|s| {
                let admin = PathBuf::from(s.trim().strip_prefix("gitdir:")?.trim());
                let parent = admin.parent()?;
                (name(parent) == "worktrees")
                    .then(|| admin.ancestors().nth(3).map(Path::to_path_buf))?
            });
            return main.unwrap_or_else(|| a.into());
        }
    }
    cwd.into()
}
type Titles = HashMap<PathBuf, (i64, u64, Meta)>;
fn titles_file(places: &Places) -> PathBuf {
    places.own().join("titles.json")
}
fn read_titles(drafts: &mut [Draft], places: &Places) {
    let file = titles_file(places);
    let old: Titles = fs::read(&file)
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_default();
    let found: Vec<_> = drafts
        .par_iter()
        .map(|d| {
            let (p, how) = d.read.as_ref()?;
            let m = fs::metadata(p).ok()?;
            let (at, len) = (seconds(&m), m.len());
            let meta = match old.get(p) {
                Some((a, l, meta)) if (*a, *l) == (at, len) => meta.clone(),
                _ => how.run(p),
            };
            Some((p.clone(), (at, len, meta)))
        })
        .collect();
    let mut new = Titles::new();
    for (d, f) in drafts.iter_mut().zip(found) {
        let Some((p, entry)) = f else { continue };
        d.task = d.task.take().or_else(|| entry.2.title.clone());
        d.project = d.project.take().or_else(|| entry.2.cwd.clone());
        new.insert(p, entry);
    }
    if new.len() != old.len() || new.iter().any(|(k, v)| old.get(k) != Some(v)) {
        // Only a shortcut for the next scan. Losing it costs nothing.
        let _ = crate::quarantine::private(&places.own())
            .and_then(|_| crate::quarantine::write(&file, &serde_json::to_vec(&new)?));
    }
}
fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}
fn resolve_hints(drafts: &mut [Draft]) {
    let known: Vec<_> = agents::named_projects(drafts).into_iter().collect();
    let mut names: HashMap<String, PathBuf> = HashMap::new();
    for p in &known {
        let text = p.to_string_lossy();
        names.insert(agents::dashes(p), p.clone());
        names.insert(hex(&Sha256::digest(text.as_bytes())), p.clone());
        names.insert(hex(&md5::Md5::digest(text.as_bytes())), p.clone());
    }
    let mut tried: HashMap<String, Option<PathBuf>> = HashMap::new();
    for d in drafts.iter_mut().filter(|d| d.project.is_none()) {
        d.project = match &d.hint {
            Some(Hint::Hash(h)) => names.get(h).cloned(),
            Some(Hint::Dashes(s)) => names.get(s).cloned().or_else(|| {
                tried
                    .entry(s.clone())
                    .or_insert_with(|| agents::undash(s))
                    .clone()
            }),
            None => None,
        };
    }
}
fn id(d: &Draft, taken: &mut HashSet<String>) -> String {
    // The members of a loose group change. The folder that holds them does not.
    let at = if d.loose {
        d.paths[0].parent().unwrap_or(&d.paths[0])
    } else {
        &d.paths[0]
    };
    for n in 0u32.. {
        let text = format!(
            "{}\0{}\0{}\0{n}\0{}",
            d.agent,
            d.kind.slug(),
            d.orphan,
            at.display()
        );
        let id = hex(&Sha256::digest(text.as_bytes())[..5]);
        if taken.insert(id.clone()) {
            return id;
        }
    }
    unreachable!()
}
pub fn run(
    places: &Places,
    opts: &Options,
    stop: &AtomicBool,
    progress: &Progress,
) -> Result<Scan> {
    let start = Instant::now();
    let now = now();
    let live = Live::detect(places);
    let mut drafts = agents::profile(places, &live);
    let mut projects: HashSet<PathBuf> = HashSet::new();
    if !opts.search.is_empty() {
        let (found, more) = search(&opts.search, places, &live, stop, progress);
        projects.extend(found);
        drafts.extend(more);
    }
    read_titles(&mut drafts, places);
    resolve_hints(&mut drafts);
    let mut roots: HashMap<PathBuf, PathBuf> = HashMap::new();
    let checkouts: Vec<(PathBuf, PathBuf)> = drafts
        .iter()
        .filter(|d| d.kind == Kind::Worktree)
        .filter_map(|d| Some((d.paths[0].clone(), d.project.clone()?)))
        .collect();
    for d in &mut drafts {
        if let Some(p) = d.project.take() {
            let root = roots.entry(p.clone()).or_insert_with(|| {
                checkouts
                    .iter()
                    .find(|c| p.starts_with(&c.0))
                    .map_or_else(|| root_of(&p, places), |c| c.1.clone())
            });
            d.project = Some(root.clone());
        }
    }
    projects.extend(agents::named_projects(&drafts));
    ensure!(!stop.load(Relaxed), crate::Fault("cancelled"));
    let there: HashMap<PathBuf, Presence> = projects
        .into_par_iter()
        .map(|p| {
            let state = presence(&p);
            (p, state)
        })
        .collect();
    drafts.extend(
        there
            .par_iter()
            .filter(|(_, s)| **s == Presence::Present)
            .flat_map_iter(|(p, _)| agents::project(p))
            .collect::<Vec<_>>(),
    );
    let mut seen = HashSet::new();
    let own = places.own();
    for d in &mut drafts {
        d.paths
            .retain(|p| !own.starts_with(p) && !p.starts_with(&own) && seen.insert(p.clone()));
    }
    drafts.retain(|d| !d.paths.is_empty());
    let meter = Meter {
        stop,
        progress,
        denied: Mutex::default(),
    };
    let sized: Vec<Vec<Size>> = drafts
        .par_iter()
        .map(|d| d.paths.par_iter().map(|p| meter.path(p)).collect())
        .collect();
    ensure!(!stop.load(Relaxed), crate::Fault("cancelled"));

    let mut taken = HashSet::new();
    let mut residues = vec![];
    for (d, sizes) in drafts.into_iter().zip(sized) {
        let window = if live.precise && d.level == Level::Safe {
            RECENT_KNOWN
        } else {
            RECENT
        };
        let state = |p: &Path, s: &Size| {
            if live.is_open(p) {
                Some(Busy::Open)
            } else if now - s.newest < window {
                Some(Busy::Recent)
            } else {
                None
            }
        };
        let id = id(&d, &mut taken);
        let mut parts: Vec<_> = d.paths.into_iter().zip(sizes).collect();
        let mut busy = None;
        if d.session.as_ref().is_some_and(|s| live.has_session(s)) {
            busy = Some(Busy::Live)
        } else if d.loose {
            let idle: Vec<_> = parts
                .iter()
                .filter(|(p, s)| state(p, s).is_none())
                .cloned()
                .collect();
            if idle.is_empty() {
                busy = parts.iter().find_map(|(p, s)| state(p, s))
            } else {
                parts = idle
            }
        } else {
            let all: Vec<_> = parts.iter().filter_map(|(p, s)| state(p, s)).collect();
            busy = all
                .iter()
                .find(|b| **b == Busy::Open)
                .or(all.first())
                .copied();
        }
        let total = parts.iter().fold(Size::default(), |a, (_, s)| a.join(*s));
        if total.files == 0 {
            continue;
        }
        residues.push(Residue {
            id,
            agent: d.agent.into(),
            kind: d.kind,
            level: d.level,
            presence: d.project.as_ref().and_then(|p| there.get(p)).copied(),
            project: d.project,
            task: d.task,
            orphan: d.orphan,
            parts: parts
                .into_iter()
                .map(|(path, s)| Part {
                    path,
                    files: s.files,
                    bytes: s.bytes,
                })
                .collect(),
            files: total.files,
            bytes: total.bytes,
            modified: total.newest,
            busy,
        });
    }
    residues.sort_by(|a, b| b.bytes.cmp(&a.bytes).then_with(|| a.id.cmp(&b.id)));
    let mut denied = meter.denied.into_inner().unwrap_or_default();
    denied.sort();
    let mut scan = summary(residues);
    scan.at = now;
    scan.millis = start.elapsed().as_millis() as u64;
    scan.denied = denied;
    Ok(scan)
}
/// Totals for a list of residues.
pub fn summary(residues: Vec<Residue>) -> Scan {
    let mut projects: BTreeMap<Option<PathBuf>, Project> = BTreeMap::new();
    let mut by_agent: BTreeMap<String, (u64, u64)> = BTreeMap::new();
    for r in &residues {
        let p = projects
            .entry(r.project.clone())
            .or_insert_with(|| Project {
                name: r.project.as_deref().map(|p| match name(p) {
                    "" => p.display().to_string(),
                    n => clean(n, 80),
                }),
                path: r.project.clone(),
                presence: r.presence,
                count: 0,
                bytes: 0,
                safe: 0,
                history: 0,
                busy: 0,
                modified: 0,
                agents: vec![],
            });
        p.count += 1;
        p.bytes += r.bytes;
        p.modified = p.modified.max(r.modified);
        *match (r.busy, r.level) {
            (Some(_), _) => &mut p.busy,
            (_, Level::Safe) => &mut p.safe,
            _ => &mut p.history,
        } += r.bytes;
        if !p.agents.contains(&r.agent) {
            p.agents.push(r.agent.clone())
        }
        let a = by_agent.entry(r.agent.clone()).or_default();
        a.0 += 1;
        a.1 += r.bytes;
    }
    let mut projects: Vec<_> = projects.into_values().collect();
    projects.sort_by(|a, b| b.bytes.cmp(&a.bytes).then_with(|| a.path.cmp(&b.path)));
    let mut agents: Vec<_> = by_agent
        .into_iter()
        .map(|(agent, (count, bytes))| AgentTotal {
            name: agents::label(&agent).into(),
            agent,
            count,
            bytes,
        })
        .collect();
    agents.sort_by_key(|a| std::cmp::Reverse(a.bytes));
    Scan {
        at: 0,
        millis: 0,
        files: residues.iter().map(|r| r.files).sum(),
        bytes: residues.iter().map(|r| r.bytes).sum(),
        safe: residues
            .iter()
            .filter(|r| r.suggested())
            .map(|r| r.bytes)
            .sum(),
        residues,
        projects,
        agents,
        denied: vec![],
    }
}

/// Every local drive.
pub fn drives() -> Vec<PathBuf> {
    #[cfg(windows)]
    {
        use windows_sys::Win32::Storage::FileSystem::{GetDriveTypeW, GetLogicalDrives};
        // SAFETY: both calls take plain values or a terminated drive root.
        unsafe {
            let mask = GetLogicalDrives();
            (b'A'..=b'Z')
                .filter(|d| mask & (1 << (d - b'A')) != 0)
                // DRIVE_FIXED
                .filter(|d| GetDriveTypeW([u16::from(*d), 58, 92, 0].as_ptr()) == 3)
                .map(|d| PathBuf::from(format!("{}:\\", d as char)))
                .collect()
        }
    }
    #[cfg(not(windows))]
    {
        vec!["/".into()]
    }
}
/// Mounted folders that are not local disks.
fn foreign() -> HashSet<PathBuf> {
    let local = [
        "ext2", "ext3", "ext4", "xfs", "btrfs", "zfs", "f2fs", "bcachefs", "vfat", "exfat", "ntfs",
        "ntfs3", "fuseblk", "overlay", "apfs", "hfs", "jfs", "reiserfs",
    ];
    fs::read_to_string("/proc/mounts")
        .unwrap_or_default()
        .lines()
        .filter_map(|l| {
            let mut w = l.split(' ').skip(1);
            let at = w.next()?.replace("\\040", " ");
            (!local.contains(&w.next()?)).then(|| at.into())
        })
        .collect()
}
fn skipped(n: &str) -> bool {
    matches!(
        n.to_ascii_lowercase().as_str(),
        "node_modules"
            | ".git"
            | ".cache"
            | ".cargo"
            | ".rustup"
            | ".npm"
            | ".pnpm-store"
            | ".venv"
            | "venv"
            | "__pycache__"
            | "site-packages"
            | ".ssh"
            | ".gnupg"
            | ".aws"
            | ".kube"
            | ".password-store"
            | "windows"
            | "windowsapps"
            | "program files"
            | "program files (x86)"
            | "programdata"
            | "$recycle.bin"
            | "system volume information"
            | ".trash"
            | "library"
            | "snap"
    )
}
fn search(
    starts: &[PathBuf],
    places: &Places,
    live: &Live,
    stop: &AtomicBool,
    progress: &Progress,
) -> (Vec<PathBuf>, Vec<Draft>) {
    let mounts = foreign();
    let found: Mutex<(Vec<PathBuf>, Vec<PathBuf>)> = Mutex::default();
    fn walk(
        dir: &Path,
        depth: u32,
        mounts: &HashSet<PathBuf>,
        stop: &AtomicBool,
        progress: &Progress,
        found: &Mutex<(Vec<PathBuf>, Vec<PathBuf>)>,
    ) {
        if depth > 14 || stop.load(Relaxed) {
            return;
        }
        progress.folders.fetch_add(1, Relaxed);
        let mut below = vec![];
        for e in children(dir) {
            let n = e.file_name();
            let n = n.to_string_lossy();
            if (agents::marks_project(&n) || agents::marks_agent(&n))
                && let Ok(mut f) = found.lock()
            {
                if agents::marks_project(&n) && !f.0.last().is_some_and(|p| p == dir) {
                    f.0.push(dir.into())
                }
                if agents::marks_agent(&n) {
                    f.1.push(e.path());
                    continue;
                }
            }
            if skipped(&n) || !e.file_type().is_ok_and(|t| t.is_dir()) {
                continue;
            }
            let p = e.path();
            if is_dir(&p) && !mounts.contains(&p) {
                below.push(p)
            }
        }
        below
            .par_iter()
            .for_each(|p| walk(p, depth + 1, mounts, stop, progress, found));
    }
    starts
        .par_iter()
        .for_each(|p| walk(p, 0, &mounts, stop, progress, &found));
    let (projects, homes) = found.into_inner().unwrap_or_default();
    let usual = |p: &Path| p.parent() == Some(&places.home);
    let drafts = homes
        .into_iter()
        .filter(|p| !usual(p))
        .flat_map(|p| agents::elsewhere(&p, live))
        .collect();
    (projects, drafts)
}
