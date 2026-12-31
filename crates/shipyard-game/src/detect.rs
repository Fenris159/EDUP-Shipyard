use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{
    collections::BTreeMap,
    env, fs,
    path::{Path, PathBuf},
};
#[cfg(any(test, target_os = "linux"))]
mod linux;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Ord, PartialOrd, Debug, Serialize, Deserialize)]
pub enum Store {
    Frontier,
    Steam,
    Epic,
}

#[derive(Clone, PartialEq, Debug)]
pub struct Install {
    pub store: Store,
    pub game_folder: Option<PathBuf>,
    pub data_folder: PathBuf,
    pub journal_folder: PathBuf,
    pub detected: bool,
    pub has_dll: bool,
}

impl Install {
    /// Where edup-next is, if it is there.
    pub fn program(&self) -> Option<PathBuf> {
        Some(program(self.game_folder.as_ref()?))
    }
}

fn program(game: &Path) -> PathBuf {
    game.join("XINPUT9_1_0.dll")
}

const JOURNAL: &str = "Saved Games/Frontier Developments/Elite Dangerous";
const GAME: &str = "EliteDangerous64.exe";

fn children(path: &Path) -> impl Iterator<Item = PathBuf> + use<> {
    fs::read_dir(path)
        .into_iter()
        .flatten()
        .flatten()
        .map(|f| f.path())
}

fn file(path: &Path) -> String {
    fs::read_to_string(path)
        .unwrap_or_default()
        .trim_start_matches('\u{feff}')
        .to_owned()
}

fn json(path: &Path) -> Value {
    serde_json::from_str(&file(path)).unwrap_or_default()
}

