use crate::{Look, Theme};
use serde_json::{Value, value::RawValue};
use shipyard_files::patiently;
use std::collections::HashMap;
use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::path::Path;
use std::time::SystemTime;
use tempfile::NamedTempFile;

pub(crate) const MAX: usize = 4 * 1024 * 1024;
pub(crate) type Raw<'a> = HashMap<String, &'a RawValue>;

pub(crate) fn io_error(path: &Path, e: impl std::fmt::Display) -> String {
    format!("Check {}. {e}", path.display())
}

pub(crate) fn read(path: &Path) -> Result<Option<Vec<u8>>, String> {
    patiently(|| read_now(path)).map_err(|e| io_error(path, e))
}

fn read_now(path: &Path) -> io::Result<Option<Vec<u8>>> {
    let data = match fs::symlink_metadata(path) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
        result => result?,
    };
    if !data.is_file() {
        return Err(io::Error::other("It must be a regular file."));
    }
    let mut bytes = Vec::with_capacity(data.len().min(MAX as u64) as usize);
    File::open(path)?
        .take((MAX + 1) as u64)
        .read_to_end(&mut bytes)?;
    if bytes.len() > MAX {
        return Err(io::Error::other("It exceeds the HUD's 4 MiB limit."));
    }
    Ok(Some(bytes))
}

pub(crate) fn required(path: &Path) -> Result<Vec<u8>, String> {
    read(path)?.ok_or_else(|| format!("Could not find {}.", path.display()))
}

pub(crate) fn stage(
    path: &Path,
    bytes: &[u8],
    time: Option<SystemTime>,
) -> Result<NamedTempFile, String> {
    let parent = path.parent().unwrap_or(Path::new("."));
    let create = || -> io::Result<_> {
        fs::create_dir_all(parent)?;
        let mut f = NamedTempFile::new_in(parent)?;
        f.write_all(bytes)?;
        if let Some(t) = time {
            f.as_file().set_modified(t)?;
        }
        Ok(f)
    };
    create().map_err(|e| io_error(path, e))
}

/// Gives `temp` its name. A failure leaves it where it was.
fn persist(temp: &mut Option<NamedTempFile>, path: &Path, replace: bool) -> io::Result<()> {
    let file = temp.take().expect("a file that has no name yet");
    let result = if replace {
        file.persist(path)
    } else {
        file.persist_noclobber(path)
    };
    result.map(|_| ()).map_err(|e| {
        *temp = Some(e.file);
        e.error
    })
}

pub(crate) fn publish(temp: NamedTempFile, path: &Path) -> Result<(), String> {
    let mut temp = Some(temp);
    patiently(|| persist(&mut temp, path, false)).map_err(|e| io_error(path, e))
}

/// Puts `temp` in the place of a file that has the bytes `old`, and is false where it has others by now.
pub(crate) fn swap(temp: NamedTempFile, path: &Path, old: Option<&[u8]>) -> Result<bool, String> {
    let mut temp = Some(temp);
    patiently(|| {
        // Before every try: who had the file open may have saved in it.
        if read_now(path)?.as_deref() != old {
            return Ok(false);
        }
        persist(&mut temp, path, old.is_some()).map(|()| true)
    })
    .map_err(|e| io_error(path, e))
}

pub(crate) fn write(
    path: &Path,
    bytes: &[u8],
    time: Option<SystemTime>,
    old: Option<&[u8]>,
) -> Result<(), String> {
    let temp = stage(path, bytes, time)?;
    if !swap(temp, path, old)? {
        return Err(format!("{} changed. Try again.", path.display()));
    }
    Ok(())
}

fn key_count(v: &Value) -> usize {
    match v {
        Value::Object(m) => m.len() + m.values().map(key_count).sum::<usize>(),
        Value::Array(a) => a.iter().map(key_count).sum(),
        _ => 0,
    }
}

// serde_json accepts repeated keys and keeps only the last. In valid JSON each
// colon outside a string must account for exactly one surviving object member.
fn check_tokens(bytes: &[u8], value: &Value) -> Result<(), String> {
    let mut keys = 0;
    let mut depth = 0;
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'"' => {
                i += 1;
                while bytes[i] != b'"' {
                    i += if bytes[i] == b'\\' { 2 } else { 1 };
                }
            }
            b':' => keys += 1,
            b'{' | b'[' => depth += 1,
            b'}' | b']' => depth -= 1,
            b'-' | b'0'..=b'9' => {
                let start = i;
                while matches!(
                    bytes.get(i + 1),
                    Some(b'0'..=b'9' | b'.' | b'+' | b'-' | b'e' | b'E')
                ) {
                    i += 1;
                }
                if i - start >= 63 {
                    return Err(
                        "Shorten the number in the HUD file to less than 64 characters.".into(),
                    );
                }
            }
            _ => {}
        }
        if depth > 32 {
            return Err("The HUD file is nested too deeply.".into());
        }
        i += 1;
    }
    if keys != key_count(value) {
        return Err("Remove the duplicate JSON keys from the HUD file.".into());
    }
    Ok(())
}

pub(crate) fn raw_fields(raw: &RawValue) -> Raw<'_> {
    serde_json::from_str(raw.get()).unwrap_or_default()
}

pub(crate) fn document(bytes: &[u8]) -> Result<(Value, Raw<'_>), String> {
    if bytes.len() > MAX {
        return Err("The HUD file exceeds 4 MiB.".into());
    }
    let bytes = bytes.strip_prefix(&[239, 187, 191]).unwrap_or(bytes);
    let root: Value =
        serde_json::from_slice(bytes).map_err(|e| format!("Check the HUD file's JSON. {e}"))?;
    check_tokens(bytes, &root)?;
    if !root.is_object() {
        return Err("The HUD file must contain a JSON object.".into());
    }
    if let Some(v) = root.get("version")
        && !matches!(v.as_u64(), Some(1 | 2))
    {
        return Err("Use a supported HUD file version (1 or 2).".into());
    }
    for k in [
        "theme",
        "enabled",
        "force_identity_gui_matrix",
        "protect_portraits",
    ] {
        if root.get(k).is_some_and(|v| !v.is_boolean()) {
            return Err(format!("Set {k} to true or false."));
        }
    }
    if root.get("hotkey_vk").is_some_and(|v| !v.is_i64()) {
        return Err("Use a whole number for hotkey_vk.".into());
    }
    if let Some(ov) = root.get("overlay")
        && (!ov.is_object()
            || ["has_custom_rect", "highlight_enabled"]
                .iter()
                .any(|k| ov.get(k).is_some_and(|v| !v.is_boolean()))
            || ["x", "y", "w", "h", "opacity"]
                .iter()
                .any(|k| ov.get(k).is_some_and(|v| !v.is_number())))
    {
        return Err("Check the overlay settings in the HUD file.".into());
    }
    let raw = serde_json::from_slice(bytes).map_err(|e| e.to_string())?;
    Ok((root, raw))
}

impl Theme {
    pub fn read(path: &Path) -> Result<Self, String> {
        let name = path
            .file_stem()
            .and_then(|s| s.to_str())
            .ok_or("Use a Unicode theme name.")?;
        Self::parse(name, &required(path)?).map_err(|e| io_error(path, e))
    }
    pub(crate) fn parse(name: &str, bytes: &[u8]) -> Result<Self, String> {
        let (root, raw) = document(bytes)?;
        let look = Look::read_params(&root["params"], raw.get("params").copied())?;
        Ok(Self {
            name: name.into(),
            sparse: root["theme"] == true,
            author: root["credits"]["author"].as_str().map(String::from),
            look,
        })
    }
}
