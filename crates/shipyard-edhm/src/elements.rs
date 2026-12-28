use crate::{
    Found, Line, Report,
    colour::{CYAN, ORANGE},
    palette::Palette,
};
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
    pub base: Option<f64>,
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
    fn correction(&self, key: &str, t: &Palette) -> Option<&'static str> {
        let e = &self.files;
        let c = |mode| e.colour(key, mode, ORANGE);
        let contact = c("y139");
        match key {
            "x247" if contact.is_some_and(|x| !x.bad()) => {
                Some("Changed hostile contacts to red so they stand out as threats.")
            }
            "x246" if contact.is_some_and(|x| !x.good()) => {
                Some("Changed friendly contacts to green so they look friendly.")
            }
            "x245" if contact.is_some_and(|x| x.lit(0.6) != t["Neutral"]) => {
                Some("Changed neutral contacts so they stand apart from friends and foes.")
            }
            "x238" if contact.is_some_and(|x| x.lit(0.6) != t["Wing"]) => {
                Some("Changed wing contacts so you can tell them apart.")
            }
            "x159" if c("z105").is_some_and(|x| !x.bad()) => {
                Some("Changed the depleted shield to red.")
            }
            "x228" if e.mode("z105") != 100 && c("z105").is_some_and(|x| x.red()) => {
                Some("Kept red and orange off working shields.")
            }
            "x203" if e.mode("z105") == 100 && c("z105").is_some_and(|x| x.red()) => {
                Some("Kept red and orange off the full shield ring.")
            }
            "x202" if e.mode("z105") == 100 && c("z105").is_some_and(|x| x.alarm()) => Some(
                "Kept warning red off the middle shield ring. It shows while the shield holds.",
            ),
            "x33" if e.colour(key, "y30", CYAN).is_some_and(|x| x.alarm()) => {
                Some("Kept warning red off the middle ring of the suit shield.")
            }
            "x34" if e.colour(key, "y30", CYAN).is_some_and(|x| x.red()) => {
                Some("Kept red and orange off the full suit shield.")
            }
            "x88" if c("z105").is_some_and(|x| x.red()) => {
                Some("Kept the shield percentage clear of warning colours.")
            }
            "x52" if c("x140").is_some_and(|x| x.good()) => {
                Some("Changed the approach bars to orange. Blue means you are on course.")
            }
            "x39" if c("y75").is_some_and(|x| x.alarm()) => {
                Some("Changed red orbit lines so they do not look like warnings.")
            }
            "x249" if c("y101").is_some_and(|x| x.red()) => {
                Some("Kept red off the aligned landing outline.")
            }
            "x255" if c("x139").is_some_and(|x| x.alarm()) => {
                Some("Kept warning red off the landing grid.")
            }
            "x212" if c("y134").is_some_and(|x| x.alarm()) => {
                Some("Kept warning red off a sound hull.")
            }
            "x216" if c("y135").is_some_and(|x| x.alarm()) => {
                Some("Kept warning red off a full tank.")
            }
            "x72" if c("y101").is_some_and(|x| x.alarm()) => {
                Some("Kept hostile red off neutral targets.")
            }
            "x126" if e.colour(key, "w249", CYAN).is_some_and(|x| x.alarm()) => {
                Some("Kept warning red off the oxygen gauge.")
            }
            "x41" if e.colour(key, "z93", CYAN).is_some_and(|x| x.alarm()) => {
                Some("Changed the red glow to amber. A find is not a warning.")
            }
            "x42" if e.colour(key, "w93", CYAN).is_some_and(|x| x.alarm()) => {
                Some("Changed the red scanner waves to amber. A find is not a warning.")
            }
            "x210" if c("w210").is_some_and(|x| x.alarm()) => {
                Some("Changed the red signals to amber. A find is not a warning.")
            }
            "x211" if c("w210").is_some_and(|x| x.alarm()) => {
                Some("Kept warning red off the scanner's strip. It follows the cockpit's colour.")
            }
            "x204" if t["Main"].alarm() => {
                Some("Kept the red cockpit. Healthy gauges use a calmer colour.")
            }
            _ => None,
        }
    }

    pub(super) fn report(&self, catalog: &[Element], t: &Palette) -> Report {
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
            let correction = if e.horizons {
                None
            } else {
                self.correction(k, t)
            };
            let mut inactive = false;
            let mut note = correction.unwrap_or(e.note).to_string();
            if let Some(mode) = e.switch()
                && correction.is_none()
            {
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
            let mut adjusted = e.action == "adjusted" || correction.is_some();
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
            // A graphics override can reverse contacts without any saved radar settings.
            let contact = match k {
                "x150" => Some("x247"),
                "y151" => Some("x246"),
                _ => None,
            };
            if let Some(contact) = contact
                && self.files.uses_matrix("y139")
                && !self.files.values.contains_key(contact)
                && let Some(change) = self.correction(contact, t)
            {
                note.push(' ');
                note.push_str(change);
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
