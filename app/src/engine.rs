//! The worker: follows the game, puts the right theme on, and does everything that touches files. The window only shows what it reports.

use crate::{config, config::Config};
use shipyard_edhm::Found;
use shipyard_game::{Entry, Event, Fleet, Install, Journal, Ship, Store, Vehicle, Waker, frontier, release};
use shipyard_hud::{Bin, BinItem, Hud, Library, Loaded, Mode, Primary, Slots, Swatches, builtin, plan_sync, run_sync};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs,
    path::{Path, PathBuf},
    sync::mpsc,
    time::{Duration, Instant, SystemTime},
};

/// How long after an answer GitHub is asked for a new version again, and how long after none.
const ASK_AGAIN: Duration = Duration::from_secs(6 * 60 * 60);
const ASK_AFTER_FAILURE: Duration = Duration::from_secs(15 * 60);

pub enum Command {
    /// A window opened or closed: only then is there anyone to tell about all of it.
    Watched(bool),
    Commander(String),
    Save(Vec<(Vehicle, Slots)>),
    Remove(Vehicle),
    Sync,
    Import(usize, Vec<PathBuf>),
    Rename(usize, String, String),
    Export(usize, String, PathBuf),
    Delete(usize, String),
    Act(Action),
    OpenEdhm(Vec<PathBuf>),
    CloseEdhm,
    /// The chosen themes by their place, the name for a single one, and one install or all.
    Convert(Vec<usize>, Option<String>, Option<usize>),
    Options {
        start_in_tray: bool,
        to_tray: bool,
        updates: bool,
    },
    /// The player has looked at the news of the new version.
    UpdateSeen,
    Folder(Store, Option<PathBuf>),
    Link,
    Callback(String),
    CancelLink,
    Refresh,
    Unlink,
    Quit,
    // From this module's own helper threads.
    Opened(String, Result<Vec<Found>, String>),
    Linking(Result<frontier::Pending, String>),
    Fleet(Result<frontier::Profile, String>, Result<frontier::Status, String>),
    Unlinked(Result<(), String>),
    Newer(Result<Option<String>, String>),
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Action {
    /// Puts back what the last deed removed or replaced.
    Undo,
    /// Gives the vehicle the theme that was loaded in the game's own menu.
    Adopt,
}

#[derive(Clone, Default, PartialEq, Debug)]
pub struct Notice {
    pub text: String,
    pub bad: bool,
    pub action: Option<Action>,
}

#[derive(Clone)]
pub struct Listed {
    pub vehicle: Vehicle,
    pub model: String,
    pub title: String,
    pub name: String,
    pub ident: String,
    pub slots: Slots,
}

#[derive(Clone)]
pub struct ThemeFile {
    pub name: String,
    pub author: Option<String>,
    pub modified: SystemTime,
    pub swatches: Result<Swatches, String>,
}

/// Installs that share one data folder, as all do on Windows, are one group.
#[derive(Clone)]
pub struct Group {
    pub title: String,
    pub themes: Vec<ThemeFile>,
}

#[derive(Clone)]
pub struct Place {
    pub store: Store,
    pub path: Option<PathBuf>,
    pub manual: bool,
    pub has_dll: bool,
}

#[derive(Clone, Default, PartialEq)]
pub enum Link {
    #[default]
    Off,
    Waiting(String),
    Working,
    On,
}

#[derive(Clone, Default)]
pub struct Frontier {
    pub link: Link,
    pub status: frontier::Status,
    pub error: String,
}

pub struct EdhmTheme {
    pub name: String,
    pub note: String,
}

#[derive(Default)]
pub struct Conversion {
    pub source: String,
    pub found: Vec<EdhmTheme>,
    pub error: String,
    pub busy: bool,
    pub done: Option<Done>,
}

pub struct Done {
    pub text: String,
    pub swatches: Swatches,
    /// 0 a heading, 1 carried over, 2 adjusted, 3 left out
    pub lines: Vec<(i32, String, String)>,
}

/// A release that is newer than this program.
#[derive(Clone, PartialEq, Debug)]
pub struct Update {
    pub version: String,
    pub seen: bool,
}

/// Always sent when it changes: the tray lives on this.
#[derive(Clone, Default, PartialEq, Debug)]
pub struct Badge {
    pub cockpit: [u8; 3],
    pub text: String,
    pub update: Option<Update>,
}

/// Everything a window shows. Sent only while one is open.
pub struct View {
    pub commanders: Vec<(String, String)>,
    pub commander: String,
    pub vehicles: Vec<Listed>,
    pub aboard: Option<Vehicle>,
    pub groups: Vec<Group>,
    pub loaded: Swatches,
    pub places: Vec<Place>,
    pub config: Config,
    pub notice: Notice,
    pub frontier: Frontier,
}

pub enum Report {
    Badge(Badge),
    View(Box<View>),
    Conversion(Conversion),
    Browser(String),
}

#[derive(Clone)]
pub struct Remote {
    send: mpsc::Sender<Command>,
    waker: Waker,
}

impl Remote {
    pub fn send(&self, command: Command) {
        if self.send.send(command).is_ok() {
            self.waker.wake();
        }
    }
}

/// Who plays, in what, and the folder whose HUD shows it. The window may show another commander meanwhile.
#[derive(Clone)]
struct Aboard {
    folder: usize,
    fid: String,
    vehicle: Vehicle,
}

struct Folder {
    data: PathBuf,
    stores: Vec<Store>,
    library: Library,
    hud: Hud,
    running: bool,
}

/// The link as the last answer from Frontier left it.
fn known(config: &Config) -> (Link, frontier::Status) {
    (if config.frontier.linked { Link::On } else { Link::Off }, config.frontier.clone())
}

struct Worker {
    /// The program's own folder.
    home: PathBuf,
    find: Finder,
    newer: Newer,
    /// When to ask that next.
    ask: Instant,
    update: Option<String>,
    remote: Remote,
    report: Box<dyn Fn(Report) + Send>,
    config: Config,
    fleet: Fleet<Slots>,
    journal: Journal,
    installs: Vec<Install>,
    folders: Vec<Folder>,
    aboard: Option<Aboard>,
    /// The commander in the game; `config.commander` is the one in the window.
    pilot: String,
    /// The folder the player is, or was last, in.
    current: usize,
    bin: Bin,
    undo: Vec<BinItem>,
    notice: Notice,
    badge: Badge,
    frontier: Frontier,
    pending: Option<frontier::Pending>,
    found: Vec<Found>,
    watched: bool,
}

/// Starts the worker. `report` is called on its thread.
pub fn start(report: impl Fn(Report) + Send + 'static) -> Remote {
    start_with(config::folder(), Box::new(shipyard_game::find_installs), release::newer, report)
}

type Finder = Box<dyn Fn(&BTreeMap<Store, PathBuf>) -> Vec<Install> + Send>;
type Newer = fn() -> Result<Option<String>, String>;

fn start_with(home: PathBuf, find: Finder, newer: Newer, report: impl Fn(Report) + Send + 'static) -> Remote {
    let (send, receive) = mpsc::channel();
    let remote = Remote { send, waker: Waker::new() };
    let own = remote.clone();
    std::thread::Builder::new()
        .name("worker".into())
        .spawn(move || Worker::new(home, find, newer, own, Box::new(report)).run(receive))
        .expect("the system can start a thread");
    remote
}

pub fn store_name(store: Store) -> &'static str {
    match store {
        Store::Frontier => "Frontier",
        Store::Steam => "Steam",
        Store::Epic => "Epic",
    }
}

