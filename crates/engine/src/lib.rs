//! Finds what coding agents leave behind, says what it is and which project and
//! task it came from, and moves it to a quarantine that can be undone.
pub mod agents;
pub mod connect;
pub mod live;
pub mod meta;
pub mod model;
pub mod places;
pub mod quarantine;
pub mod scan;
pub mod text;

use anyhow::{Result, ensure};
pub use model::*;
pub use places::Places;
pub use quarantine::{Held, Outcome, Vault};
use serde::{Deserialize, Serialize};
use std::{collections::HashMap, path::Path, sync::atomic::AtomicBool};
pub use text::Lang;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Fault(pub &'static str);
impl std::fmt::Display for Fault {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.0)
    }
}
impl std::error::Error for Fault {}
pub fn fault(e: &anyhow::Error) -> &'static str {
    e.downcast_ref::<Fault>().map_or("internal", |f| f.0)
}
pub fn places() -> Result<Places> {
    Places::detect().ok_or_else(|| Fault("home").into())
}
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Filter {
    /// Part of a project path or name.
    pub project: Option<String>,
    pub agent: Option<String>,
    pub kind: Option<Kind>,
    pub level: Option<Level>,
    pub older_than_days: Option<i64>,
    /// Only what belonged to a project folder that no longer exists.
    pub deleted_projects: bool,
}
impl Filter {
    pub fn accepts(&self, r: &Residue, now: i64) -> bool {
        let project = self.project.as_ref().is_none_or(|want| {
            let want = want.to_lowercase();
            let want = want.trim_end_matches(['/', '\\']);
            r.project
                .as_ref()
                .is_some_and(|p| p.to_string_lossy().to_lowercase().contains(want))
        });
        project
            && self.agent.as_ref().is_none_or(|a| *a == r.agent)
            && self.kind.is_none_or(|k| k == r.kind)
            && self.level.is_none_or(|l| l == r.level)
            && self.older_than_days.is_none_or(|d| r.age_days(now) >= d)
            && (!self.deleted_projects || r.presence == Some(Presence::Missing))
    }
}
/// Scans again and moves only what is still as the person saw it.
pub fn clean(places: &Places, chosen: &[Residue], by: &str) -> Result<Vec<Outcome>> {
    ensure!(!chosen.is_empty(), Fault("nothing"));
    let vault = Vault::open(places)?;
    let options = scan::Options {
        search: elsewhere(places, chosen),
    };
    let fresh = scan::run(
        places,
        &options,
        &AtomicBool::new(false),
        &Default::default(),
    )?;
    let fresh: HashMap<&str, &Residue> =
        fresh.residues.iter().map(|r| (r.id.as_str(), r)).collect();
    Ok(chosen
        .iter()
        .map(|c| {
            let moved = match fresh.get(c.id.as_str()) {
                None => Err(Fault("missing").into()),
                Some(r) if r.busy.is_some() => Err(Fault("busy_file").into()),
                Some(r) if r.fingerprint() != c.fingerprint() => Err(Fault("changed").into()),
                Some(r) => vault.hold(r, by),
            };
            Outcome {
                id: c.id.clone(),
                bytes: c.bytes,
                error: moved.err().map(|e| fault(&e).into()),
            }
        })
        .collect())
}
/// Folders to look at again for items that came from a wide search.
fn elsewhere(places: &Places, chosen: &[Residue]) -> Vec<std::path::PathBuf> {
    let known = [
        &places.home,
        &places.data,
        &places.state,
        &places.cache,
        &places.config,
        &places.temp,
    ];
    let mut out: Vec<_> = chosen
        .iter()
        .flat_map(|r| {
            let agent = r.path().ancestors().find(|a| {
                agents::marks_agent(places::name(a)) && a.parent() != Some(places.home.as_path())
            });
            let project = r.project.as_deref().filter(|p| r.path().starts_with(p));
            [agent.and_then(Path::parent), project]
        })
        .flatten()
        .filter(|p| !known.iter().any(|k| k == p))
        .map(Path::to_path_buf)
        .collect();
    out.sort();
    out.dedup();
    out
}
