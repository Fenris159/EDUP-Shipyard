use crate::{Found, FoundFiles, Matrix, elements::Element, open::Sources, xml};
use serde_json::Value;
use std::collections::BTreeMap;

fn plain(s: &str) -> String {
    let mut rest = s;
    let mut clean = String::new();
    while let Some((head, tail)) = rest.split_once('<') {
        let Some((_, after)) = tail.split_once('>') else {
            break;
        };
        clean.push_str(head);
        rest = after;
    }
    clean.push_str(rest);
    html_escape::decode_html_entities(&clean)
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

pub(super) fn number(s: &str) -> Result<f64, String> {
    s.trim()
        .replace(',', ".")
        .parse::<f64>()
        .ok()
        .filter(|n| n.is_finite() && n.abs() <= 10000.)
        .ok_or_else(|| "Check the theme for an invalid number.".into())
}

fn matrix(values: &BTreeMap<String, f64>) -> Result<Option<[[f64; 3]; 3]>, String> {
    if values.is_empty() {
        return Ok(None);
    }
    let mut out = [[0.; 3]; 3];
    for (i, row) in out.iter_mut().enumerate() {
        for (j, x) in ["x", "y", "z"].iter().enumerate() {
            row[j] = *values
                .get(&format!("{x}{}", 150 + i))
                .ok_or("The colour matrix needs all nine numbers.")?;
        }
    }
    Ok(Some(out))
}

impl FoundFiles {
    pub(super) fn json(&mut self, s: &str) -> Result<Option<String>, String> {
        const BAD: &str = "Check ThemeSettings.json for missing or invalid settings.";
        let d: Value = serde_json::from_str(s.trim_start_matches('\u{feff}')).map_err(|_| BAD)?;
        self.horizons = d["game"]
            .as_str()
            .is_some_and(|s| s.to_ascii_lowercase().contains("horiz"));
        self.title = d["credits"]["theme"]
            .as_str()
            .map(plain)
            .filter(|s| !s.is_empty());
        for g in d["ui_groups"].as_array().ok_or(BAD)? {
            let elements = g.get("Elements").ok_or(BAD)?;
            if elements.is_null() {
                continue;
            }
            for e in elements.as_array().ok_or(BAD)? {
                let mut key = e["Key"]
                    .as_str()
                    .ok_or(BAD)?
                    .split('|')
                    .next()
                    .unwrap_or("")
                    .to_ascii_lowercase();
                // Older templates reuse x72 for the packed colour and its brightness.
                if key == "x72" && e["ValueType"] == "Brightness" {
                    key = "w72".into();
                }
                let v = e["Value"]
                    .as_f64()
                    .filter(|v| (*v >= i32::MIN as f64) && *v <= u32::MAX as f64)
                    .ok_or(BAD)?;
                if key.is_empty() {
                    return Err(BAD.into());
                }
                self.values.insert(key, v);
            }
        }
        if !d["xml_profile"].is_null() {
            let mut values = BTreeMap::new();
            for pair in d["xml_profile"].as_array().ok_or(BAD)? {
                let key = pair["key"].as_str().ok_or(BAD)?.to_ascii_lowercase();
                let v = &pair["value"];
                values.insert(key, number(v.as_str().unwrap_or(&v.to_string()))?);
            }
            self.matrix = matrix(&values)?;
            self.values.extend(values);
        }
        let author = plain(
            d["credits"]["author"]
                .as_str()
                .or_else(|| d["author"].as_str())
                .unwrap_or(""),
        );
        Ok((!matches!(
            author.to_lowercase().as_str(),
            "" | "you" | "me" | "unknown" | "user" | "author"
        ))
        .then_some(author))
    }
}

fn ini(s: &str) -> Result<BTreeMap<String, f64>, String> {
    let mut values = BTreeMap::new();
    for line in s.trim_start_matches('\u{feff}').lines() {
        let line = line.split(';').next().unwrap_or("").trim();
        let Some((k, v)) = line.split_once('=') else {
            continue;
        };
        let key = k.trim().to_ascii_lowercase();
        if matches!(key.as_bytes(),[b'w'..=b'z',digits @ ..] if !digits.is_empty() && digits.iter().all(u8::is_ascii_digit))
        {
            values.insert(key, number(v)?);
        }
    }
    Ok(values)
}

fn srgb(x: f64) -> i64 {
    // EDHM-UI treats out-of-range channels as fully lit.
    let x = if !(0. ..=1.).contains(&x) {
        1.
    } else if x <= 0.0031308 {
        12.92 * x
    } else {
        1.055 * x.powf(1. / 2.4) - 0.055
    };
    (x * 255.).round() as i64
}

impl FoundFiles {
    fn overlay(
        &mut self,
        settings: &BTreeMap<String, f64>,
        catalog: &[Element],
    ) -> Result<(), String> {
        let old_lights = self.values.contains_key("y68") || settings.contains_key("y68");
        for e in catalog
            .iter()
            .filter(|e| e.applies(self.horizons, old_lights) && e.kind != "matrix")
        {
            let key = e.id();
            let old = self.values.get(key).copied();
            let v = if e.kind == "color" {
                let mut parts = e.key.split('|');
                let rgb = [
                    parts.next().and_then(|k| settings.get(k).copied()),
                    parts.next().and_then(|k| settings.get(k).copied()),
                    parts.next().and_then(|k| settings.get(k).copied()),
                ];
                let w = parts.next().and_then(|k| settings.get(k).copied());
                if rgb.iter().all(Option::is_none) && w.is_none() {
                    continue;
                }
                let mut packed = 0;
                for (v, shift) in rgb.into_iter().zip([16, 8, 0]) {
                    let channel = match (v, old) {
                        (Some(n), _) => srgb(n),
                        (None, Some(n)) => (n as i64 >> shift) & 255,
                        _ => return Err(format!("{} needs red, green and blue values.", e.what)),
                    };
                    packed |= channel << shift;
                }
                let alpha_changed = if let Some(w) = w {
                    let a = w.clamp(0., 1.);
                    self.alphas.insert(key.into(), a);
                    old.is_some_and(|n| {
                        let old_a = match (n as i64 >> 24) & 255 {
                            0 => 1.,
                            b => b as f64 / 255.,
                        };
                        (old_a - a).abs() > 1. / 255.
                    })
                } else {
                    false
                };
                if old.is_some_and(|n| n as i64 & 0xffffff == packed) {
                    if alpha_changed {
                        self.ini_wins.insert(key.into());
                    }
                    continue;
                }
                // Keep the JSON alpha byte when the INI only overrides RGB.
                if w.is_none()
                    && let Some(n) = old
                {
                    packed |= n as i64 & (0xff << 24);
                }
                packed as f64
            } else if let Some(&v) = settings.get(key) {
                v
            } else {
                continue;
            };
            if old.is_some_and(|n| n != v) {
                self.ini_wins.insert(key.into());
            }
            self.values.insert(key.into(), v);
        }
        Ok(())
    }

    fn set_matrix(&mut self, m: [[f64; 3]; 3], source: Matrix, origin: &mut Matrix) {
        self.matrix_changed |= self.matrix.is_some_and(|prev| prev != m);
        self.matrix = Some(m);
        self.game_matrix = matches!(
            source,
            Matrix::GraphicsConfiguration | Matrix::GraphicsConfigurationOverride
        );
        *origin = source;
        for (i, row) in m.iter().enumerate() {
            for (key, v) in ["x", "y", "z"].iter().zip(row) {
                self.values.insert(format!("{key}{}", i + 150), *v);
            }
        }
    }
}

pub(super) fn read_theme(
    name: &str,
    files: &Sources,
    catalog: &[Element],
) -> Result<Found, String> {
    let mut data = FoundFiles::default();
    let author = files
        .get("themesettings.json")
        .map(|s| data.json(s))
        .transpose()?
        .flatten();
    let mut origin = if data.matrix.is_some() {
        Matrix::ThemeSettings
    } else {
        Matrix::None
    };
    let mut settings = BTreeMap::new();
    for file in [
        "startup-profile.ini",
        "custom.ini",
        "advanced.ini",
        "suithud.ini",
    ] {
        if let Some(text) = files.get(file) {
            data.horizons |=
                file == "custom.ini" || text.to_ascii_lowercase().contains("edhm horizons");
            settings.extend(ini(text)?);
        }
    }
    data.horizons |= settings.contains_key("w116") || settings.contains_key("x103");
    if let Some(text) = files.get("xml-profile.ini") {
        let profile = ini(text)?;
        if let Some(m) = matrix(&profile)? {
            data.set_matrix(m, Matrix::XmlProfile, &mut origin);
        }
        data.horizons |= profile.contains_key("x158");
        for (k, v) in profile {
            data.values.insert(k, v);
        }
    }
    for source in [
        Matrix::GraphicsConfiguration,
        Matrix::GraphicsConfigurationOverride,
    ] {
        if let Some(text) = files.get(&source.to_string().to_ascii_lowercase())
            && let Some(m) = xml::parse(text)?
        {
            data.set_matrix(m, source, &mut origin);
        }
    }
    data.overlay(&settings, catalog)?;
    let old_lights = data.values.contains_key("y68");
    if old_lights {
        data.inferred_modes.insert("y19".into(), data.mode("y68"));
    }
    // A standalone Advanced.ini can supply RGB but no Startup-Profile mode.
    if !files.contains_key("themesettings.json") && !data.horizons {
        for e in catalog.iter().filter(|e| e.applies(false, old_lights)) {
            if let Some(mode) = e.switch()
                && data.values.contains_key(e.id())
                && !data.values.contains_key(mode)
            {
                let n = match mode {
                    "z105" if data.values.contains_key("x203") => 100,
                    "z105" if data.values.contains_key("x228") => 101,
                    "y136" if data.values.contains_key("x225") => 102,
                    _ => e.custom.first().copied().unwrap_or(100),
                };
                data.inferred_modes.entry(mode.into()).or_insert(n);
            }
        }
    }
    if data.values.is_empty() {
        return Err("No usable EDHM settings were found.".into());
    }
    for e in catalog
        .iter()
        .filter(|e| e.applies(data.horizons, old_lights))
    {
        if let Some(v) = data.values.get(e.id())
            && ((e.kind != "color" && v.abs() > 10000.) || (e.kind == "color" && v.fract() != 0.))
        {
            return Err(format!("Check the value for {}.", e.what));
        }
    }
    let name = if name.is_empty() {
        data.title.as_deref().unwrap_or("EDHM theme")
    } else {
        name
    };
    Ok(Found {
        name: name.into(),
        author,
        files: data,
        matrix: origin,
    })
}