fn list(names: &[&str]) -> String {
    match names {
        [] => String::new(),
        [one] => (*one).into(),
        [first @ .., last] => format!("{} and {last}", first.join(", ")),
    }
}

fn count(n: usize, one: &str, many: &str) -> String {
    if n == 1 { format!("1 {one}") } else { format!("{n} {many}") }
}

fn group(installs: &[Install], state: &Path) -> Vec<Folder> {
    let mut folders: Vec<Folder> = Vec::new();
    let bin = Bin::new(&state.join("bin"));
    for install in installs {
        let at = folders.iter().position(|f| f.data == install.data_folder).unwrap_or_else(|| {
            folders.push(Folder {
                data: install.data_folder.clone(),
                stores: vec![],
                library: Library::new(&install.data_folder).with_bin(&bin),
                hud: Hud::new(&install.data_folder, state),
                running: false,
            });
            folders.len() - 1
        });
        let folder = &mut folders[at];
        if !folder.stores.contains(&install.store) {
            folder.stores.push(install.store);
        }
        if let Some(program) = install.program() {
            folder.hud.read_by(program);
        }
    }
    folders
}

impl Worker {
    fn new(home: PathBuf, find: Finder, newer: Newer, remote: Remote, report: Box<dyn Fn(Report) + Send>) -> Self {
        let config = Config::open(&home);
        let installs = find(&config.folders);
        let mut notice = Notice::default();
        let fleet = Fleet::open(&home).unwrap_or_else(|error| {
            // The file stays for the player to mend; this session starts from a copy that is empty.
            let _ = fs::rename(home.join("fleet.json"), home.join("fleet.broken.json"));
            notice = Notice { text: format!("{error} It was kept as fleet.broken.json."), bad: true, action: None };
            Fleet::open(&home).unwrap_or_else(|_| Fleet::open(&std::env::temp_dir().join("edup-shipyard")).expect("an empty fleet"))
        });
        let (link, status) = known(&config);
        Self {
            remote,
            report,
            fleet,
            journal: Journal::new(&installs),
            folders: group(&installs, &home),
            installs,
            aboard: None,
            pilot: config.commander.clone(),
            current: 0,
            bin: Bin::new(&home.join("bin")),
            undo: Vec::new(),
            notice,
            badge: Badge::default(),
            frontier: Frontier { link, status, error: String::new() },
            pending: None,
            found: Vec::new(),
            watched: false,
            config,
            home,
            find,
            newer,
            ask: Instant::now(),
            update: None,
        }
    }

    /// Lists the suit, the Nomad, the SRVs and the fighters before the player was in one. They leave the HUD alone until a theme is chosen.
    fn add_kinds(&mut self, fid: &str) -> bool {
        self.fleet.add_kinds(fid, &Slots { primary: Primary::Keep, combat: Mode::Same, analysis: Mode::Same })
    }

    fn run(mut self, receive: mpsc::Receiver<Command>) {
        let known: Vec<String> = self.config.commanders.keys().cloned().collect();
        if known.iter().fold(false, |new, fid| self.add_kinds(fid) | new) {
            self.save_fleet();
        }
        let events = self.journal.catch_up();
        self.events(events, true);
        self.tell();
        loop {
            // One pass for all that has piled up, then one report.
            let mut any = false;
            while let Ok(command) = receive.try_recv() {
                if matches!(command, Command::Quit) {
                    return;
                }
                any = true;
                self.command(command);
            }
            if any {
                self.tell();
            }
            let up_to = if self.pending.is_some() { Duration::from_secs(5) } else { Duration::MAX }.min(self.ask_for_update());
            let events = self.journal.wait(up_to, &self.remote.waker);
            let expired = self.pending.as_ref().is_some_and(frontier::Pending::expired);
            if expired {
                self.pending = None;
                self.frontier.link = Link::Off;
                self.frontier.error = "No answer came from the browser within five minutes. Link again.".into();
            }
            if !events.is_empty() || expired {
                self.events(events, false);
                self.tell();
            }
        }
    }

    /// Asks for a newer release when it is time to. Returns how long it is until the next time.
    fn ask_for_update(&mut self) -> Duration {
        if !self.config.updates {
            return Duration::MAX;
        }
        let now = Instant::now();
        if now >= self.ask {
            self.ask = now + ASK_AGAIN;
            let (remote, newer) = (self.remote.clone(), self.newer);
            std::thread::spawn(move || remote.send(Command::Newer(newer())));
        }
        self.ask - now
    }

    fn say(&mut self, text: impl Into<String>) {
        self.notice = Notice { text: text.into(), bad: false, action: None };
    }

    fn fail(&mut self, text: impl Into<String>) {
        self.notice = Notice { text: text.into(), bad: true, action: None };
    }

    /// As `fail`, for what went wrong after some files were replaced: these can still be put back.
    fn fail_in_part(&mut self, text: impl Into<String>) {
        let action = (!self.undo.is_empty()).then_some(Action::Undo);
        self.notice = Notice { text: text.into(), bad: true, action };
    }

    fn folder_of(&self, install: usize) -> usize {
        let Some(install) = self.installs.get(install) else { return 0 };
        self.folders.iter().position(|f| f.data == install.data_folder).unwrap_or(0)
    }

    // ---- the game ----

    fn events(&mut self, events: Vec<Event>, first: bool) {
        let mut save = false;
        for event in events {
            match event {
                Event::Commander { fid, name } => {
                    self.pilot.clone_from(&fid);
                    save |= self.add_kinds(&fid);
                    if self.config.commander != fid || self.config.commanders.get(&fid) != Some(&name) {
                        self.config.commanders.insert(fid.clone(), name);
                        self.config.commander = fid;
                        self.save_config();
                    }
                }
                Event::ShipSeen(ship) => save |= self.fleet.see(ship, &self.loaded_slots()),
                Event::ShipGone { fid, id } => save |= self.fleet.gone(&fid, id),
                Event::Game { install, running } => {
                    let folder = self.folder_of(install);
                    if let Some(f) = self.folders.get_mut(folder) {
                        f.running = running;
                    }
                    if running {
                        self.current = folder;
                    }
                }
                Event::Settings { .. } => self.compare(),
                Event::Vehicle { install, vehicle } => {
                    self.current = self.folder_of(install);
                    let fid = self.pilot.clone();
                    self.aboard = Some(Aboard { folder: self.current, fid: fid.clone(), vehicle: vehicle.clone() });
                    // A new vehicle takes over what is loaded, and so has nothing to change now. One that was taken off the list has.
                    let back = self.fleet.removed(&fid).any(|e| e.vehicle == vehicle);
                    let listed = self.fleet.ensure(&fid, &vehicle, &self.loaded_slots());
                    save |= listed;
                    let new = listed && !back;
                    // Without the game, only its next start could show a change: it brings its own event then.
                    if !new && (!first || self.folders.get(self.current).is_some_and(|f| f.running)) {
                        self.dress();
                    }
                }
            }
        }
        if save {
            self.save_fleet();
        }
    }

