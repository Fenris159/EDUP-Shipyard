use super::{Duration, Event, Install, Path, PathBuf, Session, fs, is_journal, journals};
use std::{
    ffi::{CString, OsStr},
    os::{
        fd::{AsRawFd, FromRawFd, OwnedFd},
        unix::ffi::OsStrExt,
    },
    sync::Arc,
};

fn owned(raw: i32) -> OwnedFd {
    assert!(
        raw >= 0,
        "Cannot create journal notification handle: {}",
        std::io::Error::last_os_error()
    );
    unsafe { OwnedFd::from_raw_fd(raw) }
}

#[derive(Clone)]
pub struct Waker(Arc<OwnedFd>);

impl Default for Waker {
    fn default() -> Self {
        Self::new()
    }
}

impl Waker {
    pub fn new() -> Self {
        Self(Arc::new(owned(unsafe {
            libc::eventfd(0, libc::EFD_NONBLOCK | libc::EFD_CLOEXEC)
        })))
    }
    pub fn wake(&self) {
        unsafe {
            libc::write(self.0.as_raw_fd(), (&1u64 as *const u64).cast(), 8);
        }
    }
}

fn poll_fd(fd: &OwnedFd) -> libc::pollfd {
    libc::pollfd {
        fd: fd.as_raw_fd(),
        events: libc::POLLIN,
        revents: 0,
    }
}

pub(super) struct Process(OwnedFd);
impl Process {
    pub fn exited(&self) -> bool {
        unsafe { libc::poll(&mut poll_fd(&self.0), 1, 0) > 0 }
    }
}

pub(super) fn process(path: Option<&Path>) -> Option<Process> {
    // Match the open journal, since two prefixes can run the same executable.
    let path = path?.canonicalize().ok()?;
    for dir in fs::read_dir("/proc").ok()?.flatten() {
        let Some(pid) = dir.file_name().to_str().and_then(|s| s.parse::<i32>().ok()) else {
            continue;
        };
        if !fs::read_to_string(dir.path().join("comm"))
            .is_ok_and(|s| s.to_ascii_lowercase().starts_with("elitedangerous"))
        {
            continue;
        }
        if fs::read_dir(dir.path().join("fd"))
            .into_iter()
            .flatten()
            .flatten()
            .any(|f| fs::read_link(f.path()).is_ok_and(|p| p == path))
        {
            let fd = unsafe { libc::syscall(libc::SYS_pidfd_open, pid, 0) as i32 };
            if fd >= 0 {
                return Some(Process(owned(fd)));
            }
        }
    }
    None
}

pub(super) struct Watch {
    fd: OwnedFd,
    targets: Vec<PathBuf>,
    dirs: Vec<(i32, PathBuf)>,
    data: Vec<(usize, PathBuf)>,
}

impl Watch {
    pub fn new(installs: &[Install]) -> Self {
        let fd = owned(unsafe { libc::inotify_init1(libc::IN_NONBLOCK | libc::IN_CLOEXEC) });
        let mut watch = Self {
            fd,
            targets: Vec::new(),
            dirs: Vec::new(),
            data: Vec::new(),
        };
        for (index, i) in installs.iter().enumerate() {
            for p in [
                &i.journal_folder,
                &i.data_folder,
                &i.data_folder.join("hud-presets"),
            ] {
                if !watch.targets.contains(p) {
                    watch.targets.push(p.clone());
                }
            }
            if !watch.data.iter().any(|(_, p)| *p == i.data_folder) {
                watch.data.push((index, i.data_folder.clone()));
            }
        }
        watch.arm();
        watch
    }

