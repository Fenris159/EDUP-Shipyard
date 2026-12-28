use crate::{colour::Colour as C, palette::Palette};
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

impl Rows {
    pub fn paint(tones: &Palette) -> Self {
        let mut out = Rows::default();
        let rules: Vec<Paint> = serde_json::from_str(include_str!("../data/paint.json")).unwrap();
        for Paint(key, tone, val, sat, scale, hue) in rules {
            let C(h, s, v) = tones[tone];
            out.colours.insert(
                key.into(),
                C(
                    if hue >= 0. { hue } else { h },
                    if sat >= 0. {
                        sat.min(1.4 * s)
                    } else {
                        s * scale
                    },
                    if val >= 0. { val } else { v },
                ),
            );
        }
        out
    }

    fn body(&self, row: &Row) -> Option<String> {
        let key = row.key;
        if let Some((mode, [a, b, c])) = self.bars
            && matches!(key, "hud_cap_sys" | "hud_cap_eng" | "hud_cap_wep")
        {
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
        let &c = self.colours.get(key)?;
        let mut body = hsv(c, "", false);
        if row.kind == "palette" {
            body.insert_str(0, r#""mode": "hue_rotate", "#);
            let light = (1.5 - c.1).clamp(1., 1.35);
            if light > 1. {
                body.push_str(&format!(r#", "brightness": {}"#, short(light)));
            }
        } else if row.part {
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
