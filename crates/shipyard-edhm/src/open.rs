use crate::{Found, elements::elements, input::read_theme, safe_name};
use std::{
    collections::BTreeMap,
    fs,
    io::{BufReader, Read},
    path::Path,
};

pub(super) type Sources = BTreeMap<String, String>;
const LIMIT: u64 = 64 * 1024 * 1024;
const SIZE: &str = "Choose a smaller theme pack. The limit is 64 MB and 4,000 entries.";
const ZIP: &str = "The ZIP file is damaged or unreadable. Try a fresh download.";
const UNSAFE: &str = "The ZIP file contains an unsafe path or a link.";
const DUP: &str = "A theme folder contains duplicate settings files.";

fn supported(name: &str) -> bool {
    matches!(
        name,
        "themesettings.json"
            | "startup-profile.ini"
            | "advanced.ini"
            | "custom.ini"
            | "suithud.ini"
            | "xml-profile.ini"
            | "graphicsconfigurationoverride.xml"
            | "graphicsconfiguration.xml"
    )
}

fn read(reader: impl Read, budget: &mut u64) -> Result<String, String> {
    let mut bytes = vec![];
    reader
        .take(*budget + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| "Could not read the theme file.")?;
    *budget = budget.checked_sub(bytes.len() as u64).ok_or(SIZE)?;
    if bytes.starts_with(&[0xff, 0xfe]) || bytes.starts_with(&[0xfe, 0xff]) {
        if !bytes.len().is_multiple_of(2) {
            return Err("The theme has incomplete Unicode text.".into());
        }
        let pair = if bytes[0] == 0xff {
            u16::from_le_bytes
        } else {
            u16::from_be_bytes
        };
        let units: Vec<_> = bytes[2..]
            .as_chunks::<2>()
            .0
            .iter()
            .copied()
            .map(pair)
            .collect();
        return String::from_utf16(&units).map_err(|_| "Save the theme as Unicode text.".into());
    }
    String::from_utf8(bytes).map_err(|_| "Save the theme as UTF-8 text.".into())
}

fn folder(path: &Path) -> Result<(Sources, Vec<std::path::PathBuf>), String> {
    let mut files = Sources::new();
    let mut dirs = vec![];
    let mut budget = LIMIT;
    let error = |e: std::io::Error| format!("Could not read {}. {e}", path.display());
    for entry in fs::read_dir(path).map_err(error)? {
        let entry = entry.map_err(error)?;
        let kind = entry.file_type().map_err(error)?;
        let name = entry.file_name().to_string_lossy().to_ascii_lowercase();
        if kind.is_dir() {
            dirs.push(entry.path());
        } else if kind.is_file() && supported(&name) {
            if files.contains_key(&name) {
                return Err(DUP.into());
            }
            files.insert(
                name,
                read(fs::File::open(entry.path()).map_err(error)?, &mut budget)?,
            );
        }
    }
    dirs.sort();
    Ok((files, dirs))
}

fn archive(path: &Path) -> Result<BTreeMap<String, Sources>, String> {
    let file = fs::File::open(path).map_err(|e| format!("Could not open the theme pack. {e}"))?;
    let mut zip = zip::ZipArchive::new(BufReader::new(file)).map_err(|_| ZIP)?;
    if zip.len() > 4000 {
        return Err(SIZE.into());
    }
    if zip.has_duplicate_names() {
        return Err(DUP.into());
    }
    let mut groups = BTreeMap::<String, Sources>::new();
    let mut budget = LIMIT;
    let mut declared = LIMIT;
    for i in 0..zip.len() {
        let raw = zip.by_index_raw(i).map_err(|_| ZIP)?;
        declared = declared.checked_sub(raw.size()).ok_or(SIZE)?;
        let full = raw.name().map_err(|_| ZIP)?.replace('\\', "/");
        if raw.is_symlink()
            || full.starts_with('/')
            || full.contains([':', '\0'])
            || full.split('/').any(|s| s == "..")
        {
            return Err(UNSAFE.into());
        }
        let full = full.trim_start_matches("./");
        let (dir, name) = full.rsplit_once('/').unwrap_or(("", full));
        let name = name.to_ascii_lowercase();
        if !supported(&name) || raw.is_dir() {
            continue;
        }
        let files = groups.entry(dir.into()).or_default();
        if files.contains_key(&name) {
            return Err(DUP.into());
        }
        drop(raw);
        let member = zip.by_index(i).map_err(|_| ZIP)?;
        files.insert(name, read(member, &mut budget)?);
    }
    Ok(groups)
}

pub fn open(path: &Path) -> Result<Vec<Found>, String> {
    let catalog = elements();
    let mut found = vec![];
    let mut names = std::collections::BTreeSet::new();
    let mut suffix = 2;
    let mut add = |name: &str, files: Sources| -> Result<(), String> {
        if !files.is_empty() {
            let mut theme =
                read_theme(name, &files, &catalog).map_err(|e| format!("{name} — {e}"))?;
            // Two folders can produce the same Windows file name after sanitising.
            let base = safe_name(&theme.name);
            let mut candidate = base.clone();
            while !names.insert(candidate.to_lowercase()) {
                let tail = format!(" ({suffix})");
                candidate = format!(
                    "{}{tail}",
                    &base[..base.floor_char_boundary(120 - tail.len())]
                );
                suffix += 1;
            }
            if candidate != base {
                theme.name = candidate;
            }
            found.push(theme);
        }
        Ok(())
    };
    let basename = |p: &Path| {
        p.file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned()
    };
    if path.is_file()
        && path
            .extension()
            .is_some_and(|x| x.eq_ignore_ascii_case("zip"))
    {
        let fallback = path.file_stem().unwrap_or_default().to_string_lossy();
        for (dir, files) in archive(path)? {
            add(
                if dir.is_empty() {
                    &fallback
                } else {
                    dir.rsplit('/').next().unwrap_or(&fallback)
                },
                files,
            )?;
        }
    } else {
        let single = path.is_file();
        if single && !supported(&basename(path).to_ascii_lowercase()) {
            return Err("Choose an EDHM settings file, theme folder or ZIP file.".into());
        }
        let root = if single {
            path.parent()
                .filter(|p| !p.as_os_str().is_empty())
                .unwrap_or(Path::new("."))
        } else {
            path
        };
        let (files, dirs) = folder(root)?;
        let nested = files.is_empty() && !single;
        add(&basename(root), files)?;
        if nested {
            for dir in dirs {
                add(&basename(&dir), folder(&dir)?.0)?;
            }
        }
    }
    if found.is_empty() {
        Err("No EDHM theme settings were found here.".into())
    } else {
        Ok(found)
    }
}
