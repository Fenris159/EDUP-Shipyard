#[cfg(target_os = "linux")]
#[path = "journal/linux.rs"]
mod platform;
#[cfg(windows)]
#[path = "journal/windows.rs"]
mod platform;
mod state;

use crate::{Install, Ship, Vehicle};
pub use platform::Waker;
use platform::{Process, Watch};
use state::{State, parse};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs::{self, File},
    io::{BufRead, BufReader, Seek},
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Event {
    Commander { fid: String, name: String },
    Vehicle { install: usize, vehicle: Vehicle },
    ShipSeen(Ship),
    ShipGone { fid: String, id: u64 },
    Game { install: usize, running: bool },
    Settings { install: usize },
}

/// How many journals are read back at most.
const SESSIONS: usize = 60;

fn is_journal(p: &Path) -> bool {
    p.file_name()
        .and_then(|s| s.to_str())
        .is_some_and(|s| s.starts_with("Journal") && s.ends_with(".log"))
}

fn journals(folder: &Path) -> Vec<PathBuf> {
    let mut files: Vec<_> = fs::read_dir(folder)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|f| is_journal(&f.path()))
        .map(|f| (f.metadata().and_then(|m| m.modified()).ok(), f.path()))
        .collect();
    files.sort_unstable();
    files.into_iter().rev().map(|(_, p)| p).collect()
}

struct Tail {
    path: PathBuf,
    reader: BufReader<File>,
    partial: Vec<u8>,
}

impl Tail {
    fn open(path: &Path) -> Option<Self> {
        let mut options = File::options();
        #[cfg(windows)]
        {
            use std::os::windows::fs::OpenOptionsExt;
            use windows_sys::Win32::Storage::FileSystem::*;
            options.share_mode(FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE);
        }
        let file = options.read(true).open(path).ok()?;
        Some(Self {
            path: path.to_owned(),
            reader: BufReader::new(file),
            partial: Vec::new(),
        })
    }

    /// With `look`, an SRV or vessel left out in an earlier session is looked up in the older journals.
    fn read(&mut self, state: &mut State, look: bool, out: &mut Vec<Event>) {
        if let (Ok(pos), Ok(meta)) = (
            self.reader.stream_position(),
            self.reader.get_ref().metadata(),
        ) && meta.len() < pos
        {
            let _ = self.reader.rewind();
            self.partial.clear();
        }
        while let Ok(n) = self.reader.read_until(b'\n', &mut self.partial) {
            if n == 0 || !self.partial.ends_with(b"\n") {
                break;
            }
            if let Some(value) = parse(&self.partial) {
                state.apply(&value, out);
                if look && let Some(id) = state.guessed {
                    // One that no journal knows stays a Scarab, and is not looked for again.
                    let kind = self.left_out(&state.fid, id);
                    state.board(Some(id), kind.as_deref().unwrap_or("testbuggy"));
                }
            }
            self.partial.clear();
        }
    }

    /// What the newest of the older journals that knows it calls the SRV or vessel with this ID.
    fn left_out(&self, fid: &str, id: u64) -> Option<String> {
        let older = journals(self.path.parent()?)
            .into_iter()
            .skip_while(|p| *p != self.path)
            .skip(1);
        older.take(SESSIONS).find_map(|path| {
            let mut state = State::default();
            Tail::open(&path)?.read(&mut state, false, &mut Vec::new());
            state.parked.remove(&id).filter(|_| state.fid == fid)
        })
    }
}

#[derive(Default)]
struct Session {
    folder: PathBuf,
    state: State,
    tail: Option<Tail>,
    process: Option<Process>,
    sent: Option<Vehicle>,
    due: Option<Instant>,
    #[cfg(windows)]
    known: BTreeSet<PathBuf>,
}

impl Session {
    fn status(&mut self) {
        if let Ok(data) = fs::read(self.folder.join("Status.json"))
            && let Ok(status) = serde_json::from_slice(&data)
        {
            self.state.reconcile(&status);
        }
    }

