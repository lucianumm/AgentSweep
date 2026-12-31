//! Where agents keep their files on this system.
use crate::model::Presence;
use std::{
    env, fs,
    path::{Path, PathBuf},
};

#[derive(Clone, Debug)]
pub struct Places {
    pub home: PathBuf,
    /// XDG data, or `%LOCALAPPDATA%`.
    pub data: PathBuf,
    /// XDG state, or `%LOCALAPPDATA%`.
    pub state: PathBuf,
    /// XDG cache, or `%LOCALAPPDATA%`.
    pub cache: PathBuf,
    /// XDG config, or `%APPDATA%`.
    pub config: PathBuf,
    pub temp: PathBuf,
    /// Environment variables such as `CODEX_HOME` count only for the real profile.
    env: bool,
}
impl Places {
    /// The current profile. `AGENTSWEEP_HOME` replaces it with a self-contained folder.
    pub fn detect() -> Option<Self> {
        if let Some(dir) = env::var_os("AGENTSWEEP_HOME") {
            return Some(Self::under(Path::new(&dir)));
        }
        let home = PathBuf::from(env::var_os(if cfg!(windows) {
            "USERPROFILE"
        } else {
            "HOME"
        })?);
        let mut p = Self::under(&home);
        let absolute = |k: &str| {
            env::var_os(k)
                .map(PathBuf::from)
                .filter(|p| p.is_absolute())
        };
        for (slot, unix, windows) in [
            (&mut p.data, "XDG_DATA_HOME", "LOCALAPPDATA"),
            (&mut p.state, "XDG_STATE_HOME", "LOCALAPPDATA"),
            (&mut p.cache, "XDG_CACHE_HOME", "LOCALAPPDATA"),
            (&mut p.config, "XDG_CONFIG_HOME", "APPDATA"),
        ] {
            if let Some(v) = absolute(if cfg!(windows) { windows } else { unix }) {
                *slot = v
            }
        }
        p.temp = env::temp_dir();
        p.env = true;
        Some(p)
    }
    pub fn under(home: &Path) -> Self {
        let j = |s: &str| home.join(s);
        let (data, state, cache, config) = if cfg!(windows) {
            let l = j("AppData\\Local");
            (l.clone(), l.clone(), l, j("AppData\\Roaming"))
        } else {
            (
                j(".local/share"),
                j(".local/state"),
                j(".cache"),
                j(".config"),
            )
        };
        Self {
            home: home.into(),
            data,
            state,
            cache,
            config,
            temp: j("tmp"),
            env: false,
        }
    }
    /// A folder in the profile that the agent lets people move with a variable.
    pub fn moved(&self, variable: &str, default: &str) -> PathBuf {
        self.env
            .then(|| env::var_os(variable).map(PathBuf::from))
            .flatten()
            .filter(|p| p.is_absolute())
            .unwrap_or_else(|| self.home.join(default))
    }
    /// XDG folders. Tools ported from Unix use these names on Windows too.
    pub fn xdg(&self, base: &Path, unix: &str, name: &str) -> Vec<PathBuf> {
        let mut v = vec![base.join(name)];
        let ported = self.home.join(unix).join(name);
        if ported != v[0] {
            v.push(ported)
        }
        v
    }
    pub fn own(&self) -> PathBuf {
        if let Some(d) = env::var_os("AGENTSWEEP_DATA") {
            return d.into();
        }
        if cfg!(windows) {
            self.data.join("AgentSweep").join("v3")
        } else {
            self.data.join("agentsweep")
        }
    }
}
/// Children of a folder, without following links.
pub fn children(dir: &Path) -> Vec<fs::DirEntry> {
    fs::read_dir(dir)
        .map(|d| d.flatten().collect())
        .unwrap_or_default()
}
pub fn name(p: &Path) -> &str {
    p.file_name().and_then(|n| n.to_str()).unwrap_or_default()
}
/// An ordinary folder: not a link, junction or cloud placeholder.
pub fn is_dir(p: &Path) -> bool {
    fs::symlink_metadata(p).is_ok_and(|m| m.is_dir() && ordinary(&m))
}
#[cfg(windows)]
pub fn ordinary(m: &fs::Metadata) -> bool {
    use std::os::windows::fs::MetadataExt;
    // Reparse point, offline, recall on open, recall on data access.
    m.file_attributes() & (0x400 | 0x1000 | 0x4_0000 | 0x40_0000) == 0
}
#[cfg(not(windows))]
pub fn ordinary(m: &fs::Metadata) -> bool {
    !m.is_symlink()
}
/// Whether a project folder is still there. An unplugged drive is not a deleted project.
pub fn presence(p: &Path) -> Presence {
    match fs::metadata(p) {
        Ok(_) => return Presence::Present,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(_) => return Presence::Unknown,
    }
    if !p.is_absolute() {
        return Presence::Unknown;
    }
    let mount = ["/mnt", "/media", "/run/media", "/Volumes"];
    if !cfg!(windows) && mount.iter().any(|m| p.starts_with(m)) {
        return Presence::Unknown;
    }
    // A path from another computer or container says nothing about this one.
    let mut up: Vec<_> = p.ancestors().collect();
    up.reverse();
    if up.len() > 2
        && matches!(name(up[1]).to_lowercase().as_str(), "home" | "users")
        && !up[2].exists()
    {
        return Presence::Unknown;
    }
    // Something above it, other than the root, has to be there.
    let held = p
        .ancestors()
        .skip(1)
        .find(|a| a.exists())
        .is_some_and(|a| a.parent().is_some() || cfg!(windows) || p.parent() == Some(a));
    if held {
        Presence::Missing
    } else {
        Presence::Unknown
    }
}
