use super::{Duration, Event, Install, Instant, Path, PathBuf, Session, fs, journals};
use std::{
    os::windows::{
        ffi::OsStrExt,
        io::{AsRawHandle, FromRawHandle, OwnedHandle},
    },
    sync::{Arc, Condvar, Mutex},
    time::SystemTime,
};
use windows_sys::Win32::{
    Foundation::{INVALID_HANDLE_VALUE, WAIT_OBJECT_0},
    Storage::FileSystem::{
        FILE_NOTIFY_CHANGE_LAST_WRITE, FindCloseChangeNotification, FindFirstChangeNotificationW,
        FindNextChangeNotification,
    },
    System::{Diagnostics::ToolHelp::*, Threading::*},
};

#[derive(Clone, Default)]
pub struct Waker(Arc<(Mutex<bool>, Condvar)>);

impl Waker {
    pub fn new() -> Self {
        Self::default()
    }
    pub fn wake(&self) {
        *self.0.0.lock().unwrap() = true;
        self.0.1.notify_one();
    }
}

pub(super) struct Process(OwnedHandle);
impl Process {
    pub fn exited(&self) -> bool {
        unsafe { WaitForSingleObject(self.0.as_raw_handle(), 0) == WAIT_OBJECT_0 }
    }
}
pub(super) fn process(_: Option<&Path>) -> Option<Process> {
    unsafe {
        let handle = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if handle == INVALID_HANDLE_VALUE {
            return None;
        }
        let snap = OwnedHandle::from_raw_handle(handle);
        let mut entry = PROCESSENTRY32W {
            dwSize: size_of::<PROCESSENTRY32W>() as u32,
            ..Default::default()
        };
        let mut ok = Process32FirstW(snap.as_raw_handle(), &mut entry);
        while ok != 0 {
            let len = entry
                .szExeFile
                .iter()
                .position(|c| *c == 0)
                .unwrap_or(entry.szExeFile.len());
            if String::from_utf16_lossy(&entry.szExeFile[..len])
                .eq_ignore_ascii_case("EliteDangerous64.exe")
            {
                let p = OpenProcess(PROCESS_SYNCHRONIZE, 0, entry.th32ProcessID);
                if !p.is_null() {
                    return Some(Process(OwnedHandle::from_raw_handle(p)));
                }
            }
            ok = Process32NextW(snap.as_raw_handle(), &mut entry);
        }
    }
    None
}

fn stamp(path: &Path) -> Option<SystemTime> {
    fs::metadata(path).ok()?.modified().ok()
}
type Stamp = [Option<SystemTime>; 2];
fn settings(data: &Path) -> Stamp {
    [
        stamp(&data.join("hud-custom.json")),
        stamp(&data.join("hud-presets")),
    ]
}

// A preset overwritten in place does not change its directory timestamp.
struct PresetChanges(isize);

impl PresetChanges {
    fn new(data: &Path) -> Option<Self> {
        let path: Vec<u16> = data
            .join("hud-presets")
            .as_os_str()
            .encode_wide()
            .chain([0])
            .collect();
        let handle = unsafe {
            FindFirstChangeNotificationW(path.as_ptr(), 0, FILE_NOTIFY_CHANGE_LAST_WRITE)
        };
        if handle == INVALID_HANDLE_VALUE {
            return None;
        }
        Some(Self(handle as isize))
    }

    fn changed(&self) -> bool {
        unsafe {
            if WaitForSingleObject(self.0 as _, 0) != WAIT_OBJECT_0 {
                return false;
            }
            FindNextChangeNotification(self.0 as _);
        }
        true
    }
}

impl Drop for PresetChanges {
    fn drop(&mut self) {
        unsafe {
            FindCloseChangeNotification(self.0 as _);
        }
    }
}

#[derive(Default)]
pub(super) struct Watch {
    data: Vec<(usize, PathBuf, Stamp, Option<PresetChanges>)>,
    folders: Vec<Option<SystemTime>>,
    next: Option<Instant>,
}

impl Watch {
    pub fn new(installs: &[Install]) -> Self {
        let mut w = Self::default();
        for (i, install) in installs.iter().enumerate() {
            if !w.data.iter().any(|(_, p, _, _)| *p == install.data_folder) {
                w.data.push((
                    i,
                    install.data_folder.clone(),
                    settings(&install.data_folder),
                    PresetChanges::new(&install.data_folder),
                ));
            }
        }
        w
    }

    pub fn wait(
        &mut self,
        sessions: &mut [Session],
        delay: Duration,
        wake: &Waker,
        out: &mut Vec<Event>,
    ) -> bool {
        let until = self.next.map_or(Duration::ZERO, |d| {
            d.saturating_duration_since(Instant::now())
        });
        let (mut signalled, _) = wake
            .0
            .1
            .wait_timeout_while(wake.0.0.lock().unwrap(), delay.min(until), |w| !*w)
            .unwrap();
        if std::mem::take(&mut *signalled) {
            return true;
        }
        drop(signalled);
        if delay < until {
            return false;
        }
        self.folders.resize(sessions.len(), None);
        for (s, previous) in sessions.iter_mut().zip(&mut self.folders) {
            let now = stamp(&s.folder);
            if now != *previous {
                *previous = now;
                let files = journals(&s.folder);
                for path in files.iter().rev() {
                    if !s.known.contains(path) {
                        s.update(Some(path), out);
                    }
                }
                s.known = files.into_iter().collect();
            }
            s.update(None, out);
            s.status_changed();
        }
        for (install, path, old, changes) in &mut self.data {
            let new = settings(path);
            let edited = changes.as_ref().is_some_and(PresetChanges::changed);
            if new[1] != old[1] {
                *changes = PresetChanges::new(path);
            }
            if new != *old || edited {
                *old = new;
                out.push(Event::Settings { install: *install });
            }
        }
        self.next = Some(
            Instant::now()
                + if sessions.iter().any(|s| s.state.running) {
                    Duration::from_millis(250)
                } else {
                    Duration::from_secs(2)
                },
        );
        false
    }
}
