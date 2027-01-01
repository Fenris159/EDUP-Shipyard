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
    // Exact 4th-channel alpha (wNNN) read from INI files on 4-component colour keys.
    alphas: BTreeMap<String, f64>,
    horizons: bool,
    // The matrix is in the game's own files, so it also colours what EDHM leaves alone.
    game_matrix: bool,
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
    let mut rows = files.rows();
    files.extra(&mut rows, &catalog);
    if found.files.horizons {
        found.files.legacy_rows(&mut rows);
    }
    rows.tell_apart();
    let name = safe_name(&found.name);
    let json = rows.text(&name, found.author.as_deref());
    let report = found.report(&catalog);
    Ok(Converted { name, json, report })
}