    /// Puts the theme of the vehicle the player is in on.
    fn dress(&mut self) {
        let Some(Aboard { folder, fid, vehicle }) = self.aboard.clone() else { return };
        let Some(slots) = self.fleet.slots(&fid, &vehicle).cloned() else { return };
        self.lend(folder, &slots);
        let name = self.vehicle_name(&fid, &vehicle);
        let Some(f) = self.folders.get_mut(folder) else { return };
        match f.hud.apply(&slots, &f.library, f.running) {
            Err(error) => self.fail(error),
            Ok(done) => {
                if let Some(missing) = done.missing.first() {
                    self.fail(format!("The theme {missing} is not in any install, so {name} keeps what was loaded."));
                } else if let Some(kept) = done.kept_edits.first() {
                    self.say(format!("Your changes in the game's menu were saved as the theme {kept}."));
                } else if let Primary::Theme(theme) = &slots.primary {
                    self.say(format!("{theme} is loaded for {name}."));
                } else {
                    self.say(format!("The HUD stays as it is for {name}."));
                }
            }
        }
    }

    /// Copies themes the slots need and only another install has. Nothing is ever replaced by this.
    fn lend(&mut self, folder: usize, slots: &Slots) {
        let mut wanted = BTreeSet::new();
        if let Primary::Theme(name) = &slots.primary {
            wanted.insert(name.clone());
            for mode in [&slots.combat, &slots.analysis] {
                if let Mode::Theme(name) = mode {
                    wanted.insert(name.clone());
                }
            }
        }
        for name in wanted {
            if self.folders.get(folder).is_none_or(|f| f.library.find(&name).is_some()) {
                continue;
            }
            let newest =
                self.folders.iter().flat_map(|f| f.library.list()).filter(|e| e.theme.is_ok() && e.name.eq_ignore_ascii_case(&name)).max_by_key(|e| e.modified);
            if let Some(entry) = newest {
                self.folders[folder].library.import(&[entry.path], false);
            }
        }
    }

    /// The settings changed: by the player in the game's menu, or by this program.
    fn compare(&mut self) {
        let Some(Aboard { folder, fid, vehicle }) = &self.aboard else { return };
        let (Some(f), Some(slots)) = (self.folders.get(*folder), self.fleet.slots(fid, vehicle)) else { return };
        let (loaded, name) = (f.hud.loaded(), self.vehicle_name(fid, vehicle));
        let Primary::Theme(wanted) = &slots.primary else { return };
        match loaded.primary {
            shipyard_hud::Name { name: Some(now), edited: false } if !now.eq_ignore_ascii_case(wanted) => {
                self.notice = Notice { text: format!("{now} was loaded in the game. {name} is set to {wanted}."), bad: false, action: Some(Action::Adopt) };
            }
            _ if self.notice.action == Some(Action::Adopt) => self.say(""),
            _ => {}
        }
    }

    /// What is loaded now, as a new vehicle takes it over. A look without a theme's name can only be left alone.
    fn loaded_slots(&self) -> Slots {
        let keep = Slots { primary: Primary::Keep, combat: Mode::Same, analysis: Mode::Same };
        let Some(f) = self.folders.get(self.current) else { return keep };
        let known = |name: &shipyard_hud::Name| name.name.clone().filter(|n| !name.edited && f.library.find(n).is_some());
        let Loaded { primary, combat, analysis, .. } = f.hud.loaded();
        let Some(primary) = known(&primary) else { return keep };
        let mode = |look: Option<shipyard_hud::Name>| match look {
            None => Some(Mode::Same),
            Some(name) => known(&name).map(Mode::Theme),
        };
        match (mode(combat), mode(analysis)) {
            (Some(combat), Some(analysis)) => Slots { primary: Primary::Theme(primary), combat, analysis },
            _ => keep,
        }
    }

    fn vehicle_name(&self, fid: &str, vehicle: &Vehicle) -> String {
        let list = self.fleet.list(fid);
        let ship = list.iter().find(|e| e.vehicle == *vehicle).and_then(|e| e.ship.as_ref());
        match ship.filter(|s| !s.name.trim().is_empty()) {
            Some(ship) => ship.name.trim().to_owned(),
            None => format!("your {}", title(vehicle)).replace("your On foot", "your suit"),
        }
    }

    // ---- the window ----

