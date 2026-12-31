//! A synthetic profile with the layouts each client writes.
#![allow(dead_code)]
use engine::{Places, Residue, Scan, agents, places, scan};
use std::{
    fs::{self, File},
    path::{Path, PathBuf},
    sync::atomic::AtomicBool,
    time::{Duration, SystemTime},
};

pub const ONE: &str = "11111111-1111-4111-8111-111111111111";
pub const TWO: &str = "22222222-2222-4222-8222-222222222222";
pub const GONE: &str = "99999999-9999-4999-8999-999999999999";

pub struct Home {
    pub dir: tempfile::TempDir,
    pub places: Places,
}
impl Home {
    pub fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let root = fs::canonicalize(dir.path()).unwrap();
        // `\\?\C:\…` is not what clients write.
        let text = root.to_str().unwrap().trim_start_matches("\\\\?\\");
        let places = Places::under(Path::new(text));
        Self { dir, places }
    }
    pub fn at(&self, p: &str) -> PathBuf {
        p.split('/')
            .fold(self.places.home.clone(), |a, b| a.join(b))
    }
    /// A file last changed `days` ago.
    pub fn file(&self, p: &str, data: &str, days: u64) -> PathBuf {
        let p = self.at(p);
        fs::create_dir_all(p.parent().unwrap()).unwrap();
        fs::write(&p, data).unwrap();
        age(&p, days);
        p
    }
    pub fn dir(&self, p: &str) -> PathBuf {
        let p = self.at(p);
        fs::create_dir_all(&p).unwrap();
        p
    }
    pub fn claude(&self, project: &Path, id: &str, ask: &str, days: u64) -> PathBuf {
        let line = serde_json::json!({"type": "user", "cwd": project, "sessionId": id,
            "message": {"role": "user", "content": ask}});
        let slug = agents::dashes(project);
        self.file(
            &format!(".claude/projects/{slug}/{id}.jsonl"),
            &format!("{line}\n"),
            days,
        )
    }
    pub fn scan(&self) -> Scan {
        self.search(vec![])
    }
    pub fn search(&self, search: Vec<PathBuf>) -> Scan {
        scan::run(
            &self.places,
            &scan::Options { search },
            &AtomicBool::new(false),
            &Default::default(),
        )
        .unwrap()
    }
}
pub fn age(p: &Path, days: u64) {
    let t = SystemTime::now() - Duration::from_secs(days * 86_400 + 7200);
    File::options()
        .write(true)
        .open(p)
        .unwrap()
        .set_modified(t)
        .unwrap();
}
pub fn find<'a>(s: &'a Scan, agent: &str, kind: engine::Kind) -> Vec<&'a Residue> {
    s.residues
        .iter()
        .filter(|r| r.agent == agent && r.kind == kind)
        .collect()
}
pub fn covers(s: &Scan, p: &Path) -> bool {
    s.residues
        .iter()
        .flat_map(|r| &r.parts)
        .any(|x| p.starts_with(&x.path) || x.path.starts_with(p))
}
pub fn exists(p: &Path) -> bool {
    places::presence(p) == engine::Presence::Present
}
