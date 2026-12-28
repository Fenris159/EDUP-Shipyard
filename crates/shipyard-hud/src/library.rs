use crate::files::*;
use crate::{Theme, builtin};
use std::cell::RefCell;
use std::collections::{BTreeMap, HashMap};
use std::fs::{self, File};
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

pub fn valid_name(name: &str) -> bool {
    let trimmed = name.trim_start_matches(' ');
    if trimmed.is_empty()
        || name.len() > 120
        || name.starts_with('.')
        || name.ends_with(['.', ' '])
        || name.contains("..")
        || name
            .bytes()
            .any(|b| b < 32 || b == 127 || b"/\\:*?\"<>|".contains(&b))
        || trimmed.eq_ignore_ascii_case("stock")
        || builtin()
            .iter()
            .any(|t| trimmed.eq_ignore_ascii_case(&t.name))
    {
        return false;
    }
    let stem = trimmed
        .split('.')
        .next()
        .unwrap()
        .trim_end_matches(' ')
        .to_ascii_uppercase();
    !matches!(
        stem.as_str(),
        "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$"
    ) && !matches!(
        stem.strip_prefix("LPT")
            .or_else(|| stem.strip_prefix("COM")),
        Some("1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9" | "¹" | "²" | "³")
    )
}

fn name_of(path: &Path) -> Result<String, String> {
    let name = path.file_stem().and_then(|s| s.to_str()).unwrap_or("");
    if valid_name(name) {
        Ok(name.into())
    } else {
        Err(format!(
            "Choose another name for {}. The name is invalid or reserved.",
            path.display()
        ))
    }
}

fn extension(path: &Path, ext: &str) -> bool {
    path.extension()
        .is_some_and(|s| s.eq_ignore_ascii_case(ext))
}

#[derive(Clone, Debug)]
pub struct Entry {
    pub name: String,
    pub path: PathBuf,
    pub modified: SystemTime,
    pub theme: Result<Theme, String>,
}

#[derive(Default, Debug)]
pub struct ImportReport {
    pub added: Vec<String>,
    pub replaced: Vec<String>,
    pub unchanged: Vec<String>,
    pub refused: Vec<(String, String)>,
    pub backups: Vec<BinItem>,
}

#[derive(Clone, Debug)]
pub struct BinItem {
    pub original: PathBuf,
    pub backup: PathBuf,
    digest: String,
    modified: SystemTime,
    replacement: Option<Vec<u8>>,
}

#[derive(Clone, Debug)]
pub struct Bin {
    folder: PathBuf,
}

impl Bin {
    pub fn new(folder: &Path) -> Self {
        Self {
            folder: folder.into(),
        }
    }

    fn save(
        &self,
        original: &Path,
        bytes: &[u8],
        replacement: Option<&[u8]>,
    ) -> Result<BinItem, String> {
        let modified = fs::metadata(original)
            .and_then(|m| m.modified())
            .map_err(|e| io_error(original, e))?;
        let temp = stage(&self.folder.join("backup"), bytes, None)?;
        let leaf = original.file_name().unwrap().to_string_lossy();
        let backup = self.folder.join(format!(
            "hud-backup-{}-{leaf}.bak",
            temp.path().file_name().unwrap().to_string_lossy()
        ));
        publish(temp, &backup, false)?;
        let mut files: Vec<_> = fs::read_dir(&self.folder)
            .map_err(|e| io_error(&self.folder, e))?
            .flatten()
            .filter(|e| {
                e.file_name().to_string_lossy().starts_with("hud-backup-")
                    && extension(&e.path(), "bak")
            })
            .filter_map(|e| Some((e.metadata().ok()?.modified().ok()?, e.path())))
            .collect();
        files.sort();
        let excess = files.len().saturating_sub(200);
        for (_, path) in files
            .into_iter()
            .filter(|(_, path)| *path != backup)
            .take(excess)
        {
            fs::remove_file(&path).map_err(|e| io_error(&path, e))?;
        }
        Ok(BinItem {
            original: original.into(),
            backup,
            digest: crate::look::hash_bytes(bytes),
            modified,
            replacement: replacement.map(Vec::from),
        })
    }

