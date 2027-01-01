//! The windows and the tray icon. All of it lives on the main thread; what the windows show comes from the worker (`engine`).

use crate::{
    engine::{self, Action, Badge, Command, Conversion, Frontier, Link, Listed, Remote, Report, View, store_name},
    pictures::{self, Pictures},
    system::{self, Message},
};
use shipyard_game::{Store, Vehicle as Craft, release};
use shipyard_hud::{Mode, Primary, Slots, Swatches, builtin};
use slint::{
    BackendSelector, CloseRequestResponse, Color, ComponentHandle, Global, Model, ModelRc, SharedString, Timer, VecModel,
    winit_030::{EventResult, WinitWindowAccessor, winit::event::WindowEvent},
};
use std::{
    cell::RefCell,
    collections::{BTreeMap, BTreeSet},
    path::PathBuf,
    rc::Rc,
    time::{Duration, SystemTime},
};

slint::include_modules!();

const INK: [u8; 3] = [0x14, 0x19, 0x1b];
const STORES: [Store; 3] = [Store::Frontier, Store::Steam, Store::Epic];

struct Main {
    window: MainWindow,
    pictures: Pictures,
    vehicles: Rc<VecModel<Vehicle>>,
    drops: Vec<PathBuf>,
    warned: bool,
}

/// What a row of the theme picker stands for.
#[derive(Clone)]
enum Pick {
    Plain,
    Theme(String),
}

struct Ui {
    remote: Remote,
    tray: Tray,
    badge: Badge,
    view: Option<View>,
    /// Choices that are not saved yet, by the row's key.
    edits: BTreeMap<String, Slots>,
    /// The same of the commanders that are not shown now.
    shelf: BTreeMap<String, BTreeMap<String, Slots>>,
    filter: String,
    picking: (String, i32),
    picks: Vec<Pick>,
    folded: BTreeSet<usize>,
    /// The Theme Manager's rows: the install, and the theme where it is not a heading.
    rows: Vec<(usize, Option<String>)>,
    conversion: Conversion,
    chosen: Vec<bool>,
    main: Option<Main>,
    settings: Option<SettingsWindow>,
    frontier: Option<FrontierWindow>,
}

thread_local!(static UI: RefCell<Option<Ui>> = const { RefCell::new(None) });

/// Runs `f` with the interface. Not from within itself: callbacks that open or drop windows go through `later`.
fn with<R>(f: impl FnOnce(&mut Ui) -> R) -> Option<R> {
    UI.with(|ui| ui.try_borrow_mut().ok()?.as_mut().map(f))
}

fn later(f: impl FnOnce() + 'static) {
    Timer::single_shot(Duration::ZERO, f);
}

fn send(command: Command) {
    with(|ui| ui.remote.send(command));
}

/// A second start of the program, or the browser's answer. Comes on a thread of its own.
pub fn heard(message: Message) {
    let _ = slint::invoke_from_event_loop(move || match message {
        Message::Show => show_main(),
        Message::Link(url) => {
            send(Command::Callback(url));
            show_frontier();
        }
    });
}

pub fn run(in_tray: bool) -> Result<(), slint::PlatformError> {
    let backend = BackendSelector::new().backend_name("winit".into()).renderer_name("software".into());
    // Files can be dropped on an X11 window but not on this toolkit's Wayland ones, so XWayland it is where there is one.
    #[cfg(target_os = "linux")]
    let backend = if std::env::var_os("DISPLAY").is_some() {
        use slint::winit_030::winit::platform::x11::EventLoopBuilderExtX11;
        let mut builder = slint::winit_030::winit::event_loop::EventLoop::with_user_event();
        builder.with_x11();
        backend.with_winit_event_loop_builder(builder)
    } else {
        backend
    };
    #[cfg(target_os = "linux")]
    let backend = backend.with_winit_window_attributes_hook(|attributes| {
        use slint::winit_030::winit::platform::x11::WindowAttributesExtX11;
        attributes.with_name("edup-shipyard", "edup-shipyard")
    });
    backend.select()?;

    let tray = Tray::new()?;
    tray.on_show(|| later(show_main));
    tray.on_news(|| later(show_news));
    tray.on_leave(|| {
        let _ = slint::quit_event_loop();
    });
    let remote = engine::start(|report| {
        let _ = slint::invoke_from_event_loop(move || {
            with(|ui| ui.report(report));
        });
    });
    let stock = Badge { cockpit: builtin()[0].swatches().cockpit, text: "EDUP-Shipyard".into(), update: None };
    let ui = Ui {
        remote,
        tray,
        badge: Badge::default(),
        view: None,
        edits: BTreeMap::new(),
        shelf: BTreeMap::new(),
        filter: String::new(),
        picking: (String::new(), 0),
        picks: Vec::new(),
        folded: BTreeSet::new(),
        rows: Vec::new(),
        conversion: Conversion::default(),
        chosen: Vec::new(),
        main: None,
        settings: None,
        frontier: None,
    };
    UI.with(|slot| *slot.borrow_mut() = Some(ui));
    with(|ui| ui.badge(stock));
    if !in_tray {
        later(show_main);
    }
    slint::run_event_loop_until_quit()?;
    if let Some(ui) = UI.with(|slot| slot.borrow_mut().take()) {
        ui.remote.send(Command::Quit);
    }
    Ok(())
}