    fn command(&mut self, command: Command) {
        match command {
            Command::Watched(on) => {
                self.watched = on;
            }
            Command::Commander(fid) => self.config.commander = fid,
            Command::Save(all) => {
                let fid = self.config.commander.clone();
                let n = all.len();
                let mut here = false;
                for (vehicle, slots) in all {
                    here |= self.aboard.as_ref().is_some_and(|a| a.fid == fid && a.vehicle == vehicle);
                    self.fleet.set_slots(&fid, &vehicle, slots);
                }
                self.say(format!("Saved {}.", count(n, "vehicle", "vehicles")));
                if self.save_fleet() && here {
                    self.dress();
                }
            }
            Command::Remove(vehicle) => {
                let name = self.vehicle_name(&self.config.commander, &vehicle);
                if self.fleet.remove(&self.config.commander, &vehicle) && self.save_fleet() {
                    self.say(format!("Removed {name}. It comes back when you board it again."));
                }
            }
            Command::Act(Action::Undo) => {
                let mut items = std::mem::take(&mut self.undo);
                let all = items.len();
                let mut failed = None;
                items.reverse();
                items.retain(|item| match self.bin.restore(item) {
                    Ok(()) => false,
                    Err(error) => {
                        failed = Some(error);
                        true
                    }
                });
                let done = all - items.len();
                // What could not be put back can be tried again.
                self.undo = items.into_iter().rev().collect();
                match failed {
                    None => self.say(format!("Put back {}.", count(done, "theme", "themes"))),
                    Some(error) => self.fail_in_part(error),
                }
                self.dress_again();
            }
            Command::Act(Action::Adopt) => {
                if let Some(Aboard { fid, vehicle, .. }) = self.aboard.clone() {
                    let slots = self.loaded_slots();
                    self.fleet.set_slots(&fid, &vehicle, slots);
                    if self.save_fleet() {
                        self.dress();
                    }
                }
            }
            Command::Options { start_in_tray, to_tray, updates } => {
                (self.config.start_in_tray, self.config.to_tray) = (start_in_tray, to_tray);
                if updates != self.config.updates {
                    self.config.updates = updates;
                    self.ask = Instant::now();
                    self.update = None;
                }
                self.save_config();
            }
            Command::UpdateSeen => {
                if let Some(version) = self.update.clone().filter(|v| *v != self.config.update_seen) {
                    self.config.update_seen = version;
                    self.save_config();
                }
            }
            // It may have been switched off while the question was on its way.
            Command::Newer(Ok(version)) => self.update = version.filter(|_| self.config.updates),
            // Often there is just no network yet. What was known before stays.
            Command::Newer(Err(_)) => self.ask = Instant::now() + ASK_AFTER_FAILURE,
            // The system's dialog lends a Flatpak only the chosen folder, and the themes are in another one.
            Command::Folder(_, Some(path)) if shipyard_game::in_flatpak() && (path.starts_with("/run/user") || path.starts_with("/run/flatpak")) => self.fail(format!(
                "This Flatpak may not read that folder. Allow it in a terminal with “flatpak override --user --filesystem=FOLDER {}”, and start the program again.",
                shipyard_game::APP_ID
            )),
            Command::Folder(store, path) => match path.map(|p| shipyard_game::check_game_folder(&p)).transpose() {
                Err(error) => self.fail(error),
                Ok(path) => {
                    match path {
                        Some(path) => self.config.folders.insert(store, path),
                        None => self.config.folders.remove(&store),
                    };
                    self.save_config();
                    self.installs = (self.find)(&self.config.folders);
                    self.folders = group(&self.installs, &self.home);
                    self.journal = Journal::new(&self.installs);
                    (self.aboard, self.current) = (None, 0);
                    let events = self.journal.catch_up();
                    self.events(events, true);
                }
            },
            Command::Sync | Command::Import(..) | Command::Rename(..) | Command::Export(..) | Command::Delete(..) => self.manage(command),
            Command::OpenEdhm(paths) => {
                (self.report)(Report::Conversion(Conversion { busy: true, ..Conversion::default() }));
                self.found.clear();
                let remote = self.remote.clone();
                std::thread::spawn(move || {
                    let name = paths.first().and_then(|p| p.file_name()).unwrap_or_default().to_string_lossy().into_owned();
                    let mut found = Vec::new();
                    let mut error = String::new();
                    for path in &paths {
                        match shipyard_edhm::open(path) {
                            Ok(mut themes) => found.append(&mut themes),
                            Err(e) => error = e,
                        }
                    }
                    let source = if paths.len() > 1 { format!("{name} and {} more", paths.len() - 1) } else { name };
                    remote.send(Command::Opened(source, if found.is_empty() { Err(error) } else { Ok(found) }));
                });
            }
            Command::Opened(source, result) => {
                let mut state = Conversion { source, ..Conversion::default() };
                match result {
                    Err(error) => state.error = error,
                    Ok(found) => {
                        self.found = found;
                        state.found = self.found_themes();
                    }
                }
                (self.report)(Report::Conversion(state));
            }
            Command::CloseEdhm => {
                self.found = Vec::new();
                (self.report)(Report::Conversion(Conversion::default()));
            }
            Command::Convert(which, name, target) => self.convert(&which, name, target),
            Command::Link => {
                self.frontier.error.clear();
                self.frontier.link = Link::Working;
                let (remote, home) = (self.remote.clone(), self.home.clone());
                std::thread::spawn(move || {
                    let begun = frontier::Client::new(&home).begin();
                    remote.send(Command::Linking(begun));
                });
            }
            Command::Linking(Ok(pending)) => {
                self.frontier.link = Link::Waiting(pending.url().to_owned());
                (self.report)(Report::Browser(pending.url().to_owned()));
                self.pending = Some(pending);
            }
            Command::Linking(Err(error)) => (self.frontier.link, self.frontier.error) = (Link::Off, error),
            Command::Callback(url) => {
                // Any page or program can open such a link; only the answer to this login ends the wait for it.
                if let Some(pending) = self.pending.take_if(|p| p.answers(&url)) {
                    self.frontier.link = Link::Working;
                    let (remote, home) = (self.remote.clone(), self.home.clone());
                    std::thread::spawn(move || {
                        let client = frontier::Client::new(&home);
                        let fleet = client.finish(pending, &url).and_then(|_| client.refresh());
                        remote.send(Command::Fleet(fleet, client.status()));
                    });
                }
            }
            Command::CancelLink => {
                if let Some(pending) = self.pending.take() {
                    pending.cancel();
                }
                self.frontier.link = Link::Off;
            }
            Command::Refresh => {
                self.frontier.error.clear();
                self.frontier.link = Link::Working;
                let (remote, home) = (self.remote.clone(), self.home.clone());
                std::thread::spawn(move || {
                    let client = frontier::Client::new(&home);
                    let fleet = client.refresh();
                    remote.send(Command::Fleet(fleet, client.status()));
                });
            }
            Command::Fleet(result, status) => {
                match result {
                    Err(error) => self.frontier.error = error,
                    Ok(profile) => self.load_fleet(profile),
                }
                if let Ok(status) = status {
                    self.config.frontier = status;
                    self.save_config();
                }
                (self.frontier.link, self.frontier.status) = known(&self.config);
            }
            Command::Unlink => {
                self.frontier.link = Link::Working;
                let (remote, home) = (self.remote.clone(), self.home.clone());
                std::thread::spawn(move || remote.send(Command::Unlinked(frontier::Client::new(&home).unlink())));
            }
            Command::Unlinked(result) => match result {
                Ok(()) => {
                    self.frontier = Frontier::default();
                    self.config.frontier = frontier::Status::default();
                    self.save_config();
                }
                Err(error) => (self.frontier.link, self.frontier.error) = (Link::On, error),
            },
            Command::Quit => {}
        }
    }

    /// Frontier's own ID of the commander is not always in the profile; the journal's names say whose fleet it is then.
    fn load_fleet(&mut self, profile: frontier::Profile) {
        let named = |name: &str| self.config.commanders.iter().find(|(_, n)| n.eq_ignore_ascii_case(name)).map(|(fid, _)| fid.clone());
        let Some(fid) = named(&profile.commander).or(profile.fid.clone()) else {
            self.frontier.error = format!("Start the game once as CMDR {}, then refresh.", profile.commander);
            return;
        };
        self.config.commanders.entry(fid.clone()).or_insert_with(|| profile.commander.clone());
        if self.config.commander.is_empty() {
            self.config.commander = fid.clone();
        }
        self.save_config();
        let ships: Vec<Ship> = profile.ships;
        let loaded = self.loaded_slots();
        self.fleet.merge_frontier(&fid, &ships, &loaded);
        self.add_kinds(&fid);
        if self.save_fleet() {
            self.say(format!("{} loaded from Frontier.", count(ships.len(), "ship", "ships")));
        }
    }

    fn found_themes(&self) -> Vec<EdhmTheme> {
        self.found
            .iter()
            .map(|f| EdhmTheme {
                name: f.name.clone(),
                note: match &f.author {
                    Some(author) => format!("By {author}. Colour matrix: {}.", f.matrix),
                    None => format!("Colour matrix: {}.", f.matrix),
                },
            })
            .collect()
    }

    fn convert(&mut self, which: &[usize], name: Option<String>, target: Option<usize>) {
        let mut state = Conversion { source: String::new(), found: self.found_themes(), ..Conversion::default() };
        let result = self.convert_to(which, name, target);
        match result {
            Ok(done) => state.done = Some(done),
            Err(error) => {
                self.fail(error);
            }
        }
        (self.report)(Report::Conversion(state));
    }