/// The path as the disk has it. Launchers spell one folder in several ways: links, letter case, slashes.
fn real(path: &Path) -> PathBuf {
    for known in path.ancestors() {
        let Ok(found) = known.canonicalize() else {
            continue;
        };
        #[cfg(windows)]
        let found = match found.to_str() {
            Some(s) if s.starts_with(r"\\?\UNC\") => PathBuf::from(format!(r"\\{}", &s[8..])),
            Some(s) if s.starts_with(r"\\?\") => PathBuf::from(&s[4..]),
            _ => found,
        };
        let mut found = found;
        found.extend(path.strip_prefix(known).unwrap_or(Path::new("")));
        return found;
    }
    path.to_owned()
}

pub fn check_game_folder(path: &Path) -> Result<PathBuf, String> {
    if path.join(GAME).is_file() {
        return Ok(real(path));
    }
    for base in [
        path.to_owned(),
        path.join("Products"),
        path.join("Elite Dangerous/Products"),
        path.join("EDLaunch/Products"),
    ] {
        if let Some(found) = children(&base)
            .filter(|p| p.join(GAME).is_file())
            .min_by_key(|p| {
                (
                    !p.file_name()
                        .unwrap()
                        .to_string_lossy()
                        .to_ascii_lowercase()
                        .contains("odyssey"),
                    p.clone(),
                )
            })
        {
            return Ok(real(&found));
        }
    }
    Err("Choose a folder containing EliteDangerous64.exe or its Products folder.".into())
}

fn steam_libraries(roots: Vec<PathBuf>) -> Vec<PathBuf> {
    let mut libraries = Vec::new();
    for root in roots {
        let text = file(&root.join("steamapps/libraryfolders.vdf"));
        libraries.push(root);
        let mut words = text.split('"').skip(1).step_by(2);
        while let Some(key) = words.next() {
            if key.eq_ignore_ascii_case("path")
                && let Some(path) = words.next()
            {
                libraries.push(path.replace("\\\\", "\\").into());
            }
        }
    }
    libraries
}

fn steam_game(lib: &Path) -> PathBuf {
    let text = file(&lib.join("steamapps/appmanifest_359320.acf"));
    let mut fields = text.split('"').skip(1).step_by(2);
    let dir = fields
        .find(|key| key.eq_ignore_ascii_case("installdir"))
        .and_then(|_| fields.next())
        .filter(|s| !s.contains(['/', '\\']) && !s.is_empty())
        .unwrap_or("Elite Dangerous");
    lib.join("steamapps/common").join(dir)
}

fn manifests(data: &Path) -> impl Iterator<Item = String> {
    children(&data.join("Epic/EpicGamesLauncher/Data/Manifests"))
        .filter(|p| {
            p.extension()
                .is_some_and(|e| e.eq_ignore_ascii_case("item"))
        })
        .filter_map(|p| {
            let v = json(&p);
            if v["bIsIncompleteInstall"] == true {
                return None;
            }
            v["InstallLocation"]
                .as_str()
                .filter(|s| !s.is_empty())
                .map(String::from)
        })
}

fn epic_log(base: &Path) -> Option<Vec<Value>> {
    let text = file(&base.join("installations.jsonl"));
    let mut lines = text.lines().filter(|l| !l.trim().is_empty());
    let header: Value = serde_json::from_str(lines.next()?).ok()?;
    if header["version"] != 1 || header.get("installationId").is_some() {
        return None;
    }
    let mut records = BTreeMap::new();
    for line in lines {
        let v: Value = serde_json::from_str(line).ok()?;
        let key = v["installationId"].as_str()?;
        if key.is_empty() || key.contains('\0') || v.get("deleted").is_some_and(|d| !d.is_boolean())
        {
            return None;
        }
        records.insert(key.to_owned(), v);
    }
    Some(
        records
            .into_values()
            .filter(|v| {
                v["deleted"] != true
                    && v["complete"] == true
                    && v["platform"] == "Windows"
                    && v["dir"].as_str().is_some_and(|s| !s.is_empty())
            })
            .collect(),
    )
}

fn add(
    out: &mut Vec<Install>,
    store: Store,
    folder: Option<PathBuf>,
    data: PathBuf,
    journal: PathBuf,
) {
    let (data, journal) = (real(&data), real(&journal));
    if out
        .iter()
        .any(|i| i.store == store && i.data_folder == data && i.game_folder == folder)
    {
        return;
    }
    let has_dll = folder.as_ref().is_some_and(|d| program(d).is_file());
    out.push(Install {
        store,
        game_folder: folder,
        data_folder: data,
        journal_folder: journal,
        has_dll,
        detected: true,
    });
}

fn overrides(
    out: &mut Vec<Install>,
    manual: &BTreeMap<Store, PathBuf>,
    fallback: impl Fn(Store, &Path) -> (PathBuf, PathBuf),
) {
    for (&store, path) in manual {
        let Ok(folder) = check_game_folder(path) else {
            continue;
        };
        let (data, journal) = out
            .iter()
            .filter(|i| i.store == store)
            .min_by_key(|i| i.game_folder.as_ref() != Some(&folder))
            .map(|i| (i.data_folder.clone(), i.journal_folder.clone()))
            .unwrap_or_else(|| fallback(store, &folder));
        out.retain(|i| i.store != store);
        add(out, store, Some(folder), data, journal);
        out.last_mut().unwrap().detected = false;
    }
    out.sort_by_key(|i| i.store);
}

#[cfg(any(windows, test))]
struct Windows {
    steam: Vec<PathBuf>,
    frontier: Vec<PathBuf>,
    program_data: PathBuf,
    epic: PathBuf,
    local: PathBuf,
    journal: PathBuf,
}

#[cfg(any(windows, test))]
impl Windows {
    fn find(mut self, manual: &BTreeMap<Store, PathBuf>) -> Vec<Install> {
        let mut out = Vec::new();
        let data = self.local.join("edup-next");
        let mut candidate = |store, p: &Path| {
            if let Ok(folder) = check_game_folder(p) {
                add(
                    &mut out,
                    store,
                    Some(folder),
                    data.clone(),
                    self.journal.clone(),
                );
            }
        };
        for lib in steam_libraries(self.steam) {
            candidate(Store::Steam, &steam_game(&lib));
        }
        for root in manifests(&self.program_data) {
            candidate(Store::Epic, Path::new(&root));
        }
        for row in epic_log(&self.epic).into_iter().flatten() {
            candidate(Store::Epic, Path::new(row["dir"].as_str().unwrap()));
        }
        // Last, and only what no other store has: the list of installed programs has their copies too.
        let others: Vec<_> = out.iter().filter_map(|i| i.game_folder.clone()).collect();
        self.frontier.push(self.local.join("Frontier_Developments"));
        for root in self.frontier {
            if let Ok(folder) = check_game_folder(&root)
                && !others.contains(&folder)
            {
                add(
                    &mut out,
                    Store::Frontier,
                    Some(folder),
                    data.clone(),
                    self.journal.clone(),
                );
            }
        }
        overrides(&mut out, manual, |_, _| {
            (data.clone(), self.journal.clone())
        });
        out
    }
}

#[cfg(windows)]
pub fn find_installs(manual: &BTreeMap<Store, PathBuf>) -> Vec<Install> {
    use crate::registry::*;
    use windows_sys::Win32::System::Registry::{
        HKEY_CURRENT_USER as USER, HKEY_LOCAL_MACHINE as MACHINE,
    };
    let dir = |key| env::var_os(key).map(PathBuf::from);
    let local = dir("LOCALAPPDATA").unwrap_or_default();
    let mut steam = vec![PathBuf::from("C:/Steam")];
    steam.extend(value(USER, r"Software\Valve\Steam", "SteamPath").map(PathBuf::from));
    steam.extend(
        value(MACHINE, r"SOFTWARE\WOW6432Node\Valve\Steam", "InstallPath").map(PathBuf::from),
    );
    let epic = value(
        USER,
        r"Software\Epic Games\EpicGamesLauncher",
        "AppDataPath",
    )
    .map_or_else(|| local.join("com.epicgames.eglv2"), PathBuf::from);
    let mut frontier = uninstall_locations();
    for p in ["ProgramFiles", "ProgramFiles(x86)"]
        .into_iter()
        .filter_map(dir)
    {
        frontier.push(p.join("Frontier"));
        steam.push(p.join("Steam"));
    }
    let drives = unsafe { windows_sys::Win32::Storage::FileSystem::GetLogicalDrives() };
    for i in 2..26 {
        if drives & (1 << i) == 0 {
            continue;
        }
        let root = PathBuf::from(format!("{}:/", (b'A' + i) as char));
        for sub in ["Frontier", "Games/Frontier", "Program Files (x86)/Frontier"] {
            frontier.push(root.join(sub));
        }
    }
    let journal = value(
        USER,
        r"Software\Microsoft\Windows\CurrentVersion\Explorer\User Shell Folders",
        "{4C5C32FF-BB9D-43B0-B5B4-2D72E54EAAA4}",
    )
    .map(|s| PathBuf::from(s).join("Frontier Developments/Elite Dangerous"))
    .unwrap_or_else(|| dir("USERPROFILE").unwrap_or_default().join(JOURNAL));
    Windows {
        steam,
        frontier,
        program_data: dir("ProgramData").unwrap_or_default(),
        epic,
        local,
        journal,
    }
    .find(manual)
}

#[cfg(target_os = "linux")]
pub fn find_installs(manual: &BTreeMap<Store, PathBuf>) -> Vec<Install> {
    let Some(home) = env::var_os("HOME") else {
        return Vec::new();
    };
    let own = crate::in_flatpak();
    linux::find(Path::new(&home), manual, |key| {
        // The games' launchers are in the user's folders, not in the Flatpak's.
        if own && key.starts_with("XDG_") {
            env::var_os(format!("HOST_{key}"))
        } else {
            env::var_os(key)
        }
        .map(PathBuf::from)
    })
}

#[cfg(test)]
mod tests;