    pub fn restore(&self, item: &BinItem) -> Result<(), String> {
        if item.backup.parent() != Some(&self.folder) {
            return Err("Choose the bin that holds this theme.".into());
        }
        let data = required(&item.backup)?;
        if crate::look::hash_bytes(&data) != item.digest {
            return Err("The backup changed. Check it before restoring the theme.".into());
        }
        let current = read(&item.original)?;
        if current != item.replacement {
            return Err(
                "The theme changed since it went to the bin. Keep the new file or rename it first."
                    .into(),
            );
        }
        write(
            &item.original,
            &data,
            Some(item.modified),
            current.as_deref(),
        )?;
        fs::remove_file(&item.backup).map_err(|e| io_error(&item.backup, e))
    }
}

pub struct Library {
    folder: PathBuf,
    bin: Bin,
    cache: RefCell<HashMap<PathBuf, (SystemTime, u64, Theme)>>,
}

impl Library {
    pub fn new(data_folder: &Path) -> Self {
        Self {
            folder: data_folder.join("hud-presets"),
            bin: Bin::new(&data_folder.join("shipyard-bin")),
            cache: RefCell::default(),
        }
    }

    pub fn with_bin(mut self, bin: &Bin) -> Self {
        self.bin = bin.clone();
        self
    }

    pub fn bin(&self) -> &Bin {
        &self.bin
    }

    fn paths(&self) -> Result<Vec<PathBuf>, String> {
        let entries = match fs::read_dir(&self.folder) {
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(vec![]),
            result => result.map_err(|e| io_error(&self.folder, e))?,
        };
        let mut paths = vec![];
        for entry in entries {
            let path = entry.map_err(|e| io_error(&self.folder, e))?.path();
            if extension(&path, "json") {
                paths.push(path);
            }
        }
        Ok(paths)
    }

    fn locate(&self, name: &str) -> Result<Option<PathBuf>, String> {
        if !valid_name(name) {
            return Err(format!(
                "Choose another theme name. “{name}” is invalid or reserved."
            ));
        }
        let key = name.to_lowercase();
        let mut matches = self.paths()?.into_iter().filter(|p| {
            p.file_stem()
                .and_then(|s| s.to_str())
                .is_some_and(|n| n.to_lowercase() == key)
        });
        let first = matches.next();
        if matches.next().is_some() {
            return Err(format!(
                "Several files are named “{name}”. Rename one of them first."
            ));
        }
        Ok(first)
    }

    fn existing(&self, name: &str) -> Result<PathBuf, String> {
        self.locate(name)?
            .ok_or_else(|| format!("Could not find “{name}” in the theme library."))
    }

    fn theme(&self, path: &Path) -> Result<Theme, String> {
        name_of(path)?;
        let m = fs::symlink_metadata(path).map_err(|e| io_error(path, e))?;
        let time = m.modified().map_err(|e| io_error(path, e))?;
        if m.is_file()
            && let Some((stamp, size, theme)) = self.cache.borrow().get(path)
            && (*stamp, *size) == (time, m.len())
        {
            return Ok(theme.clone());
        }
        let theme = Theme::read(path)?;
        self.cache
            .borrow_mut()
            .insert(path.into(), (time, m.len(), theme.clone()));
        Ok(theme)
    }

    pub fn list(&self) -> Vec<Entry> {
        let paths = match self.paths() {
            Ok(paths) => paths,
            Err(e) => {
                return vec![Entry {
                    name: "hud-presets".into(),
                    path: self.folder.clone(),
                    modified: SystemTime::UNIX_EPOCH,
                    theme: Err(e),
                }];
            }
        };
        let mut entries: Vec<_> = paths
            .into_iter()
            .map(|path| {
                let name = path.file_stem().unwrap().to_string_lossy().into_owned();
                let modified = fs::symlink_metadata(&path)
                    .and_then(|m| m.modified())
                    .unwrap_or(SystemTime::UNIX_EPOCH);
                let theme = self.theme(&path);
                Entry {
                    name,
                    path,
                    modified,
                    theme,
                }
            })
            .collect();
        entries.sort_by_cached_key(|e| (e.name.to_lowercase(), e.name.clone()));
        entries
    }