    fn status_changed(&mut self) {
        if self.state.running && self.state.fighter_launch && self.due.is_none() {
            let before = self.state.vehicle.clone();
            self.status();
            if before != self.state.vehicle {
                self.due = Some(Instant::now() + Duration::from_millis(150));
            }
        }
    }

    fn catch_up(&mut self, out: &mut Vec<Event>) {
        let install = self.state.install;
        let files = journals(&self.folder);
        #[cfg(windows)]
        {
            self.known = files.iter().cloned().collect();
        }
        self.state = State {
            install,
            ..State::default()
        };
        self.tail = None;
        self.sent = None;
        self.process = None;
        let mut gone = BTreeSet::new();
        let mut seen = BTreeMap::<u64, Ship>::new();
        let mut have_stored = false;
        for (index, path) in files.iter().take(SESSIONS).enumerate() {
            let Some(mut tail) = Tail::open(path) else {
                continue;
            };
            let mut state = State {
                install,
                ..State::default()
            };
            let mut events = Vec::new();
            tail.read(&mut state, index == 0, &mut events);
            if index == 0 {
                self.tail = Some(tail);
            }
            if !self.state.fid.is_empty() && state.fid != self.state.fid {
                continue;
            }
            // StoredShips can omit the ship carrying the SRV we loaded into.
            if have_stored {
                if let Some(Vehicle::Ship { id, .. }) = &state.own
                    && !gone.contains(id)
                    && let Some(ship) = state.ships.get(id)
                {
                    let ship = seen.entry(*id).or_insert_with(|| ship.clone());
                    self.state.own = Some(ship.vehicle());
                    break;
                }
                continue;
            }
            for event in events.into_iter().rev() {
                match event {
                    Event::ShipGone { fid, id } if fid == state.fid && !seen.contains_key(&id) => {
                        gone.insert(id);
                    }
                    Event::ShipSeen(s) if s.fid == state.fid && !gone.contains(&s.id) => {
                        let newest = seen.entry(s.id).or_insert_with(|| s.clone());
                        if newest.model == s.model && newest.ident.is_empty() {
                            newest.ident = s.ident;
                        }
                    }
                    _ => {}
                }
            }
            have_stored = state.stored && !state.fid.is_empty();
            if index == 0 {
                self.state = state;
            } else {
                if self.state.fid.is_empty() && !state.fid.is_empty() {
                    self.state.fid = state.fid;
                    self.state.name = state.name;
                }
                if self.state.own.is_none()
                    && let Some(Vehicle::Ship { id, .. }) = &state.own
                {
                    self.state.own = seen.get(id).map(Ship::vehicle);
                }
            }
            if have_stored && self.state.own.is_some() {
                break;
            }
        }
        if self.state.running {
            self.process = platform::process(self.tail.as_ref().map(|t| t.path.as_path()));
            self.status();
        }
        out.push(Event::Game {
            install,
            running: self.state.running,
        });
        if !self.state.fid.is_empty() {
            out.push(Event::Commander {
                fid: self.state.fid.clone(),
                name: self.state.name.clone(),
            });
            out.extend(gone.into_iter().map(|id| Event::ShipGone {
                fid: self.state.fid.clone(),
                id,
            }));
            out.extend(seen.values().cloned().map(Event::ShipSeen));
            self.state.ships = seen;
        }
        self.send(out);
    }

    fn send(&mut self, out: &mut Vec<Event>) {
        self.due = None;
        if self.sent != self.state.vehicle {
            self.sent = self.state.vehicle.clone();
            if let Some(vehicle) = &self.sent {
                out.push(Event::Vehicle {
                    install: self.state.install,
                    vehicle: vehicle.clone(),
                });
            }
        }
    }

