use crate::{Found, Line, Report};
use std::collections::BTreeSet;

use serde::Deserialize;

#[derive(Deserialize)]
pub(super) struct Element<'a> {
    pub key: &'a str,
    pub what: &'a str,
    pub kind: &'a str,
    pub action: &'a str,
    pub note: &'a str,
    #[serde(default)]
    pub horizons: bool,
    #[serde(default)]
    pub alias: bool,
    #[serde(default)]
    pub rows: Vec<&'a str>,
    pub mode: Option<&'a str>,
    #[serde(default)]
    pub custom: Vec<i32>,
    pub paint: Option<&'a str>,
    pub slider: Option<&'a str>,
    #[serde(default)]
    pub blue: bool,
}

impl Element<'_> {
    pub(super) fn switch(&self) -> Option<&str> {
        self.mode.or(self.paint)
    }

    pub(super) fn applies(&self, horizons: bool, old_lights: bool) -> bool {
        if self.alias || self.horizons != horizons {
            return false;
        }
        match self.key {
            "x71|y71|z71" | "w71" | "w217" => old_lights,
            "x71|y71|z71|w71" => !old_lights,
            _ => true,
        }
    }

    pub(super) fn id(&self) -> &str {
        self.key.split('|').next().unwrap_or("")
    }
}

pub(super) fn elements() -> Vec<Element<'static>> {
    serde_json::from_str(include_str!("../data/elements.json")).unwrap()
}

impl Found {
    pub(super) fn report(&self, catalog: &[Element]) -> Report {
        let mut r = Report::default();
        let mut seen = BTreeSet::new();
        let old_lights = self.files.values.contains_key("y68");
        for e in catalog
            .iter()
            .filter(|e| e.applies(self.files.horizons, old_lights))
        {
            let k = e.id();
            if !self.files.values.contains_key(k) || !seen.insert(k) {
                continue;
            }
            let mut inactive = false;
            let mut note = e.note.to_string();
            if let Some(mode) = e.switch() {
                let mode = if old_lights && k == "x70" {
                    "y68"
                } else {
                    mode
                };
                let n = self.files.mode(mode);
                let selected = if old_lights && k == "x70" {
                    n == 101
                } else if e.custom.is_empty() {
                    n == 100
                } else {
                    e.custom.contains(&n)
                };
                if self.files.uses_matrix(mode) && self.files.matrix.is_some() {
                    note = format!("Used the game colour through {}.", self.matrix);
                } else if !selected {
                    inactive = true;
                    note = "This mode does not use the saved custom colour.".into();
                } else if self.files.values[k] as i64 & 0xffffff == 0 && k != "x175" {
                    inactive = true;
                    note = "Black switches this element off. Its normal colour stays.".into();
                }
            }
            let mut adjusted = e.action == "adjusted";
            if self.files.ini_wins.contains(k) {
                note.insert_str(0, "Used the INI value instead of the saved JSON value. ");
                adjusted = true;
            }
            if e.kind == "matrix"
                && matches!(k.get(1..), Some("150" | "151" | "152"))
                && self.files.matrix_changed
            {
                note = format!("Used {} because the colour matrices differ.", self.matrix);
            }
            let line = Line {
                what: e.what.into(),
                note,
            };
            if e.action == "left" || inactive {
                r.left.push(line);
            } else if adjusted {
                r.adjusted.push(line);
            } else {
                r.carried.push(line);
            }
        }
        for _ in self
            .files
            .values
            .keys()
            .filter(|k| !seen.contains(k.as_str()))
        {
            r.left.push(Line {
                what: "Unrecognised setting".into(),
                note: "This version of Shipyard does not recognise this option.".into(),
            });
        }
        r.read = self.files.values.len();
        r
    }
}