    pub fn find(&self, name: &str) -> Option<Theme> {
        if let Some(t) = builtin()
            .iter()
            .find(|t| name.eq_ignore_ascii_case(&t.name))
        {
            return Some(t.clone());
        }
        if !valid_name(name) {
            return None;
        }
        let path = self.folder.join(format!("{name}.json"));
        let cached = self.cache.borrow().contains_key(&path);
        if cached && let Ok(theme) = self.theme(&path) {
            return Some(theme);
        }
        self.theme(&self.existing(name).ok()?).ok()
    }

    pub fn rename(&self, from: &str, to: &str) -> Result<(), String> {
        let path = self.existing(from)?;
        self.theme(&path)?;
        if let Some(other) = self.locate(to)?
            && other != path
        {
            return Err(format!("“{to}” already exists. Choose another name."));
        }
        let dest = self.folder.join(format!("{to}.json"));
        if path == dest {
            return Ok(());
        }
        if dest.try_exists().map_err(|e| io_error(&dest, e))? {
            let canonical = |p: &Path| fs::canonicalize(p).map_err(|e| io_error(p, e));
            if canonical(&path)? != canonical(&dest)? {
                return Err(format!("“{to}” already exists."));
            }
            // Wine may report success without changing case on a direct rename.
            let temp = stage(&path, &[], None)?
                .into_temp_path()
                .keep()
                .map_err(|e| io_error(&path, e))?;
            if let Err(e) = fs::rename(&path, &temp) {
                let _ = fs::remove_file(&temp);
                return Err(io_error(&path, e));
            }
            if let Err(e) = fs::rename(&temp, &dest) {
                fs::rename(&temp, &path).map_err(|_| {
                    format!(
                        "Rename failed. The original theme is at {}.",
                        temp.display()
                    )
                })?;
                return Err(io_error(&dest, e));
            }
        } else {
            fs::hard_link(&path, &dest).map_err(|e| io_error(&dest, e))?;
            fs::remove_file(&path).map_err(|e| io_error(&path, e))?;
        }
        self.cache.borrow_mut().remove(&path);
        Ok(())
    }

    pub fn export(&self, name: &str, to: &Path) -> Result<(), String> {
        let path = self.existing(name)?;
        let data = required(&path)?;
        Theme::parse(name, &data)?;
        let dest = if to.is_dir() {
            to.join(path.file_name().unwrap())
        } else {
            to.into()
        };
        if read(&dest)?.as_deref() == Some(data.as_slice()) {
            return Ok(());
        }
        write(&dest, &data, None, None)
    }

    pub fn delete(&self, name: &str, bin: &Bin) -> Result<BinItem, String> {
        let path = self.existing(name)?;
        let data = required(&path)?;
        Theme::parse(name, &data)?;
        let item = bin.save(&path, &data, None)?;
        if required(&path)? != data {
            return Err(format!("“{name}” changed. Try again."));
        }
        fs::remove_file(&path).map_err(|e| io_error(&path, e))?;
        self.cache.borrow_mut().remove(&path);
        Ok(item)
    }

    pub(crate) fn put(
        &self,
        name: &str,
        data: &[u8],
        replace: bool,
        bin: &Bin,
        time: Option<SystemTime>,
    ) -> Result<Change, String> {
        let path = self
            .locate(name)?
            .unwrap_or_else(|| self.folder.join(format!("{name}.json")));
        let old = read(&path)?;
        let change = if let Some(before) = &old {
            if before == data {
                return Ok(Change::Same);
            }
            if !replace {
                return Err(format!(
                    "“{name}” already exists. Choose Replace to update it."
                ));
            }
            Theme::parse(name, before)
                .map_err(|e| format!("The existing theme could not be read. {e}"))?;
            if time.is_some_and(|t| {
                fs::metadata(&path)
                    .and_then(|m| m.modified())
                    .map_or(true, |now| now >= t)
            }) {
                return Err(format!("“{name}” changed. Check the sync plan again."));
            }
            Change::Replaced(bin.save(&path, before, Some(data))?)
        } else {
            Change::Added
        };
        write(&path, data, time, old.as_deref())?;
        self.cache.borrow_mut().remove(&path);
        Ok(change)
    }