    fn update(&mut self, path: Option<&Path>, out: &mut Vec<Event>) {
        let before = self.state.vehicle.clone();
        let fid = self.state.fid.clone();
        let running = self.state.running;
        let new_file = path.is_some_and(|p| self.tail.as_ref().is_none_or(|t| t.path != p));
        if new_file && let Some(tail) = path.and_then(Tail::open) {
            self.tail = Some(tail);
            let old = std::mem::take(&mut self.state);
            self.state = State {
                install: old.install,
                before: if old.fid.is_empty() {
                    old.before
                } else {
                    Some((old.fid, old.ships, old.own))
                },
                ..State::default()
            };
            self.sent = None;
            self.process = None;
        }
        if let Some(tail) = &mut self.tail {
            tail.read(&mut self.state, true, out);
        }
        if self.state.running {
            if self.process.is_none() && (!running || new_file) {
                self.process = platform::process(self.tail.as_ref().map(|t| t.path.as_path()));
            }
            if self.process.as_ref().is_some_and(Process::exited) {
                self.state.game(false, out);
            }
        }
        if !self.state.running {
            self.process = None;
        }
        if self.state.fid != fid {
            self.sent = None;
        }
        if before != self.state.vehicle
            || self.sent.is_none() && self.state.vehicle.is_some() && self.due.is_none()
        {
            self.due = Some(Instant::now() + Duration::from_millis(150));
        }
    }
}

pub struct Journal {
    sessions: Vec<Session>,
    commander: String,
    watch: Watch,
}

impl Journal {
    pub fn new(installs: &[Install]) -> Self {
        let mut folders = BTreeSet::new();
        let sessions = installs
            .iter()
            .enumerate()
            .filter(|(_, i)| folders.insert(i.journal_folder.clone()))
            .map(|(install, i)| Session {
                folder: i.journal_folder.clone(),
                state: State {
                    install,
                    ..State::default()
                },
                ..Session::default()
            })
            .collect();
        Self {
            sessions,
            commander: String::new(),
            watch: Watch::new(installs),
        }
    }

    pub fn catch_up(&mut self) -> Vec<Event> {
        let mut events = Vec::new();
        let mut live = Vec::new();
        for s in &mut self.sessions {
            let offset = events.len();
            s.catch_up(&mut events);
            if s.state.running {
                live.extend(events.drain(offset..));
            }
        }
        // A closed session must not select a different vehicle after a live one.
        events.extend(live);
        self.select_commander(&mut events);
        events
    }

    // A settled change can arrive after another prefix selected a different pilot.
    fn select_commander(&mut self, events: &mut Vec<Event>) {
        let mut index = 0;
        while index < events.len() {
            match &events[index] {
                Event::Commander { fid, .. } => self.commander.clone_from(fid),
                Event::Vehicle { install, .. } => {
                    if let Some(s) = self.sessions.iter().find(|s| s.state.install == *install)
                        && !s.state.fid.is_empty()
                        && s.state.fid != self.commander
                    {
                        self.commander.clone_from(&s.state.fid);
                        events.insert(
                            index,
                            Event::Commander {
                                fid: self.commander.clone(),
                                name: s.state.name.clone(),
                            },
                        );
                        index += 1;
                    }
                }
                _ => {}
            }
            index += 1;
        }
    }

    pub fn wait(&mut self, up_to: Duration, wake: &Waker) -> Vec<Event> {
        let start = Instant::now();
        let mut out = Vec::new();
        loop {
            let remaining = if up_to == Duration::MAX {
                up_to
            } else {
                up_to.saturating_sub(start.elapsed())
            };
            let deadline = self.sessions.iter().filter_map(|s| s.due).min();
            let delay = deadline.map_or(remaining, |d| {
                remaining.min(d.saturating_duration_since(Instant::now()))
            });
            let woken = self.watch.wait(&mut self.sessions, delay, wake, &mut out);
            for session in &mut self.sessions {
                if session.due.is_some_and(|d| Instant::now() >= d) {
                    if session.state.running {
                        session.status();
                    }
                    session.send(&mut out);
                }
            }
            if woken
                || start.elapsed() >= up_to
                || (!out.is_empty() && self.sessions.iter().all(|s| s.due.is_none()))
            {
                self.select_commander(&mut out);
                return out;
            }
        }
    }
}

#[cfg(test)]
mod tests;
