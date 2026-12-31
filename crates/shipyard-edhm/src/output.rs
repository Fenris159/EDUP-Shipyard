use crate::{
    colour::{Colour as C, ORANGE, Surface},
    palette::Palette,
};
use serde::Deserialize;
use std::collections::BTreeMap;

#[derive(Default)]
pub(crate) struct Rows {
    pub colours: BTreeMap<String, C>,
    pub bars: Option<(&'static str, [C; 3])>,
    pub numbers: BTreeMap<&'static str, f64>,
}

#[derive(Deserialize)]
struct Row<'a> {
    key: &'a str,
    kind: &'a str,
    part: bool,
    scalar: f64,
    min: f64,
    max: f64,
}

#[derive(Deserialize)]
struct Paint<'a>(&'a str, &'a str, f64, f64, f64, f64);

fn short(x: f64) -> String {
    format!("{x:.3}")
        .trim_end_matches('0')
        .trim_end_matches('.')
        .to_owned()
}

fn hsv(C(h, s, v): C, n: &str, bar: bool) -> String {
    let mut hue = format!("{h:.1}");
    if hue == "360.0" && !bar {
        hue = "0".into();
    }
    let h = hue.trim_end_matches(".0");
    format!(
        r#""h{n}": {h}, "s{n}": {}, "v{n}": {}"#,
        short(s.min(1.)),
        short(v.min(1.))
    )
}

/// The settings with which a panel's hue turn makes the game's orange this number: hue, saturation and strength. The turn keeps white, so a pale
/// colour needs less saturation and more strength than its own.
fn turn(pick: C) -> (C, f64) {
    const LUMA: f64 = 0.2126 + 0.7152 * ORANGE[1];
    // White would need 1.9. But this lifts all of the panel, and greyed-out text must not look like live text.
    const MOST: f64 = 1.6;
    let split = |rgb: [f64; 3]| {
        let mean = rgb.iter().sum::<f64>() / 3.;
        let [r, g, b] = rgb;
        let (x, y) = (r - (g + b) / 2., (g - b) * 0.75f64.sqrt());
        (mean, x.hypot(y), y.atan2(x).to_degrees())
    };
    let (own, own_colour, own_angle) = split(ORANGE);
    let (mean, colour, angle) = split(pick.rgb());
    let ratio = if mean > 0. { colour / mean } else { 0. };
    let s = (ratio * LUMA / (own_colour + ratio * (LUMA - own))).clamp(0., 1.);
    let h = if colour > 1e-6 {
        (26.4 + angle - own_angle).rem_euclid(360.)
    } else {
        0.
    };
    // As bright in the strongest channel.
    let turned = |shift: f64| {
        (1. - s) * LUMA + s * (own + own_colour * 2. / 3. * (angle + shift).to_radians().cos())
    };
    let most = turned(0.).max(turned(-120.)).max(turned(120.));
    let strength = (pick.2 / most).min(MOST);
    (C(h, s, strength.min(1.)), strength.max(1.))
}

impl Rows {
    pub fn paint(tones: &Palette) -> Self {
        let mut out = Rows::default();
        let rules: Vec<Paint> = serde_json::from_str(include_str!("../data/paint.json")).unwrap();
        for Paint(key, tone, val, sat, scale, hue) in rules {
            let surface = Surface::of(key);
            let C(h, s, v) = surface.pick(tones[tone]);
            out.colours.insert(
                key.into(),
                surface.seen(C(
                    if hue >= 0. { hue } else { h },
                    if sat >= 0. {
                        sat.min(1.4 * s)
                    } else {
                        s * scale
                    },
                    if val >= 0. { val } else { v },
                )),
            );
        }
        out
    }

    fn body(&self, row: &Row) -> Option<String> {
        let key = row.key;
        if let Some((mode, [a, b, c])) = self.bars
            && matches!(key, "hud_cap_sys" | "hud_cap_eng" | "hud_cap_wep")
        {
            let [a, b, c] = [a, b, c].map(|x| Surface::Panel.pick(x));
            return Some(format!(
                r#""cap_mode": "{mode}", {}, {}, {}"#,
                hsv(a, "", true),
                hsv(b, "2", true),
                hsv(c, "3", true)
            ));
        }
        if let Some(&x) = self.numbers.get(key) {
            let x = format!("{:.2}", x.clamp(row.min, row.max))
                .parse::<f64>()
                .ok()?;
            return ((x - row.scalar).abs() > 0.01).then(|| format!(r#""scalar": {}"#, short(x)));
        }
        let c = Surface::of(key).pick(*self.colours.get(key)?);
        if row.kind == "palette" {
            let (c, bright) = turn(c);
            let mut body = format!(r#""mode": "hue_rotate", {}"#, hsv(c, "", false));
            if bright > 1. {
                body.push_str(&format!(r#", "brightness": {}"#, short(bright)));
            }
            return Some(body);
        }
        let mut body = hsv(c, "", false);
        if row.part {
            body.insert_str(0, r#""mode": "colorize", "#);
        }
        Some(body)
    }

    pub fn text(&self, name: &str, author: Option<&str>) -> String {
        let mut credits = format!(r#""theme": {}"#, serde_json::json!(name));
        if let Some(author) = author {
            credits.push_str(&format!(r#", "author": {}"#, serde_json::json!(author)));
        }
        // The pack emits numbers, then ordinary colours, then individual HUD parts, in table order.
        let mut schema: Vec<Row> =
            serde_json::from_str(include_str!("../../shipyard-hud/data/schema.json")).unwrap();
        schema.sort_by_key(|r| (r.kind != "float", r.part));
        let lines = schema
            .iter()
            .filter_map(|r| {
                self.body(r)
                    .map(|body| format!(r#"    "{}": {{{body}}}"#, r.key))
            })
            .collect::<Vec<_>>()
            .join(",\n");
        format!(
            r#"{{
  "version": 2,
  "theme": true,
  "credits": {{{credits}, "source": "EDHM-UI community theme"}},
  "params": {{
{lines}
  }}
}}
"#
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // A pure green or blue is out of reach, as the game's orange is less pure: there only the hue is right.
    #[test]
    fn a_hue_turn_makes_the_picked_number_of_the_games_orange() {
        for pick in [
            [0.25, 1., 0.25],
            [0.2, 0.4, 1.],
            [0.8, 0.7, 0.65],
            [0.6, 0.15, 0.15],
            [0.5, 0.5, 0.5],
            ORANGE,
        ] {
            let (C(h, s, v), bright) = turn(C::hsv(pick));
            // The turn itself: around the grey axis, on the orange with less saturation.
            let grey = 0.2126 + 0.7152 * ORANGE[1];
            let x = ORANGE.map(|c| (grey + s * (c - grey)) * v * bright);
            let (sin, cos) = (h - 26.4).to_radians().sin_cos();
            let mean = x.iter().sum::<f64>() / 3.;
            for i in 0..3 {
                let cross = (x[(i + 2) % 3] - x[(i + 1) % 3]) / 3f64.sqrt();
                let got = mean + (x[i] - mean) * cos + cross * sin;
                assert!(
                    (got - pick[i]).abs() < 0.002,
                    "{pick:?}: {got} for {}",
                    pick[i]
                );
            }
        }
    }
}