    pub fn import(&self, files: &[PathBuf], replace: bool) -> ImportReport {
        let mut pending = Batch::default();
        let mut result = ImportReport::default();
        for file in files {
            if let Err(reason) = pending.collect(file, 0) {
                result.refused.push((file.display().to_string(), reason));
            }
        }
        let mut checked = BTreeMap::new();
        for (path, data) in pending.files {
            let check = || {
                let name = name_of(&path)?;
                Theme::parse(&name, &data)?;
                Ok::<_, String>(name)
            };
            match check() {
                Err(e) => result.refused.push((path.display().to_string(), e)),
                Ok(name) => {
                    let entry = checked.entry(name.to_lowercase());
                    let std::collections::btree_map::Entry::Occupied(mut existing) = entry else {
                        entry.or_insert(Some((name, data)));
                        continue;
                    };
                    if existing
                        .get()
                        .as_ref()
                        .is_some_and(|(_, other)| other != &data)
                    {
                        existing.insert(None);
                        result.refused.push((
                            name,
                            "Two different themes have this name. Import them separately.".into(),
                        ));
                    }
                }
            }
        }
        for (name, data) in checked.into_values().flatten() {
            match self.put(&name, &data, replace, &self.bin, None) {
                Ok(Change::Added) => result.added.push(name),
                Ok(Change::Same) => result.unchanged.push(name),
                Ok(Change::Replaced(item)) => {
                    result.replaced.push(name);
                    result.backups.push(item);
                }
                Err(e) => result.refused.push((name, e)),
            }
        }
        result
    }
}

pub(crate) enum Change {
    Added,
    Same,
    Replaced(BinItem),
}

#[derive(Default)]
struct Batch {
    files: Vec<(PathBuf, Vec<u8>)>,
    size: usize,
    count: usize,
}

impl Batch {
    fn push(&mut self, path: PathBuf, data: Vec<u8>) -> Result<(), String> {
        self.size += data.len();
        if self.size > 64 * 1024 * 1024 || data.len() > MAX {
            return Err("Use files up to 4 MiB each and import at most 64 MiB at a time.".into());
        }
        self.files.push((path, data));
        Ok(())
    }

    fn collect(&mut self, path: &Path, depth: usize) -> Result<(), String> {
        self.count += 1;
        if self.count > 4000 || depth > 32 {
            return Err("Choose a smaller theme folder with at most 4,000 entries.".into());
        }
        let meta = fs::symlink_metadata(path).map_err(|e| io_error(path, e))?;
        if meta.is_dir() {
            for e in fs::read_dir(path).map_err(|e| io_error(path, e))? {
                let e = e.map_err(|e| io_error(path, e))?;
                let kind = e.file_type().map_err(|err| io_error(&e.path(), err))?;
                if kind.is_dir() || (kind.is_file() && extension(&e.path(), "json")) {
                    self.collect(&e.path(), depth + 1)?;
                }
            }
            Ok(())
        } else if meta.is_file() && extension(path, "json") {
            self.push(path.into(), required(path)?)
        } else if meta.is_file() && extension(path, "zip") {
            let start = self.files.len();
            let result = self.archive(path);
            if result.is_err() {
                self.files.truncate(start);
            }
            result
        } else {
            Err("Choose a JSON theme, a theme folder or a ZIP archive.".into())
        }
    }