// ---- colours ----

fn color(c: [u8; 3]) -> Color {
    Color::from_rgb_u8(c[0], c[1], c[2])
}

fn light(c: [u8; 3]) -> f32 {
    let part = |v: u8| (v as f32 / 255.0).powf(2.2);
    0.2126 * part(c[0]) + 0.7152 * part(c[1]) + 0.0722 * part(c[2])
}

/// The theme's colour, lifted until it can be seen on the dark window.
fn accent(mut c: [u8; 3]) -> [u8; 3] {
    while light(c) < 0.16 {
        c = c.map(|v| v.saturating_add(((255 - v) / 12).max(1)));
    }
    c
}

fn strip(s: &Swatches) -> Strip {
    Strip {
        cockpit: color(s.cockpit),
        text: color(s.text),
        panel: color(s.panel),
        info: color(s.info),
        shield: color(s.shield),
        analysis: color(s.analysis),
        hostile: color(s.hostile),
    }
}

fn dress(look: &Look, cockpit: [u8; 3]) {
    let accent = accent(cockpit);
    look.set_accent(color(accent));
    look.set_on_accent(color(if light(accent) > 0.30 { INK } else { [255; 3] }));
}

fn when(time: SystemTime) -> String {
    use chrono::{Datelike, Local};
    let (time, now) = (chrono::DateTime::<Local>::from(time), Local::now());
    if time.date_naive() == now.date_naive() {
        format!("today at {}", time.format("%H:%M"))
    } else if time.year() == now.year() {
        time.format("%-d %B").to_string()
    } else {
        time.format("%-d %B %Y").to_string()
    }
}

fn key(vehicle: &Craft) -> String {
    match vehicle {
        Craft::Ship { id, model } => format!("{id}:{model}"),
        Craft::Kind(kind) => kind.clone(),
    }
}

/// Only what is different is set, so that a list keeps its place and its focus.
fn fill<T: Clone + PartialEq + 'static>(model: &VecModel<T>, new: Vec<T>) {
    if model.row_count() != new.len() {
        return model.set_vec(new);
    }
    for (i, item) in new.into_iter().enumerate() {
        if model.row_data(i).as_ref() != Some(&item) {
            model.set_row_data(i, item);
        }
    }
}

fn model<T: Clone + 'static>(items: Vec<T>) -> ModelRc<T> {
    ModelRc::new(VecModel::from(items))
}

// ---- what is shown ----

impl Ui {
    fn report(&mut self, report: Report) {
        match report {
            Report::Badge(badge) => self.badge(badge),
            Report::View(view) => {
                if let Some(old) = self.view.as_ref().map(|v| &v.commander).filter(|c| **c != view.commander) {
                    let edits = self.shelf.remove(&view.commander).unwrap_or_default();
                    self.shelf.insert(old.clone(), std::mem::replace(&mut self.edits, edits));
                }
                // An edit that says what is saved is none.
                self.edits.retain(|k, slots| view.vehicles.iter().any(|v| key(&v.vehicle) == *k && v.slots != *slots));
                self.view = Some(*view);
                self.show_all();
            }
            Report::Conversion(state) => {
                if state.found.len() != self.chosen.len() || state.busy {
                    self.chosen = vec![true; state.found.len()];
                }
                self.conversion = state;
                self.show_conversion();
            }
            Report::Browser(url) => {
                if system::browse(&url).is_err()
                    && let Some(window) = &self.frontier
                {
                    window.set_error("No browser could be opened.".into());
                }
            }
        }
    }

    fn badge(&mut self, badge: Badge) {
        let news = badge.update.as_ref();
        let version = news.map(|u| u.version.as_str()).unwrap_or_default();
        let hint = if version.is_empty() { badge.text.clone() } else { format!("{} (version {version} is available)", badge.text) };
        self.tray.set_state(hint.into());
        self.tray.set_update(version.into());
        self.tray.set_mark(pictures::mark(accent(badge.cockpit), INK, 64, news.is_some_and(|u| !u.seen)));
        self.badge = badge;
        self.colours();
        self.show_update();
    }

    fn show_update(&self) {
        let Some(main) = &self.main else { return };
        let update = self.badge.update.as_ref();
        main.window.set_update_seen(update.is_some_and(|u| u.seen));
        main.window.set_update(update.map(|u| u.version.as_str()).unwrap_or_default().into());
    }

    fn colours(&self) {
        let cockpit = self.badge.cockpit;
        if let Some(main) = &self.main {
            dress(&Look::get(&main.window), cockpit);
            let size = (30.0 * main.window.window().scale_factor()).round() as usize;
            main.window.set_mark(pictures::mark(accent(cockpit), INK, size, false));
        }
        if let Some(window) = &self.settings {
            dress(&Look::get(window), cockpit);
        }
        if let Some(window) = &self.frontier {
            dress(&Look::get(window), cockpit);
        }
    }

    fn show_all(&mut self) {
        self.show_vehicles();
        self.show_themes();
        self.show_settings();
        self.show_frontier();
        let Some((main, view)) = self.main.as_ref().zip(self.view.as_ref()) else { return };
        let notice = &view.notice;
        main.window.set_status(notice.text.as_str().into());
        main.window.set_status_bad(notice.bad);
        main.window.set_status_action(
            match notice.action {
                Some(Action::Undo) => "Undo",
                Some(Action::Adopt) => "Use it for this one",
                None => "",
            }
            .into(),
        );
        main.window.set_linked(view.frontier.link == Link::On);
    }