    fn arm(&mut self) {
        let old = std::mem::take(&mut self.dirs);
        for target in &self.targets {
            let Some(p) = target.ancestors().find(|p| p.is_dir()) else {
                continue;
            };
            if self.dirs.iter().any(|(_, d)| d == p) {
                continue;
            }
            let Ok(name) = CString::new(p.as_os_str().as_bytes()) else {
                continue;
            };
            let mask = libc::IN_MODIFY
                | libc::IN_CREATE
                | libc::IN_DELETE
                | libc::IN_MOVED_TO
                | libc::IN_MOVED_FROM
                | libc::IN_DELETE_SELF
                | libc::IN_MOVE_SELF;
            let wd = unsafe { libc::inotify_add_watch(self.fd.as_raw_fd(), name.as_ptr(), mask) };
            if wd >= 0 {
                self.dirs.push((wd, p.to_owned()));
            }
        }
        for (wd, _) in old {
            if !self.dirs.iter().any(|(d, _)| *d == wd) {
                unsafe {
                    libc::inotify_rm_watch(self.fd.as_raw_fd(), wd);
                }
            }
        }
    }

    pub fn wait(
        &mut self,
        sessions: &mut [Session],
        delay: Duration,
        wake: &Waker,
        out: &mut Vec<Event>,
    ) -> bool {
        let mut fds = vec![poll_fd(&self.fd), poll_fd(&wake.0)];
        fds.extend(
            sessions
                .iter()
                .filter_map(|s| s.process.as_ref().map(|p| poll_fd(&p.0))),
        );
        let ms = if delay == Duration::MAX {
            -1
        } else {
            delay.as_nanos().div_ceil(1_000_000).min(i32::MAX as u128) as i32
        };
        if unsafe { libc::poll(fds.as_mut_ptr(), fds.len() as _, ms) } <= 0 {
            return false;
        }
        let woken = fds[1].revents != 0;
        if woken {
            unsafe {
                libc::read(wake.0.as_raw_fd(), (&mut 0u64 as *mut u64).cast(), 8);
            }
        }
        if fds[2..].iter().any(|fd| fd.revents != 0) {
            for s in sessions.iter_mut() {
                if s.process.as_ref().is_some_and(Process::exited) {
                    s.update(None, out);
                }
            }
        }
        if fds[0].revents == 0 {
            return woken;
        }
        let mut paths = Vec::new();
        let mut rescan = false;
        let mut overflow = false;
        let mut buf = [0u8; 16384];
        loop {
            let n = unsafe { libc::read(self.fd.as_raw_fd(), buf.as_mut_ptr().cast(), buf.len()) };
            if n <= 0 {
                break;
            }
            let mut pos = 0;
            while pos < n as usize {
                let e = unsafe {
                    buf.as_ptr()
                        .add(pos)
                        .cast::<libc::inotify_event>()
                        .read_unaligned()
                };
                pos += size_of::<libc::inotify_event>();
                let name = buf[pos..pos + e.len as usize]
                    .split(|&b| b == 0)
                    .next()
                    .unwrap();
                pos += e.len as usize;
                if e.mask & libc::IN_IGNORED != 0 {
                    continue;
                }
                if e.mask & libc::IN_Q_OVERFLOW != 0 {
                    overflow = true;
                    rescan = true;
                }
                for (_, dir) in self.dirs.iter().filter(|(wd, _)| *wd == e.wd) {
                    let path = dir.join(OsStr::from_bytes(name));
                    if self.targets.iter().any(|t| t.starts_with(&path)) {
                        rescan = true;
                    }
                    if !paths.contains(&path) {
                        paths.push(path);
                    }
                }
            }
        }
        if rescan {
            self.arm();
        }
        for s in sessions {
            for p in &paths {
                if p.parent() != Some(&s.folder) {
                    continue;
                }
                if is_journal(p) && p.is_file() {
                    s.update(Some(p), out);
                }
                if p.ends_with("Status.json") {
                    s.status_changed();
                }
            }
            if overflow || rescan && paths.iter().any(|p| s.folder.starts_with(p)) {
                s.update(journals(&s.folder).first().map(PathBuf::as_path), out);
            }
        }
        for (install, data) in &self.data {
            if overflow
                || paths.iter().any(|p| {
                    data.starts_with(p)
                        || p == &data.join("hud-custom.json")
                        || p.starts_with(data.join("hud-presets"))
                })
            {
                let event = Event::Settings { install: *install };
                if !out.contains(&event) {
                    out.push(event);
                }
            }
        }
        woken
    }
}
