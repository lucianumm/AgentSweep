//! What is in use right now. Evidence comes from open files and live sessions,
//! not from guessing by program name.
use crate::places::{Places, children};
use serde_json::Value;
use std::{
    collections::{BTreeSet, HashSet},
    fs,
    ops::Bound,
    path::{Path, PathBuf},
};

#[derive(Default)]
pub struct Live {
    sessions: HashSet<String>,
    commands: String,
    open: BTreeSet<PathBuf>,
    /// Open files are known. Otherwise only recent changes tell.
    pub precise: bool,
}
impl Live {
    pub fn detect(places: &Places) -> Self {
        let mut live = Self::default();
        let pids = live.processes();
        let base = places
            .moved("CLAUDE_CONFIG_DIR", ".claude")
            .join("sessions");
        for e in children(&base) {
            let p = e.path();
            if p.extension().is_none_or(|x| x != "json") {
                continue;
            }
            let Some(v) = fs::read_to_string(&p)
                .ok()
                .and_then(|s| serde_json::from_str::<Value>(&s).ok())
            else {
                continue;
            };
            if let (Some(pid), Some(id)) = (v["pid"].as_u64(), v["sessionId"].as_str())
                && pids.contains(&(pid as u32))
            {
                live.sessions.insert(id.into());
            }
        }
        live
    }
    pub fn has_session(&self, id: &str) -> bool {
        !id.is_empty()
            && (self.sessions.contains(id) || (id.len() >= 16 && self.commands.contains(id)))
    }
    pub fn is_open(&self, p: &Path) -> bool {
        self.open
            .range::<Path, _>((Bound::Included(p), Bound::Unbounded))
            .next()
            .is_some_and(|o| o.starts_with(p))
    }
    #[cfg(target_os = "linux")]
    fn processes(&mut self) -> HashSet<u32> {
        self.precise = true;
        let own = std::process::id();
        let mut pids = HashSet::new();
        for e in children(Path::new("/proc")) {
            let Some(pid) = e.file_name().to_str().and_then(|n| n.parse::<u32>().ok()) else {
                continue;
            };
            pids.insert(pid);
            if pid == own {
                continue;
            }
            let at = e.path();
            if let Ok(c) = fs::read(at.join("cmdline")) {
                self.commands.push_str(&String::from_utf8_lossy(&c));
                self.commands.push('\n');
            }
            for link in ["exe", "cwd"] {
                if let Ok(p) = fs::read_link(at.join(link)) {
                    self.open.insert(p);
                }
            }
            for fd in children(&at.join("fd")) {
                if let Ok(p) = fs::read_link(fd.path())
                    && p.is_absolute()
                    && !p.starts_with("/dev")
                {
                    self.open.insert(p);
                }
            }
        }
        pids
    }
    #[cfg(windows)]
    fn processes(&mut self) -> HashSet<u32> {
        use std::os::windows::{
            ffi::OsStringExt,
            io::{AsRawHandle, FromRawHandle, OwnedHandle},
        };
        use windows_sys::Win32::{
            Foundation::INVALID_HANDLE_VALUE,
            System::{
                Diagnostics::ToolHelp::*,
                Threading::{
                    OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW,
                },
            },
        };
        let mut pids = HashSet::new();
        // SAFETY: every handle is checked before OwnedHandle takes it, and each
        // buffer is passed with its real capacity.
        unsafe {
            let h = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
            if h == INVALID_HANDLE_VALUE {
                return pids;
            }
            let h = OwnedHandle::from_raw_handle(h);
            let mut e = PROCESSENTRY32W {
                dwSize: size_of::<PROCESSENTRY32W>() as u32,
                ..Default::default()
            };
            let mut more = Process32FirstW(h.as_raw_handle(), &mut e);
            while more != 0 {
                let pid = e.th32ProcessID;
                pids.insert(pid);
                let p = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
                if !p.is_null() {
                    let p = OwnedHandle::from_raw_handle(p);
                    let mut buf = [0u16; 1024];
                    let mut n = buf.len() as u32;
                    if pid != std::process::id()
                        && QueryFullProcessImageNameW(
                            p.as_raw_handle(),
                            0,
                            buf.as_mut_ptr(),
                            &mut n,
                        ) != 0
                    {
                        self.open
                            .insert(std::ffi::OsString::from_wide(&buf[..n as usize]).into());
                    }
                }
                more = Process32NextW(h.as_raw_handle(), &mut e);
            }
        }
        pids
    }
    #[cfg(not(any(target_os = "linux", windows)))]
    fn processes(&mut self) -> HashSet<u32> {
        HashSet::new()
    }
}