    fn swatches(&self, name: &str) -> Option<Swatches> {
        let own = self.view.iter().flat_map(|v| &v.groups).flat_map(|g| &g.themes);
        let own = own.filter(|t| t.name.eq_ignore_ascii_case(name)).find_map(|t| t.swatches.as_ref().ok().copied());
        own.or_else(|| builtin().iter().find(|t| t.name.eq_ignore_ascii_case(name)).map(|t| t.swatches()))
    }

    fn slots<'a>(&'a self, listed: &'a Listed) -> &'a Slots {
        self.edits.get(&key(&listed.vehicle)).unwrap_or(&listed.slots)
    }

    fn show_vehicles(&mut self) {
        let Some(view) = &self.view else { return };
        let loaded = strip(&view.loaded);
        let named = |name: &str, changed: bool| match self.swatches(name) {
            Some(s) => Choice { label: name.into(), strip: strip(&s), changed, ..Choice::default() },
            None => Choice { label: format!("{name} (missing)").into(), missing: true, changed, ..Choice::default() },
        };
        let wanted = self.filter.to_lowercase();
        let mut rows = Vec::new();
        for listed in &view.vehicles {
            if !wanted.is_empty() && !format!("{} {} {}", listed.title, listed.name, listed.ident).to_lowercase().contains(&wanted) {
                continue;
            }
            let (now, saved) = (self.slots(listed), &listed.slots);
            let primary = match &now.primary {
                Primary::Keep => {
                    Choice { label: "Keep HUD".into(), strip: loaded.clone(), follows: true, changed: now.primary != saved.primary, missing: false }
                }
                Primary::Theme(name) => named(name, now.primary != saved.primary),
            };
            let mode = |now: &Mode, saved: &Mode| match now {
                Mode::Same => Choice { label: "Same".into(), strip: primary.strip.clone(), follows: true, changed: now != saved, missing: false },
                Mode::Theme(name) => named(name, now != saved),
            };
            rows.push((
                listed.model.clone(),
                Vehicle {
                    key: key(&listed.vehicle).into(),
                    model: listed.title.as_str().into(),
                    name: listed.name.as_str().into(),
                    ident: listed.ident.as_str().into(),
                    aboard: view.aboard.as_ref() == Some(&listed.vehicle),
                    combat: mode(&now.combat, &saved.combat),
                    analysis: mode(&now.analysis, &saved.analysis),
                    primary,
                    ..Vehicle::default()
                },
            ));
        }
        let empty = if view.vehicles.is_empty() {
            "No ships yet. Start the game, and each ship is added as you board it. Link Frontier Fleet adds them all at once."
        } else {
            "No ship has that in its name."
        };
        let mut commanders: Vec<_> = view.commanders.iter().collect();
        commanders.sort_by_key(|c| c.1.to_lowercase());
        let place = commanders.iter().position(|c| c.0 == view.commander).unwrap_or(0);
        let names = commanders.iter().map(|c| SharedString::from(format!("CMDR {}", c.1))).collect();
        let unsaved = self.edits.len() as i32;
        let Some(main) = &mut self.main else { return };
        let rows = rows.into_iter().map(|(model, row)| Vehicle { picture: main.pictures.get(&model), ..row }).collect();
        fill(&main.vehicles, rows);
        main.window.set_unsaved(unsaved);
        let yard = Yard::get(&main.window);
        yard.set_empty_text(empty.into());
        yard.set_commanders(model(names));
        yard.set_commander(place as i32);
    }

    fn show_themes(&mut self) {
        let (Some(main), Some(view)) = (&self.main, &self.view) else { return };
        let mut rows = Vec::new();
        self.rows.clear();
        for (i, group) in view.groups.iter().enumerate() {
            let open = !self.folded.contains(&i);
            let note = match group.themes.len() {
                0 => "no themes yet".into(),
                1 => "1 theme".into(),
                n => format!("{n} themes"),
            };
            rows.push(ThemeRow { head: true, open, group: i as i32, name: group.title.as_str().into(), note: note.into(), ..ThemeRow::default() });
            self.rows.push((i, None));
            for theme in group.themes.iter().filter(|_| open) {
                let note = match (&theme.swatches, &theme.author) {
                    (Err(error), _) => error.clone(),
                    (Ok(_), Some(author)) => format!("by {author}, changed {}", when(theme.modified)),
                    (Ok(_), None) => format!("changed {}", when(theme.modified)),
                };
                rows.push(ThemeRow {
                    name: theme.name.as_str().into(),
                    note: note.into(),
                    broken: theme.swatches.is_err(),
                    strip: theme.swatches.as_ref().map(strip).unwrap_or_default(),
                    group: i as i32,
                    ..ThemeRow::default()
                });
                self.rows.push((i, Some(theme.name.clone())));
            }
        }
        let themes = Themes::get(&main.window);
        themes.set_naming(-1);
        themes.set_groups(view.groups.len() as i32);
        themes.set_sync_note(
            match view.groups.len() {
                0 | 1 if view.places.iter().filter(|p| p.path.is_some()).count() > 1 => {
                    "Your installs share one folder of themes, so there is nothing to sync."
                }
                0 | 1 => "There is one install, so there is nothing to sync.",
                _ => "Every install gets every theme, each in its newest version.",
            }
            .into(),
        );
        match themes.get_rows().as_any().downcast_ref::<VecModel<ThemeRow>>() {
            Some(model) => fill(model, rows),
            None => themes.set_rows(model(rows)),
        }
        let convert = Convert::get(&main.window);
        let mut targets: Vec<SharedString> = view.groups.iter().map(|g| g.title.as_str().into()).collect();
        if targets.len() > 1 {
            targets.insert(0, "All installs".into());
        }
        if convert.get_target() as usize >= targets.len() {
            convert.set_target(0);
        }
        convert.set_targets(model(targets));
    }