    fn convert_to(&mut self, which: &[usize], name: Option<String>, target: Option<usize>) -> Result<Done, String> {
        if let Some(name) = &name
            && !shipyard_hud::valid_name(name)
        {
            return Err(format!("A theme cannot be named {name:?}. Leave out \\ / : * ? \" < > | and the names of the built-in themes."));
        }
        let temporary = tempfile::tempdir().map_err(|e| format!("No temporary folder could be made: {e}"))?;
        let (mut files, mut lines, mut failed) = (Vec::new(), Vec::new(), Vec::new());
        let (mut swatches, mut first) = (Swatches::default(), String::new());
        for found in which.iter().filter_map(|&i| self.found.get(i)) {
            let mut found = found.clone();
            if let Some(name) = &name {
                found.name.clone_from(name);
            }
            let made = match shipyard_edhm::convert(&found) {
                Ok(made) => made,
                Err(error) => {
                    failed.push((3, found.name.clone(), error));
                    continue;
                }
            };
            let title = name.clone().unwrap_or(made.name);
            let path = temporary.path().join(format!("{title}.json"));
            fs::write(&path, &made.json).map_err(|e| format!("{title} could not be written: {e}"))?;
            if files.is_empty() {
                swatches = shipyard_hud::Theme::read(&path)?.swatches();
                first.clone_from(&title);
            }
            files.push(path);
            if which.len() > 1 {
                let r = &made.report;
                lines.push((1, title, format!("{} carried over, {} adjusted, {} left out", r.carried.len(), r.adjusted.len(), r.left.len())));
            } else {
                for (kind, part, text) in
                    [(1, &made.report.carried, "carried over"), (2, &made.report.adjusted, "adjusted"), (3, &made.report.left, "left out")]
                {
                    if !part.is_empty() {
                        lines.push((0, format!("{} {text}", part.len()), String::new()));
                        lines.extend(part.iter().map(|l| (kind, l.what.clone(), l.note.clone())));
                    }
                }
            }
        }
        if files.is_empty() {
            return Err(failed.pop().map_or("Choose at least one theme.".into(), |f| f.2));
        }
        self.undo.clear();
        let (mut places, mut refused) = (Vec::new(), Vec::new());
        for (i, folder) in self.folders.iter().enumerate().filter(|(i, _)| target.is_none_or(|t| t == *i)) {
            let report = folder.library.import(&files, true);
            if report.refused.len() < files.len() {
                places.push(self.title(i));
            }
            let place = self.title(i);
            refused.extend(report.refused.into_iter().map(|(name, reason)| (3, format!("{name}, not saved to {place}"), reason)));
            self.undo.extend(report.backups);
        }
        if places.is_empty() {
            return Err(refused.pop().map_or("There is no install to save to.".into(), |r| format!("{}: {}", r.1, r.2)));
        }
        let whom = if places.len() > 1 && places.len() == self.folders.len() {
            "all installs".into()
        } else {
            list(&places.iter().map(String::as_str).collect::<Vec<_>>())
        };
        lines.extend(failed);
        lines.extend(refused);
        self.say("");
        if !self.undo.is_empty() {
            self.notice = Notice { text: "An older version of the same name was replaced.".into(), bad: false, action: Some(Action::Undo) };
        }
        let what = if files.len() == 1 { first } else { format!("{} themes", files.len()) };
        let done = Done { text: format!("Converted {what} and saved to {whom}."), swatches, lines };
        // The theme may be the one that is on.
        self.dress_again();
        Ok(done)
    }

    /// After a change of theme files: what is on is put on again if its file is now another.
    fn dress_again(&mut self) {
        let notice = self.notice.clone();
        if self.aboard.as_ref().and_then(|a| self.folders.get(a.folder)).is_some_and(|f| f.running) {
            self.dress();
            if !self.notice.bad || notice.action.is_some() {
                self.notice = notice;
            }
        }
    }

    fn title(&self, folder: usize) -> String {
        self.folders.get(folder).map(|f| list(&f.stores.iter().map(|s| store_name(*s)).collect::<Vec<_>>())).unwrap_or_default()
    }

    /// The Theme Manager's own commands.
    fn manage(&mut self, command: Command) {
        let undo = |n: &str| Notice { text: n.into(), bad: false, action: Some(Action::Undo) };
        match command {
            Command::Sync => {
                let libraries: Vec<&Library> = self.folders.iter().map(|f| &f.library).collect();
                let plan = plan_sync(&libraries);
                let done = run_sync(&plan, &libraries, &self.bin);
                let mut text = match (done.copied, plan.conflicts.len()) {
                    (0, 0) => "All installs already have the newest themes.".to_owned(),
                    (n, _) => format!("Copied {}.", count(n, "theme", "themes")),
                };
                if !plan.conflicts.is_empty() {
                    let names: Vec<&str> = plan.conflicts.iter().map(String::as_str).collect();
                    text += &format!(" Left alone, as both versions are equally new: {}.", list(&names));
                }
                self.notice = undo(&text);
                if done.backups.is_empty() {
                    self.notice.action = None;
                }
                self.undo = done.backups;
                if let Some(error) = done.errors.into_iter().next() {
                    self.fail_in_part(error);
                }
                self.dress_again();
            }
            Command::Import(folder, files) => {
                let (to, Some(f)) = (self.title(folder), self.folders.get(folder)) else { return };
                let done = f.library.import(&files, true);
                let n = done.added.len() + done.replaced.len();
                self.undo = done.backups;
                self.notice = undo(&match (n, done.unchanged.len()) {
                    (0, 0) => "No theme was found there.".to_owned(),
                    (0, _) => format!("{to} has these already."),
                    _ => format!("Imported {} to {to}.", count(n, "theme", "themes")),
                });
                if self.undo.is_empty() {
                    self.notice.action = None;
                }
                if let Some((name, reason)) = done.refused.first() {
                    self.fail_in_part(format!("{name} was not imported: {reason}"));
                }
                self.dress_again();
            }
            Command::Rename(folder, from, to) => {
                let to = to.trim().to_owned();
                let Some(f) = self.folders.get(folder).filter(|_| from != to) else { return };
                if let Err(error) = f.library.rename(&from, &to) {
                    return self.fail(error);
                }
                // Ships that had it have it still, if no other install keeps the old name.
                if !self.folders.iter().any(|f| f.library.find(&from).is_some()) {
                    self.follow(&from, &to);
                }
                self.say(format!("Renamed {from} to {to}."));
                self.dress_again();
            }
            Command::Export(folder, name, to) => {
                let Some(f) = self.folders.get(folder) else { return };
                match f.library.export(&name, &to) {
                    Ok(()) => self.say(format!("Exported {name} to {}.", to.display())),
                    Err(error) => self.fail(error),
                }
            }
            Command::Delete(folder, name) => {
                let Some(f) = self.folders.get(folder) else { return };
                match f.library.delete(&name, &self.bin) {
                    Ok(item) => {
                        self.undo = vec![item];
                        let used = self.users(&name);
                        let more = if used == 0 { String::new() } else { format!(" {} set to it.", count(used, "vehicle is", "vehicles are")) };
                        self.notice = undo(&format!("Deleted {name} from {}.{more}", self.title(folder)));
                    }
                    Err(error) => self.fail(error),
                }
            }
            _ => {}
        }
    }

    fn users(&self, name: &str) -> usize {
        let is = |theme: &str| theme.eq_ignore_ascii_case(name);
        self.fleet
            .list(&self.config.commander)
            .iter()
            .filter(|e| {
                matches!(&e.slots.primary, Primary::Theme(t) if is(t))
                    || [&e.slots.combat, &e.slots.analysis].iter().any(|m| matches!(m, Mode::Theme(t) if is(t)))
            })
            .count()
    }

    fn follow(&mut self, from: &str, to: &str) {
        let commanders: Vec<String> = self.fleet.commanders().map(str::to_owned).collect();
        for fid in commanders {
            let entries: Vec<Entry<Slots>> = self.fleet.list(&fid).into_iter().cloned().collect();
            for entry in entries {
                let mut slots = entry.slots.clone();
                if let Primary::Theme(t) = &mut slots.primary
                    && t.eq_ignore_ascii_case(from)
                {
                    to.clone_into(t);
                }
                for mode in [&mut slots.combat, &mut slots.analysis] {
                    if let Mode::Theme(t) = mode
                        && t.eq_ignore_ascii_case(from)
                    {
                        to.clone_into(t);
                    }
                }
                if slots != entry.slots {
                    self.fleet.set_slots(&fid, &entry.vehicle, slots);
                }
            }
        }
        self.save_fleet();
    }

    fn save_fleet(&mut self) -> bool {
        self.fleet.save().map_err(|error| self.fail(error)).is_ok()
    }

    fn save_config(&mut self) {
        if let Err(error) = self.config.save(&self.home) {
            self.fail(error);
        }
    }

    // ---- telling ----