    fn archive(&mut self, path: &Path) -> Result<(), String> {
        let file = File::open(path).map_err(|e| io_error(path, e))?;
        let mut archive = zip::ZipArchive::new(file).map_err(|e| io_error(path, e))?;
        if archive.len() > 4000 {
            return Err("Choose an archive with at most 4,000 entries.".into());
        }
        for i in 0..archive.len() {
            let entry = archive.by_index(i).map_err(|e| io_error(path, e))?;
            let name = entry
                .name()
                .map_err(|e| io_error(path, e))?
                .replace('\\', "/");
            if entry.is_symlink()
                || name.starts_with('/')
                || name.contains([':', '\0'])
                || name.split('/').any(|s| s == "..")
            {
                return Err("Remove unsafe paths and links from the theme archive.".into());
            }
            let member = Path::new(&name);
            if entry.is_dir() || !extension(member, "json") {
                continue;
            }
            let mut data = vec![];
            entry
                .take((MAX + 1) as u64)
                .read_to_end(&mut data)
                .map_err(|e| io_error(member, e))?;
            self.push(member.into(), data)?;
        }
        Ok(())
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SyncCopy {
    pub name: String,
    pub from: usize,
    pub to: usize,
    pub replaces: bool,
}

#[derive(Clone, Debug, Default)]
pub struct SyncPlan {
    pub copies: Vec<SyncCopy>,
    pub conflicts: Vec<String>,
    pub errors: Vec<String>,
    stamps: BTreeMap<(String, usize), (PathBuf, SystemTime, String)>,
}

#[derive(Default, Debug)]
pub struct SyncReport {
    pub copied: usize,
    pub errors: Vec<String>,
    pub backups: Vec<BinItem>,
}

pub fn plan_sync(libs: &[&Library]) -> SyncPlan {
    let mut plan = SyncPlan::default();
    let mut groups = BTreeMap::<String, Vec<(usize, Entry)>>::new();
    for (n, lib) in libs.iter().enumerate() {
        for entry in lib.list() {
            groups
                .entry(entry.name.to_lowercase())
                .or_default()
                .push((n, entry));
        }
    }
    'group: for (key, group) in groups {
        let mut data = BTreeMap::new();
        for (n, e) in &group {
            let read = || {
                if let Err(reason) = &e.theme {
                    return Err(reason.clone());
                }
                if data.contains_key(n) {
                    return Err(format!("More than one file is named “{}”.", e.name));
                }
                required(&e.path)
            };
            match read() {
                Ok(bytes) => {
                    let hash = crate::look::hash_bytes(&bytes);
                    plan.stamps
                        .insert((key.clone(), *n), (e.path.clone(), e.modified, hash));
                    data.insert(*n, bytes);
                }
                Err(e) => {
                    plan.errors.push(e);
                    continue 'group;
                }
            }
        }
        let (from, source) = group.iter().max_by_key(|(_, e)| e.modified).unwrap();
        if group
            .iter()
            .any(|(n, e)| e.modified == source.modified && data[n] != data[from])
        {
            plan.conflicts.push(source.name.clone());
            continue;
        }
        for to in 0..libs.len() {
            if data.get(&to) != data.get(from) {
                plan.copies.push(SyncCopy {
                    name: source.name.clone(),
                    from: *from,
                    to,
                    replaces: data.contains_key(&to),
                });
            }
        }
    }
    plan
}

pub fn run_sync(plan: &SyncPlan, libs: &[&Library], bin: &Bin) -> SyncReport {
    let mut report = SyncReport {
        errors: plan.errors.clone(),
        ..SyncReport::default()
    };
    if plan.copies.is_empty() {
        return report;
    }
    let current = plan_sync(libs);
    for copy in &plan.copies {
        let sync = || {
            let stamp = |n| (copy.name.to_lowercase(), n);
            let source = stamp(copy.from);
            let dest = stamp(copy.to);
            if let (Some((_, _, from)), Some((_, _, to))) =
                (current.stamps.get(&source), current.stamps.get(&dest))
                && from == to
            {
                return Ok(Change::Same);
            }
            if !current.copies.contains(copy)
                || current.stamps.get(&source) != plan.stamps.get(&source)
                || current.stamps.get(&dest) != plan.stamps.get(&dest)
            {
                return Err(format!(
                    "The copies of “{}” changed. Plan the sync again.",
                    copy.name
                ));
            }
            let (path, time, hash) = &current.stamps[&source];
            let data = required(path)?;
            Theme::parse(&copy.name, &data)?;
            if *hash != crate::look::hash_bytes(&data) {
                return Err(format!("“{}” changed. Try again.", copy.name));
            }
            libs[copy.to].put(&copy.name, &data, copy.replaces, bin, Some(*time))
        };
        match sync() {
            Ok(Change::Same) => {}
            Ok(Change::Added) => report.copied += 1,
            Ok(Change::Replaced(item)) => {
                report.copied += 1;
                report.backups.push(item);
            }
            Err(e) => report.errors.push(e),
        }
    }
    report
}