    fn show_conversion(&mut self) {
        let Some(main) = &self.main else { return };
        let (convert, state) = (Convert::get(&main.window), &self.conversion);
        let found: Vec<FoundTheme> = state
            .found
            .iter()
            .zip(&self.chosen)
            .map(|(t, &chosen)| FoundTheme { name: t.name.as_str().into(), note: t.note.as_str().into(), chosen })
            .collect();
        if state.done.is_none() && !state.source.is_empty() {
            convert.set_source(state.source.as_str().into());
            convert.set_name(found.first().map(|t| t.name.clone()).unwrap_or_default());
        }
        convert.set_busy(state.busy);
        convert.set_error(if state.busy { "Reading".into() } else { state.error.as_str().into() });
        convert.set_found(model(found));
        convert.set_done(state.done.is_some());
        if let Some(done) = &state.done {
            convert.set_result(done.text.as_str().into());
            convert.set_strip(strip(&done.swatches));
            let line = |(kind, what, note): &(i32, String, String)| ReportLine { kind: *kind, what: what.as_str().into(), note: note.as_str().into() };
            convert.set_report(model(done.lines.iter().map(line).collect()));
        }
    }

    fn show_settings(&self) {
        let (Some(window), Some(view)) = (&self.settings, &self.view) else { return };
        let folders = view.places.iter().map(|p| {
            let (note, bad) = match (&p.path, p.manual, p.has_dll) {
                (None, ..) => ("Not found on this computer.", false),
                (Some(_), _, false) => ("edup-next is not in this folder, so the theme cannot change here.", true),
                (Some(_), true, true) => ("Chosen by you.", false),
                (Some(_), false, true) => ("Found automatically.", false),
            };
            Folder {
                store: store_name(p.store).into(),
                path: p.path.as_ref().map(|p| p.display().to_string()).unwrap_or_default().into(),
                note: note.into(),
                bad,
                manual: p.manual,
            }
        });
        window.set_folders(model(folders.collect()));
        window.set_start_with_computer(system::autostart());
        window.set_start_in_tray(view.config.start_in_tray);
        window.set_minimise_to_tray(view.config.to_tray);
        window.set_updates(view.config.updates);
        window.set_note(if view.notice.bad { view.notice.text.as_str().into() } else { "".into() });
    }

    fn show_frontier(&self) {
        let (Some(window), Some(view)) = (&self.frontier, &self.view) else { return };
        let Frontier { link, status, error } = &view.frontier;
        let (state, detail) = match link {
            Link::Off => (
                0,
                "Log in to your Frontier account in the browser, and every ship you own is added to the list. Without it, ships are added as you board them.\n\nThe login is kept in your system's password store. Your fleet is only read again when you press Refresh fleet.".to_owned(),
            ),
            Link::Waiting(_) => (1, "Your browser has opened Frontier's page. Log in there and allow EDUP-Shipyard to read your account, then come back here.".into()),
            Link::Working => (3, "One moment.".into()),
            Link::On => {
                let ships = if status.ship_count == 1 { "1 ship".into() } else { format!("{} ships", status.ship_count) };
                (2, status.last_refresh.map_or_else(|| "Your fleet was not loaded yet.".into(), |t| format!("{ships} loaded. Last refreshed {}.", when(t))))
            }
        };
        window.set_state(state);
        window.set_detail(detail.into());
        window.set_commander(status.commander.as_str().into());
        window.set_error(error.as_str().into());
    }

    // ---- what the player does ----

    fn listed(&self, wanted: &str) -> Option<&Listed> {
        self.view.as_ref()?.vehicles.iter().find(|v| key(&v.vehicle) == wanted)
    }

    fn open_picker(&mut self, of: String, slot: i32) {
        self.picking = (of, slot);
        self.fill_picker("");
    }