    fn tell(&mut self) {
        let loaded = self.folders.get(self.current).map(|f| f.hud.loaded()).unwrap_or_default();
        let swatches = if self.folders.is_empty() { builtin()[0].swatches() } else { loaded.swatches };
        let theme = loaded.primary.name.unwrap_or_else(|| if loaded.primary.edited { "Your own HUD".into() } else { "Stock Orange".into() });
        let text = match &self.aboard {
            Some(a) => format!("{}: {theme}", title(&a.vehicle)),
            None => theme,
        };
        let update = self.update.clone().map(|version| Update { seen: version == self.config.update_seen, version });
        let badge = Badge { cockpit: swatches.cockpit, text, update };
        if badge != self.badge {
            self.badge = badge.clone();
            (self.report)(Report::Badge(badge));
        }
        if self.watched {
            let view = self.view(swatches);
            (self.report)(Report::View(Box::new(view)));
        }
    }

    fn view(&self, loaded: Swatches) -> View {
        let place = |store| {
            let install = self.installs.iter().find(|i| i.store == store);
            Place {
                store,
                path: install.and_then(|i| i.game_folder.clone()).or_else(|| self.config.folders.get(&store).cloned()),
                manual: self.config.folders.contains_key(&store),
                has_dll: install.is_some_and(|i| i.has_dll),
            }
        };
        View {
            commanders: self.config.commanders.clone().into_iter().collect(),
            commander: self.config.commander.clone(),
            vehicles: self
                .fleet
                .list(&self.config.commander)
                .into_iter()
                .map(|e| {
                    let own = |of: fn(&Ship) -> &str| e.ship.as_ref().map_or("", of).trim().to_owned();
                    Listed {
                        vehicle: e.vehicle.clone(),
                        model: match &e.vehicle {
                            Vehicle::Ship { model, .. } | Vehicle::Kind(model) => model.clone(),
                        },
                        title: title(&e.vehicle),
                        name: own(|s| &s.name),
                        ident: own(|s| &s.ident),
                        slots: e.slots.clone(),
                    }
                })
                .collect(),
            aboard: self.aboard.as_ref().filter(|a| a.fid == self.config.commander).map(|a| a.vehicle.clone()),
            groups: (0..self.folders.len())
                .map(|i| Group {
                    title: self.title(i),
                    themes: self.folders[i]
                        .library
                        .list()
                        .into_iter()
                        .map(|e| ThemeFile {
                            name: e.name,
                            author: e.theme.as_ref().ok().and_then(|t| t.author.clone()),
                            modified: e.modified,
                            swatches: e.theme.map(|t| t.swatches()),
                        })
                        .collect(),
                })
                .collect(),
            loaded,
            places: [Store::Frontier, Store::Steam, Store::Epic].map(place).into(),
            config: self.config.clone(),
            notice: self.notice.clone(),
            frontier: self.frontier.clone(),
        }
    }
}

