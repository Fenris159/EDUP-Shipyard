use crate::files::*;
use crate::look::{hash, unknown_to};
use crate::{Bin, Library, Look, Swatches, Theme};
use serde::{Deserialize, Serialize};
use serde_json::{Value, value::RawValue};
use std::cell::RefCell;
use std::collections::{BTreeSet, HashMap};
use std::fmt::Write;
use std::fs::{self, File};
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::SystemTime;

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum Primary {
    Keep,
    Theme(String),
}
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub enum Mode {
    Same,
    Theme(String),
}
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub struct Slots {
    pub primary: Primary,
    pub combat: Mode,
    pub analysis: Mode,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Name {
    pub name: Option<String>,
    pub edited: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Loaded {
    pub primary: Name,
    pub combat: Option<Name>,
    pub analysis: Option<Name>,
    pub swatches: Swatches,
}

#[derive(Debug, Default)]
pub struct Applied {
    pub changed: bool,
    pub kept_edits: Vec<String>,
    pub missing: Vec<String>,
}

const KEYS: [&str; 3] = ["preset", "combat", "analysis"];

struct Bank {
    name: Option<String>,
    recorded: Option<String>,
    look: Look,
    params: String,
    actual: String,
}

impl Bank {
    fn new(name: Option<String>, look: Look) -> Self {
        let (params, actual) = look.render();
        Self {
            name,
            recorded: Some(actual.clone()),
            look,
            params,
            actual,
        }
    }
    fn label(&self) -> Name {
        let edited = if self.name.is_some() {
            self.recorded.as_ref() != Some(&self.actual)
        } else {
            !self.look.is_empty()
        };
        Name {
            name: self.name.clone(),
            edited,
        }
    }
    fn same_look(&self, other: &Self) -> bool {
        self.name == other.name && self.params == other.params
    }
    fn unchanged(&self, other: &Self) -> bool {
        self.same_look(other) && self.recorded == other.recorded
    }
    fn compose(
        theme: Theme,
        base: &Look,
        previous: Option<&Bank>,
        mode: bool,
        unknown: &[usize],
    ) -> Self {
        let mut look = if theme.sparse {
            let mut look = base.clone();
            look.apply_theme(&theme.look);
            look
        } else {
            theme.look
        };
        if let Some(old) = previous {
            look.preserve(&old.look);
        }
        if mode {
            look.clear_analysis();
        }
        look.leave_out(unknown);
        Self::new(Some(theme.name), look)
    }
}

struct Config {
    original: Option<Vec<u8>>,
    root: Value,
    raw: HashMap<String, Box<RawValue>>,
    main: Bank,
    modes: [Option<Bank>; 2],
}

fn name(v: &Value) -> Option<String> {
    v["name"]
        .as_str()
        .filter(|s| !s.is_empty() && s.len() <= 120 && !s.contains('\0'))
        .map(String::from)
}
fn recorded(v: &Value) -> Option<String> {
    v["hash"]
        .as_str()
        .filter(|s| s.len() == 16 && s.bytes().all(|b| b.is_ascii_hexdigit()))
        .map(str::to_ascii_lowercase)
}

const CONTACTS: &str = r#"{"ship": "standard", "fighter": "standard", "srv": "standard", "nomad": "standard", "station_first": true}"#;
const OVERLAY: &str = r#"{
    "has_custom_rect": false,
    "x": 0.48,
    "y": 0.03,
    "w": 0.5,
    "h": 0.5,
    "opacity": 0.88,
    "highlight_enabled": true
  }"#;

impl Config {
    fn parse(bytes: Option<&[u8]>) -> Result<Self, String> {
        let (mut root, raw) = document(bytes.unwrap_or(b"{}"))?;
        let look = match root.get("params") {
            Some(params) => Look::read_params(params, raw.get("params").copied())?,
            None => Look::stock(),
        };
        let preset = &root["preset"];
        let mut main = Bank::new(name(preset), look);
        main.recorded = recorded(preset);
        if main.recorded.is_none() {
            main.name = None;
        }
        let mode = |key: &str| -> Result<Option<Bank>, String> {
            let Some(value) = root.get(key) else {
                return Ok(None);
            };
            let label = name(value)
                .ok_or_else(|| format!("Check the {key} mode. It needs a name and params."))?;
            let fields = raw_fields(raw[key]);
            let look = Look::read_params(&value["params"], fields.get("params").copied())?;
            let mut bank = Bank::new(Some(label), look);
            bank.recorded = recorded(value);
            Ok(Some(bank))
        };
        let modes = [mode("combat")?, mode("analysis")?];
        // Keep the preference and metadata keys in order, without retaining
        // thousands of JSON fields that were already converted to rows.
        root.as_object_mut().unwrap().shift_remove("params");
        for key in ["combat", "analysis"] {
            if let Some(obj) = root.get_mut(key).and_then(Value::as_object_mut) {
                obj.shift_remove("params");
            }
        }
        Ok(Self {
            original: bytes.map(Vec::from),
            root,
            raw: raw.into_iter().map(|(k, v)| (k, v.to_owned())).collect(),
            main,
            modes,
        })
    }

    fn loaded(&self) -> Loaded {
        let mode = |index: usize| {
            self.modes[index]
                .as_ref()
                .filter(|b| !b.same_look(&self.main))
                .map(Bank::label)
        };
        Loaded {
            primary: self.main.label(),
            combat: mode(0),
            analysis: mode(1),
            swatches: self.main.look.swatches(),
        }
    }

    fn text(&self, main: &Bank, modes: [Option<&Bank>; 2], named: bool) -> String {
        let mut out = String::from("{\n  \"version\": 2");
        let mut member = |key: &str, default: &str| {
            let raw = if key == "protect_portraits" && named {
                "true"
            } else {
                self.raw.get(key).map_or(default, |v| v.get())
            };
            write!(out, ",\n  \"{key}\": {raw}").unwrap();
        };
        member("enabled", "true");
        member("force_identity_gui_matrix", "true");
        member("protect_portraits", "true");
        if !named {
            member("contact_sort", CONTACTS);
            for key in ["fss_details", "high_res_interface", "hud_texture_mode"] {
                if self.raw.contains_key(key) {
                    member(key, "");
                }
            }
        }
        member("hotkey_vk", "122");
        member("overlay", OVERLAY);
        if !named {
            for key in self.root.as_object().unwrap().keys() {
                if !matches!(
                    key.as_str(),
                    "version"
                        | "enabled"
                        | "force_identity_gui_matrix"
                        | "protect_portraits"
                        | "contact_sort"
                        | "fss_details"
                        | "high_res_interface"
                        | "hud_texture_mode"
                        | "hotkey_vk"
                        | "overlay"
                        | "params"
                        | "preset"
                        | "combat"
                        | "analysis"
                ) {
                    write!(
                        out,
                        ",\n  {}: {}",
                        Value::String(key.clone()),
                        self.raw[key].get()
                    )
                    .unwrap();
                }
            }
        }
        out.push_str(",\n");
        if !named
            && std::ptr::eq(main, &self.main)
            && let Some(params) = self.raw.get("params")
        {
            out.push_str("  \"params\": ");
            out.push_str(params.get());
        } else {
            out.push_str(&main.params);
        }
        if !named {
            for (i, bank) in [Some(main), modes[0], modes[1]].into_iter().enumerate() {
                let Some(bank) = bank else {
                    continue;
                };
                let key = KEYS[i];
                let old = if i == 0 {
                    Some(&self.main)
                } else {
                    self.modes[i - 1].as_ref()
                };
                if old.is_some_and(|b| std::ptr::eq(b, bank)) {
                    if let Some(v) = self.raw.get(key) {
                        write!(out, ",\n  \"{key}\": {}", v.get()).unwrap();
                    }
                    continue;
                }
                let Some(label) = &bank.name else {
                    continue;
                };
                write!(
                    out,
                    ",\n  \"{key}\": {{\"name\": {}, \"hash\": \"{}\"",
                    Value::String(label.clone()),
                    bank.actual
                )
                .unwrap();
                if let Some(obj) = self.root[key].as_object() {
                    let mut raw = None;
                    for field in obj.keys().filter(|k| {
                        !matches!(k.as_str(), "name" | "hash") && (i == 0 || *k != "params")
                    }) {
                        let raw = raw.get_or_insert_with(|| raw_fields(&self.raw[key]));
                        write!(
                            out,
                            ", {}: {}",
                            Value::String(field.clone()),
                            raw[field].get()
                        )
                        .unwrap();
                    }
                }
                if i > 0 {
                    out.push_str(",\n");
                    out.push_str(&bank.params);
                }
                out.push('}');
            }
        }
        out.push_str("\n}\n");
        out
    }
}

#[derive(Default, Serialize, Deserialize)]
struct Notes {
    // The whole look this program put over the player's settings: its hash and its name.
    whole: Option<String>,
    name: Option<String>,
    player: Option<String>,
    handled: BTreeSet<String>,
}

impl Notes {
    fn base(&self, current: &Bank) -> Result<Option<Look>, String> {
        // What the player changes in a whole look belongs to that look, also when it was saved over its preset. Or all its
        // numbers would lie under every later theme after one moved slider.
        let ours = self.whole.is_some()
            && (self.whole == current.recorded
                || (self.name.is_some() && self.name == current.name));
        if !ours {
            return Ok(None);
        }
        let params = self
            .player
            .as_ref()
            .ok_or("The saved player settings are missing.")?;
        let (root, raw) = document(params.as_bytes())?;
        Ok(Some(Look::read_params(
            &root["params"],
            raw.get("params").copied(),
        )?))
    }
}

fn edit_name(label: Option<&str>) -> String {
    let name = label.unwrap_or("My HUD");
    let stem = &name[..name.floor_char_boundary(120 - " (edited)".len())];
    let result = format!("{stem} (edited)");
    if crate::valid_name(&result) {
        result
    } else {
        "My HUD (edited)".into()
    }
}

/// An edup-next that reads the settings.
struct Program {
    path: PathBuf,
    // The start of the file tells one build from another, which its date does not: that is the same for all releases. Date and size tell
    // a file that was still being written.
    seen: Option<(Vec<u8>, u64, SystemTime)>,
    unknown: Option<Vec<usize>>,
}

impl Program {
    fn unknown(&mut self) -> Option<&Vec<usize>> {
        let mut look = || -> io::Result<()> {
            let mut file = File::open(&self.path)?;
            let data = file.metadata()?;
            let mut bytes = vec![];
            file.by_ref().take(1024).read_to_end(&mut bytes)?;
            let seen = Some((bytes.clone(), data.len(), data.modified()?));
            if seen != self.seen {
                file.read_to_end(&mut bytes)?;
                self.unknown = unknown_to(&bytes);
                self.seen = seen;
            }
            Ok(())
        };
        look().ok()?;
        self.unknown.as_ref()
    }
}

pub struct Hud {
    settings: PathBuf,
    state: PathBuf,
    bin: Bin,
    recent: RefCell<Vec<Arc<Config>>>,
    programs: Vec<Program>,
}

impl Hud {
    pub fn new(data_folder: &Path, state_folder: &Path) -> Self {
        let key = hash(&data_folder.to_string_lossy());
        Self {
            settings: data_folder.join("hud-custom.json"),
            state: state_folder.join(format!("hud-{key}.json")),
            bin: Bin::new(&state_folder.join("bin")),
            recent: RefCell::default(),
            programs: vec![],
        }
    }

    /// Adds an edup-next that reads these settings. A theme is put on with what the newest of them knows, or with everything if
    /// that cannot be found out.
    pub fn read_by(&mut self, program: PathBuf) {
        self.programs.push(Program {
            path: program,
            seen: None,
            unknown: None,
        });
    }

    // Asked at each change of themes, since the player can update edup-next meanwhile.
    fn unknown(&mut self) -> Vec<usize> {
        let programs = self.programs.iter_mut();
        programs
            .filter_map(Program::unknown)
            .min_by_key(|rows| rows.len())
            .cloned()
            .unwrap_or_default()
    }

    pub fn loaded(&self) -> Loaded {
        self.try_loaded().unwrap_or_else(|_| Loaded {
            swatches: Look::stock().swatches(),
            ..Loaded::default()
        })
    }

    pub fn try_loaded(&self) -> Result<Loaded, String> {
        Ok(self.config(read(&self.settings)?.as_deref())?.loaded())
    }

    // A ship and its vehicle often alternate. Only reuse a parse when
    // every byte still matches, even if the game's file stamp did not move.
    fn config(&self, bytes: Option<&[u8]>) -> Result<Arc<Config>, String> {
        let mut recent = self.recent.borrow_mut();
        if let Some(hit) = recent.iter().find(|c| c.original.as_deref() == bytes) {
            return Ok(Arc::clone(hit));
        }
        let parsed = Arc::new(Config::parse(bytes).map_err(|e| io_error(&self.settings, e))?);
        recent.truncate(1);
        recent.insert(0, Arc::clone(&parsed));
        Ok(parsed)
    }

    pub fn apply(
        &mut self,
        slots: &Slots,
        library: &Library,
        game_running: bool,
    ) -> Result<Applied, String> {
        let unknown = self.unknown();
        for _ in 0..3 {
            let original = read(&self.settings)?;
            let done = self.attempt(original.as_deref(), slots, library, game_running, &unknown)?;
            if let Some(report) = done {
                return Ok(report);
            }
        }
        Err("The game is still saving the HUD. Try again after closing its menu.".into())
    }

    fn attempt(
        &self,
        original: Option<&[u8]>,
        slots: &Slots,
        library: &Library,
        running: bool,
        unknown: &[usize],
    ) -> Result<Option<Applied>, String> {
        let config = self.config(original)?;
        let mut report = Applied::default();
        let Primary::Theme(primary) = &slots.primary else {
            return Ok(Some(report));
        };
        let state = read(&self.state)?;
        let mut notes: Notes = match &state {
            Some(bytes) => serde_json::from_slice(bytes).map_err(|e| io_error(&self.state, e))?,
            None => Notes::default(),
        };
        let mut find = |name: &str| {
            let theme = library.find(name);
            if theme.is_none() {
                report.missing.push(name.into());
            }
            theme
        };
        let old = &config.main;
        let primary = find(primary);
        let mut next = None;
        if let Some(t) = primary {
            let base = notes.base(old)?;
            let whole = !t.sparse;
            let base_look = base.as_ref().unwrap_or(&old.look);
            let bank = Bank::compose(t, base_look, Some(old), false, unknown);
            if whole {
                if base.is_none() {
                    notes.player = Some(format!("{{{}}}", old.params));
                }
                notes.whole = Some(bank.actual.clone());
                notes.name = bank.name.clone();
            } else {
                notes.whole = None;
                notes.name = None;
                notes.player = None;
            }
            next = Some(bank);
        }
        let main = next.as_ref().unwrap_or(old);
        let mut new_modes: [Option<Bank>; 2] = [None, None];
        let mut missing = [false; 2];
        for (i, mode) in [&slots.combat, &slots.analysis].into_iter().enumerate() {
            let previous = config.modes[i].as_ref();
            new_modes[i] = match mode {
                Mode::Same if running && previous.is_some() => {
                    let mut look = main.look.clone();
                    look.clear_analysis();
                    let name = main.name.clone().unwrap_or_else(|| {
                        if look.is_empty() {
                            "Stock Orange".into()
                        } else {
                            "My HUD".into()
                        }
                    });
                    Some(Bank::new(Some(name), look))
                }
                Mode::Same => None,
                Mode::Theme(name) => match find(name) {
                    Some(theme) => Some(Bank::compose(theme, &main.look, previous, true, unknown)),
                    None => {
                        missing[i] = true;
                        None
                    }
                },
            }
        }
        let modes = std::array::from_fn(|i| {
            if missing[i] {
                config.modes[i].as_ref()
            } else {
                new_modes[i].as_ref()
            }
        });
        let mut edits = vec![];
        let mut changed = false;
        for (before, after) in [
            Some(old),
            config.modes[0].as_ref(),
            config.modes[1].as_ref(),
        ]
        .into_iter()
        .zip([Some(main), modes[0], modes[1]])
        {
            if matches!((before, after), (None, None))
                || before.zip(after).is_some_and(|(a, b)| a.unchanged(b))
            {
                continue;
            }
            changed = true;
            if let Some(bank) = before
                && bank.label().edited
                && notes.handled.insert(hash(&bank.params))
            {
                edits.push(bank);
            }
        }
        if !changed {
            return Ok(Some(report));
        }
        let text = config.text(main, modes, false);
        if text.len() > MAX {
            return Err("The combined HUD exceeds 4 MiB. Choose a smaller theme.".into());
        }
        let temp = stage(&self.settings, text.as_bytes(), None)?;
        if !edits.is_empty() && read(&self.settings)?.as_deref() != original {
            return Ok(None);
        }
        for bank in edits {
            let mut name = edit_name(bank.name.as_deref());
            let mut n = 2;
            while report
                .kept_edits
                .iter()
                .any(|saved| saved.to_lowercase() == name.to_lowercase())
            {
                name = edit_name(Some(&format!("My HUD {n}")));
                n += 1;
            }
            let preset = config.text(bank, [None, None], true);
            Theme::parse(&name, preset.as_bytes())?;
            library.put(&name, preset.as_bytes(), true, &self.bin, None)?;
            report.kept_edits.push(name);
        }
        for bank in next.iter().chain(new_modes.iter().flatten()) {
            notes.handled.insert(hash(&bank.params));
        }
        let data = serde_json::to_vec(&notes).map_err(|e| io_error(&self.state, e))?;
        if data.len() > MAX {
            return Err("The saved player settings exceed 4 MiB. The HUD was left alone.".into());
        }
        let update = state.as_deref() != Some(&data);
        if update {
            write(&self.state, &data, None, state.as_deref())?;
        }
        // A failed swap must not consume the player's saved base or mark
        // the proposed look as one we wrote.
        let publish_settings = || {
            if !swap(temp, &self.settings, original)? {
                return Ok(None);
            }
            report.changed = true;
            Ok(Some(report))
        };
        let result = publish_settings();
        if update && !matches!(result, Ok(Some(_))) {
            if let Some(old) = state {
                write(&self.state, &old, None, Some(&data))?;
            } else if read(&self.state)?.as_ref() == Some(&data) {
                fs::remove_file(&self.state).map_err(|e| io_error(&self.state, e))?;
            }
        }
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Windows refuses to replace a file that anyone has open: the game reads it, and a virus scanner every new file.
    #[test]
    fn a_file_that_is_being_read_is_replaced_a_moment_later() {
        let root = tempfile::tempdir().unwrap();
        let mut hud = Hud::new(root.path(), &root.path().join("state"));
        let slots = Slots {
            primary: Primary::Theme("Ice Cyan".into()),
            combat: Mode::Same,
            analysis: Mode::Same,
        };
        fs::write(&hud.settings, "{}").unwrap();
        let reader = fs::File::open(&hud.settings).unwrap();
        let reading = std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_millis(200));
            drop(reader);
        });
        let result = hud.apply(&slots, &Library::new(root.path()), true);
        reading.join().unwrap();
        assert!(result.unwrap().changed);
        assert_eq!(hud.loaded().primary.name.as_deref(), Some("Ice Cyan"));
    }

    #[cfg(windows)]
    #[test]
    fn what_the_reader_saved_meanwhile_stays() {
        let root = tempfile::tempdir().unwrap();
        let mut hud = Hud::new(root.path(), &root.path().join("state"));
        let slots = Slots {
            primary: Primary::Theme("Ice Cyan".into()),
            combat: Mode::Same,
            analysis: Mode::Same,
        };
        fs::write(&hud.settings, "{}").unwrap();
        let mut game = fs::File::options()
            .read(true)
            .write(true)
            .open(&hud.settings)
            .unwrap();
        let saving = std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_millis(200));
            std::io::Write::write_all(&mut game, br#"{"hotkey_vk": 77}"#).unwrap();
        });
        let result = hud.apply(&slots, &Library::new(root.path()), true);
        saving.join().unwrap();
        assert!(result.unwrap().changed);
        assert_eq!(hud.loaded().primary.name.as_deref(), Some("Ice Cyan"));
        let saved: Value = serde_json::from_slice(&fs::read(&hud.settings).unwrap()).unwrap();
        assert_eq!(saved["hotkey_vk"], 77);
    }

    #[test]
    fn a_newer_save_wins_and_the_retry_uses_it() {
        let root = tempfile::tempdir().unwrap();
        let mut hud = Hud::new(root.path(), &root.path().join("state"));
        let library = Library::new(root.path());
        let slots = Slots {
            primary: Primary::Theme("Ice Cyan".into()),
            combat: Mode::Same,
            analysis: Mode::Same,
        };
        let stale = br#"{"params":{"sf_cockpit_hud":{"alpha":0.5}}}"#;
        let newer = br#"{"params":{"sf_cockpit_hud":{"alpha":0.2}}}"#;
        fs::write(&hud.settings, newer).unwrap();
        assert!(
            hud.attempt(Some(stale), &slots, &library, true, &[])
                .unwrap()
                .is_none()
        );
        assert_eq!(fs::read(&hud.settings).unwrap(), newer);
        assert!(library.list().is_empty());
        assert!(!hud.state.exists());
        let result = hud.apply(&slots, &library, true).unwrap();
        assert_eq!(result.kept_edits, ["My HUD (edited)"]);
        let applied: Value = serde_json::from_slice(&fs::read(&hud.settings).unwrap()).unwrap();
        assert_eq!(applied["params"]["sf_cockpit_hud"]["alpha"], 0.2);
    }
}