    fn fill_picker(&mut self, search: &str) {
        let (Some(main), Some(view)) = (&self.main, &self.view) else { return };
        let Some(listed) = self.listed(&self.picking.0) else { return };
        let slots = self.slots(listed);
        let current = match (self.picking.1, &slots.primary) {
            (0, Primary::Keep) => None,
            (0, Primary::Theme(name)) => Some(name),
            (slot, _) => match if slot == 1 { &slots.combat } else { &slots.analysis } {
                Mode::Same => None,
                Mode::Theme(name) => Some(name),
            },
        };
        let search = search.trim().to_lowercase();
        let mut names = BTreeMap::new();
        for theme in view.groups.iter().flat_map(|g| &g.themes) {
            if let Ok(s) = &theme.swatches {
                names.entry(theme.name.to_lowercase()).or_insert((theme.name.clone(), *s));
            }
        }
        let own = names.into_values().map(|(name, s)| (name, s, ""));
        let all = own.chain(builtin().iter().map(|t| (t.name.clone(), t.swatches(), "built in")));
        let mut items = Vec::new();
        let mut picks = Vec::new();
        if search.is_empty() {
            let label = if self.picking.1 == 0 { "Keep HUD as it is" } else { "Same as primary" };
            items.push(PickItem { label: label.into(), plain: true, current: current.is_none(), ..PickItem::default() });
            picks.push(Pick::Plain);
        }
        for (name, s, note) in all.filter(|t| t.0.to_lowercase().contains(&search)) {
            let current = current.is_some_and(|c| c.eq_ignore_ascii_case(&name));
            items.push(PickItem { label: name.as_str().into(), note: note.into(), strip: strip(&s), plain: false, current });
            picks.push(Pick::Theme(name));
        }
        Yard::get(&main.window).set_items(model(items));
        self.picks = picks;
    }

    fn choose(&mut self, index: i32) {
        let Some(pick) = self.picks.get(index as usize).cloned() else { return };
        let (of, slot) = self.picking.clone();
        let Some(listed) = self.listed(&of) else { return };
        let (saved, mut slots) = (listed.slots.clone(), self.slots(listed).clone());
        let mode = |pick| match pick {
            Pick::Plain => Mode::Same,
            Pick::Theme(name) => Mode::Theme(name),
        };
        match slot {
            0 => {
                slots.primary = match pick {
                    Pick::Plain => Primary::Keep,
                    Pick::Theme(name) => Primary::Theme(name),
                }
            }
            1 => slots.combat = mode(pick),
            _ => slots.analysis = mode(pick),
        }
        if slots == saved {
            self.edits.remove(&of);
        } else {
            self.edits.insert(of, slots);
        }
        self.show_vehicles();
    }

    fn save(&mut self) {
        let edits = std::mem::take(&mut self.edits);
        let all = edits.into_iter().filter_map(|(k, slots)| Some((self.listed(&k)?.vehicle.clone(), slots))).collect();
        self.remote.send(Command::Save(all));
    }

    fn row(&self, index: i32) -> Option<(usize, String)> {
        let (group, name) = self.rows.get(index as usize)?;
        Some((*group, name.clone()?))
    }

    fn convert(&self) {
        let Some(main) = &self.main else { return };
        let convert = Convert::get(&main.window);
        let many = self.view.as_ref().is_some_and(|v| v.groups.len() > 1);
        let target = convert.get_target() as usize;
        let target = if many { target.checked_sub(1) } else { Some(0) };
        let which: Vec<usize> = self.chosen.iter().enumerate().filter(|(_, on)| **on).map(|(i, _)| i).collect();
        let name = (self.chosen.len() == 1).then(|| convert.get_name().trim().to_owned());
        convert.set_busy(true);
        self.remote.send(Command::Convert(which, name, target));
    }

    /// Dropped files: EDHM themes, or this program's own for the install that is on show.
    fn dropped(&mut self) {
        let Some(main) = &mut self.main else { return };
        let files = std::mem::take(&mut main.drops);
        let own = |p: &PathBuf| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("json")) && !p.ends_with("ThemeSettings.json");
        if main.window.get_tab() == 1 && files.iter().all(own) {
            self.remote.send(Command::Import(0, files));
        } else {
            main.window.set_tab(2);
            self.remote.send(Command::OpenEdhm(files));
        }
    }

    /// Whether anything is open that wants to be told of changes.
    fn watch(&mut self) {
        let open = self.main.is_some() || self.settings.is_some() || self.frontier.is_some();
        self.remote.send(Command::Watched(open));
        if !open {
            self.view = None;
            self.rows = Vec::new();
            self.picks = Vec::new();
            release();
        }
    }
}

/// Gives the memory the window used back to the system, as the program may now stay in the tray for days.
fn release() {
    #[cfg(all(target_os = "linux", target_env = "gnu"))]
    Timer::single_shot(Duration::from_millis(500), || {
        // SAFETY: takes no pointer and may be called at any time.
        unsafe { libc::malloc_trim(0) };
    });
}

// ---- windows ----

fn raise(window: &slint::Window) {
    window.with_winit_window(|w| {
        w.set_minimized(false);
        w.focus_window();
    });
}

fn failed(error: slint::PlatformError) {
    eprintln!("EDUP-Shipyard cannot open a window: {error}");
}