fn title(vehicle: &Vehicle) -> String {
    match vehicle {
        Vehicle::Ship { model, .. } | Vehicle::Kind(model) => shipyard_game::model_name(model).into_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        io::Write,
        time::{Duration, Instant},
    };

    struct Game {
        root: tempfile::TempDir,
        journal: PathBuf,
        reports: mpsc::Receiver<Report>,
        remote: Remote,
    }

    const THEME: &str = r#"{ "version": 2, "theme": true, "params": { "PALETTE": { "h": 0.5, "s": 1, "v": 1, "a": 1 } } }"#;

    fn install(root: &Path, store: Store, folder: &str) -> Install {
        Install {
            store,
            game_folder: Some(root.join(folder).join("game")),
            data_folder: root.join(folder).join("data"),
            journal_folder: root.join(folder).join("journal"),
            detected: true,
            has_dll: true,
        }
    }

    impl Game {
        fn new(stores: &'static [(Store, &'static str)]) -> Self {
            Self::with(stores, || Ok(None))
        }

        fn with(stores: &'static [(Store, &'static str)], newer: Newer) -> Self {
            let root = tempfile::tempdir().unwrap();
            // A row that the settings have, whatever its name is in this version.
            let schema: serde_json::Value = serde_json::from_str(include_str!("../../crates/shipyard-hud/data/schema.json")).unwrap();
            let rows = schema["rows"].as_array().or(schema.as_array()).unwrap();
            let row = rows.iter().find(|r| r["kind"] == "palette").unwrap()["key"].as_str().unwrap();
            for (_, folder) in stores {
                for part in ["game", "data/hud-presets", "journal"] {
                    fs::create_dir_all(root.path().join(folder).join(part)).unwrap();
                }
            }
            let first = root.path().join(stores[0].1);
            for (i, name) in ["Dawn", "Dusk", "Noon"].iter().enumerate() {
                let text = THEME.replace("PALETTE", row).replace("0.5", &format!("0.{}", i + 2));
                fs::write(first.join(format!("data/hud-presets/{name}.json")), text).unwrap();
            }
            let journal = first.join("journal/Journal.3312-01-01T100000.01.log");
            fs::write(
                &journal,
                concat!(
                    r#"{"timestamp":"3312-01-01T10:00:00Z","event":"Fileheader","part":1,"language":"English/UK","Odyssey":true}"#,
                    "\n",
                    r#"{"timestamp":"3312-01-01T10:00:01Z","event":"Commander","FID":"F1","Name":"Example"}"#,
                    "\n",
                    r#"{"timestamp":"3312-01-01T10:00:02Z","event":"LoadGame","FID":"F1","Commander":"Example","Ship":"Python_NX","ShipID":7,"ShipName":"One","ShipIdent":"ONE-1"}"#,
                    "\n",
                    r#"{"timestamp":"3312-01-01T10:00:03Z","event":"Loadout","Ship":"python_nx","ShipID":7,"ShipName":"One","ShipIdent":"ONE-1","Modules":[]}"#,
                    "\n"
                ),
            )
            .unwrap();
            let (send, reports) = mpsc::channel();
            let at = root.path().to_owned();
            let find = move |_: &BTreeMap<Store, PathBuf>| stores.iter().map(|&(store, folder)| install(&at, store, folder)).collect();
            let remote = start_with(root.path().join("home"), Box::new(find), newer, move |report| drop(send.send(report)));
            remote.send(Command::Watched(true));
            Self { root, journal, reports, remote }
        }

        fn write(&self, line: &str) {
            let mut file = fs::OpenOptions::new().append(true).open(&self.journal).unwrap();
            writeln!(file, r#"{{"timestamp":"3312-01-01T10:10:00Z",{line}}}"#).unwrap();
        }

        fn view(&self, what: &str, until: impl Fn(&View) -> bool) -> View {
            let end = Instant::now() + Duration::from_secs(10);
            loop {
                match self.reports.recv_timeout(end.saturating_duration_since(Instant::now())) {
                    Ok(Report::View(view)) if until(&view) => return *view,
                    Ok(_) => {}
                    Err(_) => panic!("not seen: {what}"),
                }
            }
        }

        fn badge(&self, what: &str, until: impl Fn(&Badge) -> bool) -> Badge {
            let end = Instant::now() + Duration::from_secs(10);
            loop {
                match self.reports.recv_timeout(end.saturating_duration_since(Instant::now())) {
                    Ok(Report::Badge(badge)) if until(&badge) => return badge,
                    Ok(_) => {}
                    Err(_) => panic!("not seen: {what}"),
                }
            }
        }

        fn loaded(&self, folder: &str) -> serde_json::Value {
            let text = fs::read(self.root.path().join(folder).join("data/hud-custom.json")).unwrap_or_default();
            serde_json::from_slice(&text).unwrap_or_default()
        }

        fn wait_for(&self, folder: &str, theme: &str) -> Duration {
            let start = Instant::now();
            while self.loaded(folder)["preset"]["name"] != theme {
                if start.elapsed() > Duration::from_secs(10) {
                    let last = self.reports.try_iter().filter_map(|r| if let Report::View(v) = r { Some(v.notice.text) } else { None }).last();
                    panic!("{theme} was not loaded. The program said last: {last:?}");
                }
                std::thread::sleep(Duration::from_millis(2));
            }
            start.elapsed()
        }
    }

    impl Game {
        /// Another commander logs in, in a new session.
        fn log_in(&self, folder: &str, part: u32, fid: &str, ship: &str) {
            let path = self.root.path().join(folder).join(format!("journal/Journal.3312-01-01T1{part}0000.01.log"));
            fs::write(
                path,
                format!(
                    "{{\"timestamp\":\"3312-01-01T11:00:00Z\",\"event\":\"Fileheader\",\"part\":1}}\n{{\"timestamp\":\"3312-01-01T11:00:01Z\",\"event\":\"Commander\",\"FID\":\"{fid}\",\"Name\":\"Pilot {fid}\"}}\n{{\"timestamp\":\"3312-01-01T11:00:02Z\",\"event\":\"LoadGame\",\"FID\":\"{fid}\",\"Commander\":\"Pilot {fid}\",\"Ship\":\"{ship}\",\"ShipID\":7,\"ShipName\":\"\",\"ShipIdent\":\"\"}}\n"
                ),
            )
            .unwrap();
        }
    }

    impl Drop for Game {
        fn drop(&mut self) {
            self.remote.send(Command::Quit);
        }
    }

    fn theme(primary: &str, combat: Option<&str>) -> Slots {
        Slots { primary: Primary::Theme(primary.into()), combat: combat.map_or(Mode::Same, |t| Mode::Theme(t.into())), analysis: Mode::Same }
    }

    fn ship(id: u64, model: &str) -> Vehicle {
        Vehicle::Ship { id, model: model.into() }
    }

    #[test]
    fn a_ship_change_brings_its_theme() {
        let game = Game::new(&[(Store::Steam, "a")]);
        let one = ship(7, "python_nx");
        let view = game.view("the first ship", |v| v.aboard == Some(one.clone()));
        // The suit, the Nomad, the SRVs and the fighters are there from the start, and leave the HUD alone.
        assert_eq!(view.vehicles.len(), 1 + shipyard_game::KINDS.len());
        assert!(view.vehicles[1..].iter().all(|v| matches!(v.vehicle, Vehicle::Kind(_)) && v.slots.primary == Primary::Keep));
        assert_eq!((view.vehicles[0].name.as_str(), view.vehicles[0].ident.as_str()), ("One", "ONE-1"));
        // Nothing with a name is loaded, so there is nothing to take over.
        assert_eq!(view.vehicles[0].slots.primary, Primary::Keep);

        game.remote.send(Command::Save(vec![(one.clone(), theme("Dawn", Some("Noon")))]));
        game.wait_for("a", "Dawn");
        assert_eq!(game.loaded("a")["combat"]["name"], "Noon");

        // A new ship takes over what is loaded.
        game.write(r#""event":"ShipyardNew","ShipType":"cutter","ShipType_Localised":"Imperial Cutter","NewShipID":9"#);
        game.write(r#""event":"Loadout","Ship":"cutter","ShipID":9,"ShipName":"Two","ShipIdent":"TWO-2","Modules":[]"#);
        let two = ship(9, "cutter");
        let view = game.view("the second ship", |v| v.aboard == Some(two.clone()));
        let listed = view.vehicles.iter().find(|v| v.vehicle == two).unwrap();
        assert_eq!(listed.slots, theme("Dawn", Some("Noon")));

        game.remote.send(Command::Save(vec![(two.clone(), theme("Dusk", None))]));
        game.wait_for("a", "Dusk");
        game.write(r#""event":"ShipyardSwap","ShipType":"python_nx","ShipID":7,"StoreOldShip":"cutter","StoreShipID":9"#);
        let took = game.wait_for("a", "Dawn");
        println!("from the journal's line to the theme: {took:?}");
        assert!(took < Duration::from_millis(1500), "{took:?}");
    }

    #[test]
    fn a_vehicle_is_added_and_named() {
        let game = Game::new(&[(Store::Epic, "a")]);
        game.view("the ship", |v| v.aboard.is_some());
        game.write(r#""event":"LaunchSRV","SRVType":"mev_rhino","SRVType_Localised":"Rhino","Loadout":"default","ID":12,"PlayerControlled":true"#);
        let view = game.view("the Rhino", |v| v.aboard == Some(Vehicle::Kind("mev_rhino".into())));
        assert!(view.vehicles.iter().any(|v| v.title.contains("Rhino")), "{:?}", view.vehicles.iter().map(|v| &v.title).collect::<Vec<_>>());
    }

    #[test]
    fn the_theme_of_the_nomad_loads_at_its_launch() {
        let game = Game::new(&[(Store::Steam, "a")]);
        let nomad = Vehicle::Kind("lander01".into());
        let one = ship(7, "python_nx");
        let view = game.view("the ship", |v| v.aboard == Some(one.clone()));
        assert!(view.vehicles.iter().any(|v| v.vehicle == nomad && v.title == "Nomad"));
        game.remote.send(Command::Save(vec![(one, theme("Noon", None)), (nomad, theme("Dusk", None))]));
        game.wait_for("a", "Noon");
        game.write(r#""event":"LaunchVessel","VesselType":"lander01","VesselType_Localised":"Nomad","Loadout":"base","ID":44,"PlayerControlled":true"#);
        game.wait_for("a", "Dusk");
        game.write(r#""event":"DockSRV","SRVType":"lander01","SRVType_Localised":"Nomad","ID":44"#);
        game.wait_for("a", "Noon");
        game.write(r#""event":"LaunchVessel","VesselType":"lander01","VesselType_Localised":"Nomad","Loadout":"base","ID":44,"PlayerControlled":true"#);
        game.wait_for("a", "Dusk");
    }

    #[test]
    fn a_theme_of_another_install_is_lent() {
        let game = Game::new(&[(Store::Steam, "a"), (Store::Epic, "b")]);
        let one = ship(7, "python_nx");
        game.view("the ship", |v| v.aboard == Some(one.clone()));
        let from = game.root.path().join("a/data/hud-presets/Noon.json");
        let to = game.root.path().join("b/data/hud-presets/Midnight.json");
        fs::rename(from, to).unwrap();
        game.remote.send(Command::Save(vec![(one, theme("Midnight", None))]));
        game.wait_for("a", "Midnight");
        assert!(game.root.path().join("a/data/hud-presets/Midnight.json").exists());
    }

    #[test]
    fn a_renamed_theme_stays_with_its_ships_and_a_deleted_one_comes_back() {
        let game = Game::new(&[(Store::Steam, "a")]);
        let one = ship(7, "python_nx");
        game.view("the ship", |v| v.aboard == Some(one.clone()));
        game.remote.send(Command::Save(vec![(one, theme("Dawn", Some("Dawn")))]));
        game.wait_for("a", "Dawn");
        game.remote.send(Command::Rename(0, "Dawn".into(), "First light".into()));
        let view = game.view("the new name", |v| v.vehicles[0].slots == theme("First light", Some("First light")));
        assert!(view.groups[0].themes.iter().any(|t| t.name == "First light"));
        game.remote.send(Command::Delete(0, "Dusk".into()));
        let view = game.view("the deletion", |v| v.notice.action == Some(Action::Undo));
        assert!(!view.groups[0].themes.iter().any(|t| t.name == "Dusk"));
        game.remote.send(Command::Act(Action::Undo));
        game.view("the theme again", |v| v.groups[0].themes.iter().any(|t| t.name == "Dusk"));
    }

    #[test]
    fn a_theme_loaded_in_the_game_is_offered() {
        let game = Game::new(&[(Store::Steam, "a")]);
        let one = ship(7, "python_nx");
        game.view("the ship", |v| v.aboard == Some(one.clone()));
        game.remote.send(Command::Save(vec![(one.clone(), theme("Dusk", None))]));
        game.wait_for("a", "Dusk");
        let dusk = fs::read(game.root.path().join("a/data/hud-custom.json")).unwrap();
        game.remote.send(Command::Save(vec![(one, theme("Dawn", None))]));
        game.wait_for("a", "Dawn");
        // The game's own menu writes the file anew.
        fs::write(game.root.path().join("a/data/hud-custom.json"), dusk).unwrap();
        game.view("the offer", |v| v.notice.action == Some(Action::Adopt));
        game.remote.send(Command::Act(Action::Adopt));
        game.view("the ship with it", |v| v.vehicles[0].slots == theme("Dusk", None));
    }

    #[test]
    fn the_commander_in_the_window_is_not_the_one_in_the_game() {
        let game = Game::new(&[(Store::Steam, "a")]);
        let foot = Vehicle::Kind("on-foot".into());
        game.view("the first commander", |v| v.commander == "F1" && v.aboard.is_some());
        game.log_in("a", 1, "F2", "cutter");
        game.view("the second commander", |v| v.commander == "F2" && v.aboard == Some(ship(7, "cutter")));
        game.remote.send(Command::Save(vec![(ship(7, "cutter"), theme("Dusk", None)), (foot.clone(), theme("Noon", None))]));
        game.wait_for("a", "Dusk");

        // The window shows the first one: nothing chosen there is for the second one's HUD.
        game.remote.send(Command::Commander("F1".into()));
        let view = game.view("the first commander's ships", |v| v.commander == "F1");
        assert_eq!(view.aboard, None);
        game.remote.send(Command::Save(vec![(foot.clone(), theme("Dawn", None))]));
        game.view("the save", |v| v.notice.text.starts_with("Saved"));
        assert_eq!(game.loaded("a")["preset"]["name"], "Dusk");

        // And the game's changes are for the second one, whoever the window shows.
        let path = game.root.path().join("a/journal/Journal.3312-01-01T110000.01.log");
        let mut file = fs::OpenOptions::new().append(true).open(path).unwrap();
        writeln!(file, r#"{{"timestamp":"3312-01-01T11:10:00Z","event":"Disembark","SRV":false,"Taxi":false,"Multicrew":false,"ID":7}}"#).unwrap();
        game.wait_for("a", "Noon");
        let view = game.view("the first commander still", |v| v.notice.text.starts_with("Noon"));
        assert_eq!(view.commander, "F1");
        assert!(!view.vehicles.iter().any(|v| v.vehicle == ship(7, "cutter")));
    }

    #[test]
    fn two_installs_of_one_store_are_two() {
        let game = Game::new(&[(Store::Frontier, "a"), (Store::Frontier, "b")]);
        game.view("the first", |v| v.aboard.is_some());
        game.log_in("b", 2, "F1", "cutter");
        // The commander is known a moment before the ship is: only the ship says which install is played.
        game.view("the second", |v| v.commander == "F1" && v.notice.text == "The HUD stays as it is for your Imperial Cutter.");
        game.remote.send(Command::Save(vec![(ship(7, "cutter"), theme("Dawn", None))]));
        game.wait_for("b", "Dawn");
        assert_eq!(game.loaded("a"), serde_json::Value::Null);
    }

    #[test]
    fn a_vehicle_taken_off_the_list_comes_back_with_its_theme() {
        let game = Game::new(&[(Store::Steam, "a")]);
        let one = ship(7, "python_nx");
        let foot = Vehicle::Kind("on-foot".into());
        game.view("the ship", |v| v.aboard == Some(one.clone()));
        game.remote.send(Command::Save(vec![(one, theme("Dawn", None)), (foot.clone(), theme("Dusk", None))]));
        game.wait_for("a", "Dawn");
        game.remote.send(Command::Remove(foot.clone()));
        game.view("no such row", |v| !v.vehicles.iter().any(|v| v.vehicle == foot));
        game.write(r#""event":"Disembark","SRV":false,"Taxi":false,"Multicrew":false,"ID":7"#);
        game.wait_for("a", "Dusk");
    }

    #[test]
    fn a_replaced_theme_can_be_put_back_though_another_was_refused() {
        let game = Game::new(&[(Store::Steam, "a")]);
        let one = ship(7, "python_nx");
        game.view("the ship", |v| v.aboard == Some(one.clone()));
        game.remote.send(Command::Save(vec![(one, theme("Dawn", None))]));
        game.wait_for("a", "Dawn");
        let before = game.loaded("a")["params"].clone();
        let new = game.root.path().join("new");
        fs::create_dir(&new).unwrap();
        fs::copy(game.root.path().join("a/data/hud-presets/Dusk.json"), new.join("Dawn.json")).unwrap();
        fs::write(new.join("Broken.json"), "{").unwrap();
        game.remote.send(Command::Import(0, vec![new.join("Dawn.json"), new.join("Broken.json")]));
        let view = game.view("the refusal", |v| v.notice.bad);
        assert_eq!(view.notice.action, Some(Action::Undo));
        assert_ne!(game.loaded("a")["params"], before);
        game.remote.send(Command::Act(Action::Undo));
        game.view("the return", |v| v.notice.text.starts_with("Put back"));
        assert_eq!(game.loaded("a")["params"], before);
    }

    #[test]
    fn a_new_version_is_told_until_it_was_looked_at() {
        let game = Game::with(&[(Store::Steam, "steam")], || Ok(Some("9.1".into())));
        // The tray has it without a window.
        game.remote.send(Command::Watched(false));
        let news = |seen| Some(Update { version: "9.1".into(), seen });
        game.badge("the new version", |b| b.update == news(false));
        game.remote.send(Command::UpdateSeen);
        game.badge("that it was looked at", |b| b.update == news(true));
        let config = Config::open(&game.root.path().join("home"));
        assert_eq!((config.update_seen.as_str(), config.updates), ("9.1", true));
        let options = |updates| Command::Options { start_in_tray: true, to_tray: true, updates };
        game.remote.send(options(false));
        game.badge("nothing, as it is switched off", |b| b.update.is_none());
        assert!(!Config::open(&game.root.path().join("home")).updates);
        // Switched on again it asks at once, and remembers what was looked at.
        game.remote.send(options(true));
        game.badge("the version again", |b| b.update == news(true));
    }

    #[test]
    fn no_answer_about_versions_is_no_trouble() {
        let game = Game::with(&[(Store::Steam, "steam")], || Err("no network".into()));
        game.write(r#""event":"ShipyardSwap","ShipType":"cutter","ShipID":9,"StoreOldShip":"python_nx","StoreShipID":7"#);
        let view = game.view("the second ship", |v| v.aboard == Some(ship(9, "cutter")));
        assert!(!view.notice.bad);
    }
}
