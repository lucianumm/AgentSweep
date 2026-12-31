//! Reversible removal. Every item moves to a private folder with a record of
//! where each part came from. Only `purge` deletes.
use crate::{
    Fault,
    model::{Kind, Residue, now},
    places::Places,
};
use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};
use std::{
    fs::{self, File, OpenOptions},
    io::{self, Write},
    path::{Path, PathBuf},
    process::Command,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum State {
    Moving,
    Held,
    Restoring,
    Purging,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Held {
    pub id: String,
    pub at: i64,
    pub state: State,
    /// `person` or `agent`.
    pub by: String,
    pub residue: Residue,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Outcome {
    pub id: String,
    pub bytes: u64,
    /// Absent when the item moved.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}
pub struct Vault {
    root: PathBuf,
    lock: File,
}
/// A folder only this user can open.
pub fn private(dir: &Path) -> Result<()> {
    fs::create_dir_all(dir)?;
    ensure!(crate::places::is_dir(dir), Fault("storage"));
    #[cfg(unix)]
    {
        use std::os::unix::fs::{MetadataExt, PermissionsExt};
        let m = fs::metadata(dir)?;
        // SAFETY: getuid has no preconditions and cannot fail.
        ensure!(m.uid() == unsafe { libc::getuid() }, Fault("storage"));
        if m.permissions().mode() & 0o077 != 0 {
            fs::set_permissions(dir, fs::Permissions::from_mode(0o700))?;
        }
    }
    Ok(())
}
/// Replaces a small file in one step.
pub fn write(path: &Path, data: &[u8]) -> Result<()> {
    let temp = path.with_extension(format!("{}.tmp", std::process::id()));
    let mut f = File::create(&temp)?;
    f.write_all(data)?;
    f.sync_all()?;
    drop(f);
    fs::rename(&temp, path).inspect_err(|_| {
        let _ = fs::remove_file(&temp);
    })?;
    Ok(())
}
fn exists(p: &Path) -> bool {
    fs::symlink_metadata(p).is_ok()
}
/// Moves without ever replacing something at the destination.
#[cfg(target_os = "linux")]
fn rename(from: &Path, to: &Path) -> io::Result<()> {
    use std::{ffi::CString, os::unix::ffi::OsStrExt};
    let c = |p: &Path| CString::new(p.as_os_str().as_bytes()).map_err(io::Error::other);
    let (a, b) = (c(from)?, c(to)?);
    // SAFETY: both paths are terminated strings that outlive the call.
    let r = unsafe {
        libc::renameat2(
            libc::AT_FDCWD,
            a.as_ptr(),
            libc::AT_FDCWD,
            b.as_ptr(),
            libc::RENAME_NOREPLACE,
        )
    };
    if r == 0 {
        return Ok(());
    }
    let e = io::Error::last_os_error();
    // Some file systems do not support the flag.
    if matches!(e.raw_os_error(), Some(libc::EINVAL | libc::ENOSYS)) {
        return checked(from, to);
    }
    Err(e)
}
#[cfg(windows)]
fn rename(from: &Path, to: &Path) -> io::Result<()> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Storage::FileSystem::MoveFileExW;
    let wide = |p: &Path| -> Vec<u16> {
        // Without the prefix a path stops at 260 characters.
        // The prefix also turns off the conversion of slashes.
        let s: Vec<u16> = p
            .as_os_str()
            .encode_wide()
            .map(|c| if c == 47 { 92 } else { c })
            .collect();
        let long = !s.starts_with(&[92, 92]);
        let prefix: &str = if long { "\\\\?\\" } else { "" };
        prefix.encode_utf16().chain(s).chain([0]).collect()
    };
    let (a, b) = (wide(from), wide(to));
    // SAFETY: both paths are terminated. No flag means no replacement and no copy.
    if unsafe { MoveFileExW(a.as_ptr(), b.as_ptr(), 0) } == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}
#[cfg(not(any(target_os = "linux", windows)))]
fn rename(from: &Path, to: &Path) -> io::Result<()> {
    checked(from, to)
}
#[cfg(not(windows))]
fn checked(from: &Path, to: &Path) -> io::Result<()> {
    if exists(to) {
        return Err(io::ErrorKind::AlreadyExists.into());
    }
    fs::rename(from, to)
}
fn copy(from: &Path, to: &Path) -> io::Result<()> {
    let m = fs::symlink_metadata(from)?;
    if m.is_symlink() {
        #[cfg(unix)]
        return std::os::unix::fs::symlink(fs::read_link(from)?, to);
        #[cfg(not(unix))]
        return Err(io::ErrorKind::Unsupported.into());
    }
    if m.is_dir() {
        fs::create_dir(to)?;
        for e in fs::read_dir(from)? {
            let e = e?;
            copy(&e.path(), &to.join(e.file_name()))?;
        }
    } else if m.is_file() {
        fs::copy(from, to)?;
        let f = OpenOptions::new().write(true).open(to);
        if let (Ok(f), Ok(t)) = (f, m.modified()) {
            f.set_modified(t)?;
            f.sync_all()?;
        }
    } else {
        // A socket or a device cannot be brought back.
        return Err(io::ErrorKind::Unsupported.into());
    }
    fs::set_permissions(to, m.permissions())
}
fn same(a: &Path, b: &Path) -> io::Result<bool> {
    let (x, y) = (fs::symlink_metadata(a)?, fs::symlink_metadata(b)?);
    if x.is_symlink() || y.is_symlink() {
        return Ok(x.is_symlink() && y.is_symlink() && fs::read_link(a)? == fs::read_link(b)?);
    }
    if x.is_dir() {
        let list = |p: &Path| -> io::Result<Vec<_>> {
            let mut v = fs::read_dir(p)?
                .map(|e| e.map(|e| e.file_name()))
                .collect::<io::Result<Vec<_>>>()?;
            v.sort();
            Ok(v)
        };
        let names = list(a)?;
        if !y.is_dir() || names != list(b)? {
            return Ok(false);
        }
        for n in names {
            if !same(&a.join(&n), &b.join(&n))? {
                return Ok(false);
            }
        }
        return Ok(true);
    }
    if x.len() != y.len() {
        return Ok(false);
    }
    let (mut f, mut g) = (
        io::BufReader::with_capacity(1 << 17, File::open(a)?),
        io::BufReader::with_capacity(1 << 17, File::open(b)?),
    );
    use std::io::BufRead;
    loop {
        let (p, q) = (f.fill_buf()?, g.fill_buf()?);
        let n = p.len().min(q.len());
        if n == 0 {
            return Ok(p.is_empty() && q.is_empty());
        }
        if p[..n] != q[..n] {
            return Ok(false);
        }
        f.consume(n);
        g.consume(n);
    }
}
fn remove(p: &Path) -> io::Result<()> {
    match fs::symlink_metadata(p) {
        Ok(m) if m.is_dir() => fs::remove_dir_all(p),
        Ok(_) => fs::remove_file(p),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(e),
    }
}
fn beside(p: &Path, id: &str) -> PathBuf {
    let mut n = std::ffi::OsString::from(".");
    n.push(p.file_name().unwrap_or_default());
    n.push(format!(".agentsweep-{id}"));
    p.with_file_name(n)
}
/// Moves one part. Across drives it copies, compares, and only then removes.
fn transfer(from: &Path, to: &Path, id: &str) -> Result<()> {
    let e = match rename(from, to) {
        Ok(()) => return Ok(()),
        Err(e) => e,
    };
    if e.kind() != io::ErrorKind::CrossesDevices {
        return Err(fault_of(&e).into());
    }
    let part = beside(to, id);
    let _ = remove(&part);
    let made = copy(from, &part)
        .and_then(|_| same(from, &part))
        .map_err(|e| anyhow::Error::from(fault_of(&e)))
        .and_then(|ok| {
            ensure!(ok, Fault("changed"));
            rename(&part, to).map_err(|e| fault_of(&e).into())
        });
    if made.is_err() {
        let _ = remove(&part);
        return made;
    }
    let old = beside(from, id);
    if let Err(e) = rename(from, &old) {
        let _ = remove(to);
        return Err(fault_of(&e).into());
    }
    // The copy is complete. What is left of the source is picked up on the next start.
    let _ = remove(&old);
    Ok(())
}
fn fault_of(e: &io::Error) -> Fault {
    #[cfg(windows)]
    if matches!(e.raw_os_error(), Some(5 | 32 | 33)) {
        return Fault("busy_file");
    }
    match e.kind() {
        io::ErrorKind::AlreadyExists | io::ErrorKind::DirectoryNotEmpty => Fault("collision"),
        io::ErrorKind::NotFound => Fault("changed"),
        io::ErrorKind::PermissionDenied | io::ErrorKind::ReadOnlyFilesystem => Fault("denied"),
        io::ErrorKind::StorageFull | io::ErrorKind::QuotaExceeded => Fault("full"),
        io::ErrorKind::ResourceBusy => Fault("busy_file"),
        _ => Fault("storage"),
    }
}
/// A checkout leaves only when Git says nothing in it would be lost.
fn committed(dir: &Path) -> Result<()> {
    let out = Command::new("git")
        .args(["-c", "core.fsmonitor=false", "-c", "core.hooksPath=", "-C"])
        .arg(dir)
        .args(["status", "--porcelain", "--untracked-files=normal"])
        .env("GIT_OPTIONAL_LOCKS", "0")
        .output()
        .map_err(|_| Fault("git"))?;
    ensure!(out.status.success(), Fault("git"));
    ensure!(out.stdout.is_empty(), Fault("uncommitted"));
    // A detached commit that no branch holds would be collected later.
    let held = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(["for-each-ref", "--contains", "HEAD", "--count=1"])
        .output()
        .map_err(|_| Fault("git"))?;
    ensure!(held.status.success(), Fault("git"));
    ensure!(!held.stdout.is_empty(), Fault("uncommitted"));
    Ok(())
}
impl Drop for Vault {
    /// Closing the file is not enough: a process started meanwhile may hold a
    /// copy of it for an instant, and the vault would still look in use.
    fn drop(&mut self) {
        let _ = self.lock.unlock();
    }
}
impl Vault {
    /// Opens the vault, finishing or undoing whatever was interrupted.
    pub fn open(places: &Places) -> Result<Self> {
        let own = places.own();
        private(&own)?;
        let root = own.join("quarantine");
        private(&root)?;
        let lock = OpenOptions::new()
            .create(true)
            .truncate(false)
            .write(true)
            .open(own.join("lock"))?;
        lock.try_lock().map_err(|_| Fault("busy"))?;
        let v = Self { root, lock };
        v.recover();
        Ok(v)
    }
    /// Reads the records without taking the lock.
    pub fn list(places: &Places) -> Vec<Held> {
        let mut out = records(&places.own().join("quarantine"));
        out.sort_by(|a, b| b.at.cmp(&a.at).then_with(|| a.id.cmp(&b.id)));
        out
    }
    fn dir(&self, h: &Held) -> PathBuf {
        self.root.join(&h.id)
    }
    fn save(&self, h: &Held) -> Result<()> {
        write(
            &self.dir(h).join("record.json"),
            &serde_json::to_vec_pretty(h)?,
        )
    }
    fn pairs(&self, h: &Held) -> Vec<(PathBuf, PathBuf)> {
        let d = self.dir(h);
        h.residue
            .parts
            .iter()
            .enumerate()
            .map(|(i, p)| (p.path.clone(), d.join(i.to_string())))
            .collect()
    }
    fn recover(&self) {
        for mut h in records(&self.root) {
            let done = match h.state {
                State::Held => continue,
                // Nothing was confirmed to the person yet, so put it back.
                State::Moving => self.undo(&h),
                State::Restoring => self.put_back(&h).map(|_| self.forget(&h)),
                State::Purging => self.erase(&h),
            };
            if done.is_err() {
                h.state = State::Held;
                let _ = self.save(&h);
            }
        }
    }
    fn undo(&self, h: &Held) -> Result<()> {
        for (from, to) in self.pairs(h) {
            let old = beside(&from, &h.id);
            if exists(&to) && exists(&from) {
                // The source never left, so the copy is not needed.
                if same(&from, &to).unwrap_or(false) {
                    remove(&to)?;
                } else {
                    return Err(Fault("collision").into());
                }
            } else if exists(&to) {
                transfer(&to, &from, &h.id)?;
            }
            let _ = remove(&old);
        }
        self.forget(h);
        Ok(())
    }
    fn put_back(&self, h: &Held) -> Result<()> {
        let pairs = self.pairs(h);
        ensure!(
            pairs.iter().all(|(from, to)| !(exists(to) && exists(from))),
            Fault("collision")
        );
        for (from, to) in pairs {
            if exists(&to) {
                fs::create_dir_all(from.parent().ok_or(Fault("storage"))?)?;
                transfer(&to, &from, &h.id)?;
            }
        }
        Ok(())
    }
    /// Drops a record whose parts are all gone from the vault.
    fn forget(&self, h: &Held) {
        if self.pairs(h).iter().all(|(_, to)| !exists(to)) {
            let _ = fs::remove_dir_all(self.dir(h));
        }
    }
    fn erase(&self, h: &Held) -> Result<()> {
        for (_, to) in self.pairs(h) {
            remove(&to).map_err(|e| fault_of(&e))?;
        }
        fs::remove_dir_all(self.dir(h))?;
        Ok(())
    }
    /// Moves one residue, all parts or none.
    pub fn hold(&self, r: &Residue, by: &str) -> Result<Held> {
        ensure!(r.busy.is_none(), Fault("busy_file"));
        if r.kind == Kind::Worktree {
            committed(r.path())?;
        }
        let h = Held {
            id: format!("{}-{:x}", r.id, now()),
            at: now(),
            state: State::Moving,
            by: by.into(),
            residue: r.clone(),
        };
        let dir = self.dir(&h);
        fs::create_dir(&dir).map_err(|e| fault_of(&e))?;
        self.save(&h)?;
        for (from, to) in self.pairs(&h) {
            if let Err(e) = transfer(&from, &to, &h.id) {
                self.undo(&h).context("undo")?;
                return Err(e);
            }
        }
        let h = Held {
            state: State::Held,
            ..h
        };
        self.save(&h)?;
        Ok(h)
    }
    fn find(&self, id: &str) -> Result<Held> {
        records(&self.root)
            .into_iter()
            .find(|h| h.id == id)
            .ok_or_else(|| Fault("missing").into())
    }
    pub fn restore(&self, id: &str) -> Result<Held> {
        let mut h = self.find(id)?;
        ensure!(
            self.pairs(&h)
                .iter()
                .all(|(from, to)| !(exists(to) && exists(from))),
            Fault("collision")
        );
        h.state = State::Restoring;
        self.save(&h)?;
        if let Err(e) = self.put_back(&h) {
            h.state = State::Held;
            self.save(&h)?;
            return Err(e);
        }
        self.forget(&h);
        Ok(h)
    }
    /// Deletes for good.
    pub fn purge(&self, id: &str) -> Result<Held> {
        let mut h = self.find(id)?;
        h.state = State::Purging;
        self.save(&h)?;
        self.erase(&h)?;
        Ok(h)
    }
}
fn records(root: &Path) -> Vec<Held> {
    crate::places::children(root)
        .into_iter()
        .filter_map(|e| {
            let h: Held =
                serde_json::from_slice(&fs::read(e.path().join("record.json")).ok()?).ok()?;
            // The folder name is the identity. A copied record is not trusted.
            (e.file_name().to_str() == Some(&h.id) && !h.residue.parts.is_empty()).then_some(h)
        })
        .collect()
}