fn show_main() {
    if with(|ui| ui.main.as_ref().map(|m| m.window.as_weak())).flatten().and_then(|w| w.upgrade()).inspect(|w| raise(w.window())).is_some() {
        return;
    }
    let window = match MainWindow::new() {
        Ok(window) => window,
        Err(error) => return failed(error),
    };
    let vehicles = Rc::new(VecModel::default());
    let yard = Yard::get(&window);
    yard.set_vehicles(vehicles.clone().into());
    yard.on_open(|of, slot| {
        with(|ui| ui.open_picker(of.into(), slot));
    });
    yard.on_search(|text| {
        with(|ui| ui.fill_picker(&text));
    });
    yard.on_choose(|i| {
        with(|ui| ui.choose(i));
    });
    yard.on_filtered(|text| {
        with(|ui| {
            ui.filter = text.into();
            ui.show_vehicles();
        });
    });
    yard.on_remove(|of| {
        with(|ui| {
            if let Some(vehicle) = ui.listed(&of).map(|v| v.vehicle.clone()) {
                ui.edits.remove(of.as_str());
                ui.remote.send(Command::Remove(vehicle));
            }
        });
    });
    yard.on_next_commander(|| {
        with(|ui| {
            let Some(view) = &ui.view else { return };
            let mut all: Vec<_> = view.commanders.iter().collect();
            all.sort_by_key(|c| c.1.to_lowercase());
            let now = all.iter().position(|c| c.0 == view.commander).unwrap_or(0);
            if let Some(next) = all.get((now + 1) % all.len().max(1)) {
                ui.remote.send(Command::Commander(next.0.clone()));
            }
        });
    });
    let themes = Themes::get(&window);
    themes.on_sync(|| send(Command::Sync));
    themes.on_toggle(|group| {
        with(|ui| {
            let group = group as usize;
            if !ui.folded.remove(&group) {
                ui.folded.insert(group);
            }
            ui.show_themes();
        });
    });
    themes.on_import(|group| {
        dialog(move |remote| {
            let files = rfd::FileDialog::new().set_title("Import themes").add_filter("Themes", &["json", "zip"]).pick_files();
            if let Some(files) = files {
                remote.send(Command::Import(group as usize, files));
            }
        });
    });
    themes.on_rename(|row, to| {
        with(|ui| {
            if let Some((group, from)) = ui.row(row) {
                ui.remote.send(Command::Rename(group, from, to.into()));
            }
        });
    });
    themes.on_export(|row| {
        let Some((group, name)) = with(|ui| ui.row(row)).flatten() else { return };
        dialog(move |remote| {
            let to = rfd::FileDialog::new().set_title("Export theme").set_file_name(format!("{name}.json")).add_filter("Theme", &["json"]).save_file();
            if let Some(to) = to {
                remote.send(Command::Export(group, name, to));
            }
        });
    });
    themes.on_delete(|row| {
        with(|ui| {
            if let Some((group, name)) = ui.row(row) {
                ui.remote.send(Command::Delete(group, name));
            }
        });
    });
    let convert = Convert::get(&window);
    convert.on_choose_zip(|| {
        dialog(|remote| {
            let title = "Choose an EDHM theme";
            if let Some(file) = rfd::FileDialog::new().set_title(title).add_filter("EDHM themes", &["zip", "json", "ini", "xml"]).pick_files() {
                remote.send(Command::OpenEdhm(file));
            }
        });
    });
    convert.on_choose_folder(|| {
        dialog(|remote| {
            if let Some(folder) = rfd::FileDialog::new().set_title("Choose an EDHM theme's folder").pick_folder() {
                remote.send(Command::OpenEdhm(vec![folder]));
            }
        });
    });
    convert.on_mark(|i, on| {
        with(|ui| {
            if let Some(chosen) = ui.chosen.get_mut(i as usize) {
                *chosen = on;
            }
        });
    });
    convert.on_convert(|| {
        with(|ui| ui.convert());
    });
    convert.on_again(|| send(Command::CloseEdhm));
    window.on_save(|| {
        with(Ui::save);
    });
    window.on_reset(|| {
        with(|ui| {
            ui.edits.clear();
            ui.show_vehicles();
        });
    });
    window.on_act(|| {
        with(|ui| {
            if let Some(action) = ui.view.as_ref().and_then(|v| v.notice.action) {
                ui.remote.send(Command::Act(action));
            }
        });
    });
    window.on_frontier(|| later(show_frontier));
    window.on_settings(|| later(show_settings));
    window.set_own_version(release::own().into());
    window.on_news_opened(|| send(Command::UpdateSeen));
    window.on_open_release(|| {
        if system::browse(release::PAGE).is_err() {
            with(|ui| {
                if let Some(main) = &ui.main {
                    main.window.set_status(format!("No browser could be opened. The page is {}", release::PAGE).into());
                    main.window.set_status_bad(true);
                    main.window.set_status_action("".into());
                }
            });
        }
    });
    window.window().on_close_requested(|| {
        let keep = with(|ui| {
            let to_tray = ui.view.as_ref().is_none_or(|v| v.config.to_tray);
            let unsaved = !ui.edits.is_empty() || ui.shelf.values().any(|e| !e.is_empty());
            let Some(main) = &mut ui.main else { return false };
            if !to_tray && unsaved && !main.warned {
                main.warned = true;
                main.window.set_status("Your changes are not saved. Save them, or close again to leave without them.".into());
                main.window.set_status_bad(true);
                main.window.set_status_action("".into());
                return true;
            }
            later(move || if to_tray { close_main() } else { drop(slint::quit_event_loop()) });
            false
        });
        if keep == Some(true) { CloseRequestResponse::KeepWindowShown } else { CloseRequestResponse::HideWindow }
    });
    window.window().on_winit_window_event(|_, event| {
        window_event(event);
        EventResult::Propagate
    });
    if let Err(error) = window.show() {
        return failed(error);
    }
    let pictures = Pictures::new(window.window().scale_factor());
    with(|ui| {
        ui.main = Some(Main { window, pictures, vehicles, drops: Vec::new(), warned: false });
        ui.colours();
        ui.show_update();
        ui.show_all();
        ui.show_conversion();
        ui.watch();
    });
}

