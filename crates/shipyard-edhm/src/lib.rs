mod colour;
mod elements;
mod extra;
mod input;
mod open;
mod output;
mod palette;
mod rows;
mod xml;

pub use open::open;

use std::collections::BTreeMap;

#[derive(Clone, Debug)]
pub struct Found {
    pub name: String,
    pub author: Option<String>,
    pub files: FoundFiles,
    pub matrix: Matrix,
}

#[derive(Default, Clone, Debug)]
pub struct FoundFiles {
    values: BTreeMap<String, f64>,
    horizons: bool,
    // Keep the original JSON-only conversion independently comparable with the theme pack.
    game_colours: bool,
    inferred_modes: BTreeMap<String, i32>,
    ini_wins: std::collections::BTreeSet<String>,
    matrix_changed: bool,
    title: Option<String>,
    matrix: Option<[[f64; 3]; 3]>,
}

impl std::fmt::Display for Matrix {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::None => "No colour matrix",
            Self::ThemeSettings => "ThemeSettings.json",
            Self::XmlProfile => "XML-Profile.ini",
            Self::GraphicsConfiguration => "GraphicsConfiguration.xml",
            Self::GraphicsConfigurationOverride => "GraphicsConfigurationOverride.xml",
        })
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Matrix {
    #[default]
    None,
    ThemeSettings,
    XmlProfile,
    GraphicsConfiguration,
    GraphicsConfigurationOverride,
}

#[derive(Clone, Debug)]
pub struct Converted {
    pub name: String,
    pub json: String,
    pub report: Report,
}

#[derive(Clone, Debug, Default)]
pub struct Report {
    pub carried: Vec<Line>,
    pub adjusted: Vec<Line>,
    pub left: Vec<Line>,
    pub read: usize,
}

#[derive(Clone, Debug)]
pub struct Line {
    pub what: String,
    pub note: String,
}

fn safe_name(s: &str) -> String {
    let mut name = String::new();
    let mut invalid = false;
    for ch in s.split_whitespace().collect::<Vec<_>>().join(" ").chars() {
        let bad = ch.is_ascii_control() || r#"\/:*?"<>|"#.contains(ch);
        if (invalid && bad) || (ch == '.' && name.ends_with('.')) {
            continue;
        }
        invalid = bad;
        name.push(if bad { '-' } else { ch });
    }
    name.truncate(name.floor_char_boundary(120));
    let name = name.trim_matches(['.', ' ']);
    if name.is_empty() {
        return "EDHM theme".into();
    }
    if shipyard_hud::valid_name(name) {
        return name.into();
    }
    let mut name = format!("EDHM - {name}");
    name.truncate(name.floor_char_boundary(120));
    name.trim_end_matches(['.', ' ']).into()
}

pub fn convert(found: &Found) -> Result<Converted, String> {
    if found.files.values.is_empty() {
        return Err("Select a theme with readable settings.".into());
    }
    let catalog = elements::elements();
    let legacy;
    let files = if found.files.horizons {
        legacy = found.files.legacy();
        &legacy
    } else {
        &found.files
    };
    let tones = files.palette();
    let mut rows = files.rows(&tones);
    files.extra(&mut rows, &tones, &catalog);
    if found.files.horizons {
        found.files.legacy_rows(&mut rows);
    }
    rows.calm_target();
    rows.clear_finds();
    let name = safe_name(&found.name);
    let json = rows.text(&name, found.author.as_deref());
    let report = found.report(&catalog, &tones);
    Ok(Converted { name, json, report })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{env, fs, path::PathBuf};
    // Expected files use the reference converter with its two author-specific edits disabled.
    #[test]
    fn python_conversion() {
        let (Some(themes), Some(expected)) = (
            env::var_os("SHIPYARD_TEST_THEMES"),
            env::var_os("SHIPYARD_TEST_EXPECTED"),
        ) else {
            return;
        };
        let mut count = 0;
        let mut failures = vec![];
        for entry in fs::read_dir(themes).unwrap() {
            let folder = entry.unwrap().path();
            let path = folder.join("ThemeSettings.json");
            if !path.is_file() {
                continue;
            }
            let name = folder.file_name().unwrap().to_str().unwrap();
            let mut files = FoundFiles::default();
            let author = files.json(&fs::read_to_string(path).unwrap()).unwrap();
            let mut rows = files.rows(&files.palette());
            rows.calm_target();
            rows.clear_finds();
            let text = rows.text(name, author.as_deref());
            let want =
                fs::read_to_string(PathBuf::from(&expected).join(format!("{name}.json"))).unwrap();
            if text != want {
                let difference = text.lines().zip(want.lines()).find(|(a, b)| a != b);
                failures.push(format!("{}: {:?}", count, difference));
            }
            count += 1;
        }
        assert!(count > 0);
        assert!(
            failures.is_empty(),
            "{} of {} mismatched: {:?}",
            failures.len(),
            count,
            &failures[..failures.len().min(5)]
        );
    }
}