/// The window with the news of the new version open, from the tray's menu.
fn show_news() {
    show_main();
    with(|ui| {
        if let Some(main) = &ui.main {
            main.window.set_news(true);
            ui.remote.send(Command::UpdateSeen);
        }
    });
}

fn window_event(event: &WindowEvent) {
    let hover = |on: bool| {
        later(move || {
            with(|ui| {
                if let Some(main) = &ui.main {
                    Convert::get(&main.window).set_hovering(on);
                }
            });
        });
    };
    match event {
        WindowEvent::DroppedFile(path) => {
            let path = path.clone();
            hover(false);
            later(move || {
                let first = with(|ui| {
                    let main = ui.main.as_mut()?;
                    main.drops.push(path);
                    Some(main.drops.len() == 1)
                });
                // Several files come one by one.
                if first == Some(Some(true)) {
                    Timer::single_shot(Duration::from_millis(120), || {
                        with(Ui::dropped);
                    });
                }
            });
        }
        WindowEvent::HoveredFile(_) => hover(true),
        WindowEvent::HoveredFileCancelled => hover(false),
        WindowEvent::ScaleFactorChanged { .. } => later(|| {
            with(|ui| {
                if let Some(main) = &mut ui.main {
                    main.pictures = Pictures::new(main.window.window().scale_factor());
                }
                ui.colours();
                ui.show_vehicles();
            });
        }),
        // No system says "minimized" outright; the window loses the focus or its size with it.
        WindowEvent::Focused(false) | WindowEvent::Occluded(true) | WindowEvent::Resized(_) => {
            Timer::single_shot(Duration::from_millis(250), || {
                let minimized = with(|ui| {
                    let to_tray = ui.view.as_ref().is_some_and(|v| v.config.to_tray);
                    ui.main.as_ref().is_some_and(|m| to_tray && m.window.window().is_minimized())
                });
                if minimized == Some(true) {
                    close_main();
                }
            });
        }
        _ => {}
    }
}

fn close_main() {
    let gone = with(|ui| {
        let main = ui.main.take();
        ui.watch();
        main
    });
    if let Some(Some(main)) = gone {
        let _ = main.window.hide();
    }
}

fn show_settings() {
    if with(|ui| ui.settings.as_ref().map(|w| w.as_weak())).flatten().and_then(|w| w.upgrade()).inspect(|w| raise(w.window())).is_some() {
        return;
    }
    let window = match SettingsWindow::new() {
        Ok(window) => window,
        Err(error) => return failed(error),
    };
    let weak = window.as_weak();
    window.on_changed_start(move || {
        let Some(window) = weak.upgrade() else { return };
        let with_computer = window.get_start_with_computer();
        if system::autostart() != with_computer
            && let Err(error) = system::set_autostart(with_computer)
        {
            with(|ui| {
                if let Some(window) = &ui.settings {
                    window.set_start_with_computer(system::autostart());
                    window.set_note(format!("Starting with the computer could not be changed: {error}").into());
                }
            });
        }
        send(Command::Options { start_in_tray: window.get_start_in_tray(), to_tray: window.get_minimise_to_tray(), updates: window.get_updates() });
    });
    window.on_browse(|i| {
        dialog(move |remote| {
            let store = STORES[i as usize];
            let title = format!("Choose the {} folder of Elite Dangerous", store_name(store));
            if let Some(folder) = rfd::FileDialog::new().set_title(title).pick_folder() {
                remote.send(Command::Folder(store, Some(folder)));
            }
        });
    });
    window.on_automatic(|i| send(Command::Folder(STORES[i as usize], None)));
    window.on_typed(|i, path| {
        let path = path.trim();
        send(Command::Folder(STORES[i as usize], (!path.is_empty()).then(|| path.into())));
    });
    let close = || {
        later(|| {
            let gone = with(|ui| {
                let window = ui.settings.take();
                ui.watch();
                window
            });
            if let Some(Some(window)) = gone {
                let _ = window.hide();
            }
        });
    };
    window.on_done(close);
    window.window().on_close_requested(move || {
        close();
        CloseRequestResponse::HideWindow
    });
    with(|ui| {
        ui.settings = Some(window.clone_strong());
        ui.colours();
        ui.show_settings();
        ui.watch();
    });
    if let Err(error) = window.show() {
        failed(error);
    }
}

fn show_frontier() {
    if with(|ui| ui.frontier.as_ref().map(|w| w.as_weak())).flatten().and_then(|w| w.upgrade()).inspect(|w| raise(w.window())).is_some() {
        return;
    }
    let window = match FrontierWindow::new() {
        Ok(window) => window,
        Err(error) => return failed(error),
    };
    window.on_link(|| send(Command::Link));
    window.on_cancel(|| send(Command::CancelLink));
    window.on_refresh(|| send(Command::Refresh));
    window.on_unlink(|| send(Command::Unlink));
    let close = || {
        later(|| {
            let gone = with(|ui| {
                let window = ui.frontier.take();
                ui.watch();
                window
            });
            if let Some(Some(window)) = gone {
                let _ = window.hide();
            }
        });
    };
    window.on_done(close);
    window.window().on_close_requested(move || {
        close();
        CloseRequestResponse::HideWindow
    });
    with(|ui| {
        ui.frontier = Some(window.clone_strong());
        ui.colours();
        ui.show_frontier();
        ui.watch();
    });
    if let Err(error) = window.show() {
        failed(error);
    }
}

/// A file dialog of the system. It blocks, so it has a thread of its own.
fn dialog(ask: impl FnOnce(Remote) + Send + 'static) {
    if let Some(remote) = with(|ui| ui.remote.clone()) {
        std::thread::spawn(move || ask(remote));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use slint::platform::{
        Platform, PointerEventButton, WindowAdapter, WindowEvent as PlatformEvent,
        software_renderer::{MinimalSoftwareWindow, RepaintBufferType},
    };
    use slint::{LogicalPosition, PhysicalSize, Rgb8Pixel, SharedPixelBuffer};

    thread_local!(static TEST_WINDOW: RefCell<Option<Rc<MinimalSoftwareWindow>>> = const { RefCell::new(None) });

    struct Offscreen;
    impl Platform for Offscreen {
        fn create_window_adapter(&self) -> Result<Rc<dyn WindowAdapter>, slint::PlatformError> {
            let window = MinimalSoftwareWindow::new(RepaintBufferType::NewBuffer);
            TEST_WINDOW.with(|w| *w.borrow_mut() = Some(window.clone()));
            Ok(window)
        }
    }

    #[test]
    fn every_accent_can_be_seen() {
        for c in [[0, 0, 255], [0, 30, 255], [0, 0, 0], [255, 0, 0], [40, 0, 90]] {
            let seen = accent(c);
            assert!(light(seen) >= 0.16 && seen[2] >= c[2], "{c:?} {seen:?}");
        }
        assert_eq!(accent([255, 111, 0]), [255, 111, 0]);
    }

    #[test]
    fn theme_manager_buttons_show_hover_tooltips() {
        let _ = slint::platform::set_platform(Box::new(Offscreen));
        let main = MainWindow::new().unwrap();
        let window = TEST_WINDOW.with(|w| w.borrow().clone().unwrap());
        let (w, h) = (1040u32, 720u32);
        window.dispatch_event(PlatformEvent::ScaleFactorChanged { scale_factor: 1.0 });
        window.set_size(PhysicalSize::new(w, h));
        window.dispatch_event(PlatformEvent::WindowActiveChanged(true));
        main.set_tab(1);
        let themes = main.global::<Themes>();
        themes.set_rows(ModelRc::new(VecModel::from(vec![
            ThemeRow { head: true, open: true, group: 0, name: "Steam".into(), note: "2 themes".into(), ..Default::default() },
            ThemeRow { name: "Night Harbour".into(), note: "changed today".into(), ..Default::default() },
            ThemeRow { name: "Broken".into(), note: "bad file".into(), broken: true, ..Default::default() },
        ])));
        main.show().unwrap();
        let render = || {
            let mut buf = SharedPixelBuffer::<Rgb8Pixel>::new(w, h);
            slint::platform::update_timers_and_animations();
            window.request_redraw();
            window.draw_if_needed(|r| {
                r.render(buf.make_mut_slice(), w as usize);
            });
            buf
        };
        let move_to = |x: f32, y: f32| {
            window.dispatch_event(PlatformEvent::PointerMoved { position: LogicalPosition::new(x, y) });
            render()
        };
        render();

        let tip = main.global::<Tip>();
        assert!(!tip.get_shown());

        // Row 1 (normal theme): top bar 54 + sync bar 52 + Head 50 = y 156..198 -> center y = 177.
        // Right padding 12 -> Delete x=996..1028 (1012), Export x=962..994 (978), Rename x=928..960 (944).
        let row1_y = 177.0;
        let row2_y = 219.0;

        move_to(944.0, row1_y);
        assert!(tip.get_shown(), "Rename tooltip should appear on hover");
        assert_eq!(tip.get_text(), "Rename");
        assert!(tip.get_x() > 900.0 && tip.get_y() > 150.0, "x={} y={}", tip.get_x(), tip.get_y());

        // Move straight to Export, then Delete.
        move_to(978.0, row1_y);
        assert!(tip.get_shown());
        assert_eq!(tip.get_text(), "Export");

        move_to(1012.0, row1_y);
        assert!(tip.get_shown());
        assert_eq!(tip.get_text(), "Delete");

        // Disabled Rename button on a broken theme still explains why it is disabled.
        move_to(944.0, row2_y);
        assert!(tip.get_shown());
        assert_eq!(tip.get_text(), "Cannot rename a broken theme");

        // Leaving the buttons hides the tooltip.
        move_to(400.0, row1_y);
        assert!(!tip.get_shown());

        // Clicking Rename clears the tooltip immediately.
        move_to(944.0, row1_y);
        assert!(tip.get_shown());
        let pos = LogicalPosition::new(944.0, row1_y);
        window.dispatch_event(PlatformEvent::PointerPressed { position: pos, button: PointerEventButton::Left });
        window.dispatch_event(PlatformEvent::PointerReleased { position: pos, button: PointerEventButton::Left });
        render();
        assert!(!tip.get_shown());
        assert_eq!(themes.get_naming(), 1);

        // Switching tabs clears any active tooltip.
        move_to(978.0, row2_y);
        assert!(tip.get_shown());
        assert_eq!(tip.get_text(), "Export");
        main.set_tab(0);
        render();
        assert!(!tip.get_shown());
    }
}
