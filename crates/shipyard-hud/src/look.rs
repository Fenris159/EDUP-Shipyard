use serde::Deserialize;
use serde_json::Value;
use std::collections::{BTreeMap, HashMap};
use std::sync::LazyLock;

mod colour;

#[derive(Deserialize, PartialEq)]
#[serde(rename_all = "lowercase")]
enum Kind {
    Palette,
    Color,
    Matrix,
    Float,
    Switch,
}
use Kind::*;

#[derive(Deserialize)]
struct Meta {
    key: String,
    kind: Kind,
    effects: bool,
    cap: bool,
    h: f32,
    s: f32,
    v: f32,
    a: f32,
    scalar: f32,
    min: f32,
    max: f32,
    // It may be on "Stock" beside the row it follows.
    #[serde(default)]
    game: bool,
    // More brightness than 1 does not show.
    #[serde(default)]
    to_one: bool,
    parent: Option<usize>,
    rest: Option<u8>,
    panel: Option<[usize; 3]>,
    // Of a light in the cockpit: the lights whose colour it can take ("Same as"), and the row for the whole group, which it goes by
    // while it is unset.
    #[serde(default)]
    lights: Vec<usize>,
    whole: Option<usize>,
}

static ROWS: LazyLock<Vec<Meta>> =
    LazyLock::new(|| serde_json::from_str(include_str!("../data/schema.json")).unwrap());
static IDS: LazyLock<HashMap<&str, usize>> = LazyLock::new(|| {
    ROWS.iter()
        .enumerate()
        .map(|(i, m)| (m.key.as_str(), i))
        .collect()
});
fn id(key: &str) -> usize {
    IDS[key]
}

fn canonical(key: &str) -> &str {
    match key {
        "ship_holo_edge" => "own_ship_holo_edge",
        "ship_holo_core" => "own_ship_holo_core",
        "holo_sobel_high" => "nv_ship_edge",
        "holo_sobel_low" => "nv_ship_fill",
        "hud_shield_outer" => "hud_own_shield_outer",
        "hud_shield_mid" => "hud_own_shield_mid",
        "hud_shield_inner" => "hud_own_shield_inner",
        "onfoot_bio_heat_direct" => "dss_heatmap_direct",
        "onfoot_bio_heat_edge" => "dss_heatmap_edge",
        "onfoot_bio_heat_bright" => "dss_heatmap_bright",
        "pwa_low_yield" => "pwa_colour",
        _ => key,
    }
}

const MODES: [&str; 3] = ["stock", "hue_rotate", "colorize"];
// "Stock" on a row that follows another one: the game's own colour, whatever that one is set to. The file says it in a field beside
// the mode, since an older edup-next refuses a mode it does not know.
// A light in the cockpit has it only with a brightness or opacity of the player's: the game's colour, dimmed.
const GAME: usize = 3;
const LIGHT_BRIGHTNESS: f32 = 3.;
const EFFECTS: [&str; 7] = [
    "none",
    "vert_gradient",
    "horiz_gradient",
    "diag_gradient",
    "radial_gradient",
    "two_tone_luma",
    "scanline_pulse",
];
const CAPS: [&str; 3] = ["single", "bands", "gradient"];

#[derive(Clone, Copy, Debug, PartialEq)]
struct Row {
    set: bool,
    mode: usize,
    h: f32,
    s: f32,
    v: f32,
    brightness: f32,
    alpha: f32,
    scalar: f32,
    flag: bool,
    from_theme: bool,
    effect: usize,
    strength: f32,
    speed: f32,
    cap: usize,
    h2: f32,
    s2: f32,
    v2: f32,
    h3: f32,
    s3: f32,
    v3: f32,
    link: Option<usize>,
    // The row whose opacity this one is drawn at, when a theme gave it a colour of its own.
    alpha_from: Option<usize>,
}

impl Meta {
    fn stock(&self) -> Row {
        Row {
            set: false,
            mode: 0,
            h: self.h,
            s: self.s,
            v: self.v,
            brightness: 1.,
            alpha: self.a,
            scalar: self.scalar,
            flag: self.scalar >= 0.5,
            from_theme: false,
            effect: 0,
            strength: 0.75,
            speed: 1.,
            cap: 0,
            h2: if self.cap { 55. } else { 195. },
            s2: 0.9,
            v2: 1.,
            h3: if self.cap { 270. } else { 120. },
            s3: 1.,
            v3: 1.,
            link: None,
            alpha_from: None,
        }
    }
    fn map(&self) -> bool {
        matches!(self.key.as_str(), "sf_galaxy_map" | "sf_system_map")
    }
    fn coloured(&self) -> bool {
        matches!(self.kind, Palette | Color)
    }
    fn light(&self) -> bool {
        !self.lights.is_empty()
    }
    fn panel_base(&self) -> bool {
        self.panel.is_some_and(|p| ROWS[p[0]].key == self.key)
    }
}

fn hue(h: f32) -> f32 {
    if !h.is_finite() {
        return 0.;
    }
    let h = h % 360.;
    let h = if h < 0. { h + 360. } else { h };
    if h >= 360. { 0. } else { h }
}
fn limit(x: f32, lo: f32, hi: f32, fallback: f32) -> f32 {
    if !x.is_finite() {
        fallback
    } else if x <= lo {
        lo
    } else {
        x.min(hi)
    }
}
fn positive(x: f32, fallback: f32) -> f32 {
    if !x.is_finite() {
        fallback
    } else if x < 0. {
        0.
    } else {
        x
    }
}
fn choice(value: &Value, names: &[&str], aliases: &[&str]) -> Option<usize> {
    if let Some(n) = value.as_u64() {
        return (!aliases.is_empty() && n < names.len() as u64).then_some(n as usize);
    }
    let s = value.as_str()?;
    names
        .iter()
        .position(|&n| n == s)
        .or_else(|| aliases.iter().position(|&n| n == s))
}

type Fields = Vec<(String, String)>;

impl Row {
    fn is_game(&self) -> bool {
        self.set && self.mode == GAME
    }
    fn has_colour(&self) -> bool {
        self.set && self.mode != GAME
    }

    fn clean(&mut self, m: &Meta) {
        if m.light() {
            self.brightness = limit(self.brightness, 0., LIGHT_BRIGHTNESS, 1.);
            self.alpha = limit(self.alpha, 0., 1., m.a);
        }
        if self.mode == GAME {
            let was = *self;
            let dimmed = (was.brightness - 1.).abs() > 1e-3 || (was.alpha - 1.).abs() > 1e-3;
            *self = m.stock();
            if was.set && (m.game || m.light() && dimmed) {
                self.set = true;
                self.mode = GAME;
                if m.parent.is_some() || m.light() {
                    self.alpha = was.alpha;
                }
                if m.light() {
                    self.brightness = was.brightness;
                } else if was.link.is_some() {
                    self.link = was.link;
                    self.flag = was.flag;
                }
            }
        }
        self.h = hue(self.h);
        self.s = limit(self.s, 0., 1., 0.);
        self.v = positive(self.v, m.v);
        self.brightness = positive(self.brightness, 1.);
        if m.to_one {
            self.brightness = self.brightness.min(1.);
        }
        self.alpha = positive(self.alpha, m.a);
        self.scalar = limit(self.scalar, m.min, m.max, m.min);
        self.from_theme &= self.set && m.kind == Float;
        if m.key == "radar_edge_aa" {
            self.scalar = if self.flag { 1. } else { 0. };
        }
        self.h2 = hue(self.h2);
        self.s2 = limit(self.s2, 0., 1., 0.);
        self.v2 = positive(self.v2, 1.);
        self.strength = limit(self.strength, 0., 2., 0.75);
        self.speed = limit(self.speed, 0., 10., 1.);
        if m.cap {
            self.h3 = hue(self.h3);
            self.s3 = limit(self.s3, 0., 1., 0.);
            self.v3 = positive(self.v3, 1.);
        }
        if let Some(to) = self.link {
            let panel =
                m.panel_base() && ROWS[to].key != m.key && ROWS[to].panel_base() && !ROWS[to].map();
            if !self.set || !(panel || m.lights.contains(&to)) {
                self.link = None;
            }
        }
        if let Some(from) = self.alpha_from
            && (!self.set || ROWS[from].key == m.key || !m.coloured() || !ROWS[from].coloured())
        {
            self.alpha_from = None;
        }
    }

    fn parse(
        m: &Meta,
        fields: &serde_json::Map<String, Value>,
        extras: &mut Fields,
    ) -> Result<Self, String> {
        let mut row = m.stock();
        row.set = true;
        let mut game = false;
        for (key, v) in fields {
            let invalid = || format!("Check {} in {}.", key, m.key);
            let num = || v.as_f64().map(|x| x as f32).ok_or_else(invalid);
            match key.as_str() {
                "overridden" => row.set = v.as_bool().ok_or_else(invalid)?,
                "mode" => {
                    row.mode = choice(v, &MODES, &["Stock", "HueRotate", "Colorize"])
                        .ok_or_else(invalid)?
                }
                "stock" => game = v.as_bool().ok_or_else(invalid)?,
                "h" => row.h = num()?,
                "s" => row.s = num()?,
                "v" => row.v = num()?,
                "brightness" => row.brightness = num()?,
                "alpha" => row.alpha = num()?,
                "scalar" => row.scalar = num()?,
                "flag" => row.flag = v.as_bool().ok_or_else(invalid)?,
                "from_theme" => row.from_theme = v.as_bool().ok_or_else(invalid)?,
                "effect_mode" => {
                    row.effect = if matches!(v.as_str(), Some("solid" | "Solid")) {
                        0
                    } else {
                        choice(
                            v,
                            &EFFECTS,
                            &[
                                "None",
                                "VertGradient",
                                "HorizGradient",
                                "DiagGradient",
                                "RadialGradient",
                                "TwoToneLuma",
                                "ScanlinePulse",
                            ],
                        )
                        .ok_or_else(invalid)?
                    }
                }
                "h2" => row.h2 = num()?,
                "s2" => row.s2 = num()?,
                "v2" => row.v2 = num()?,
                "effect_strength" => row.strength = num()?,
                "effect_speed" => row.speed = num()?,
                "cap_mode" if m.cap => row.cap = choice(v, &CAPS, &[]).ok_or_else(invalid)?,
                "h3" if m.cap => row.h3 = num()?,
                "s3" if m.cap => row.s3 = num()?,
                "v3" if m.cap => row.v3 = num()?,
                "colours_from" => row.link = v.as_str().and_then(|s| IDS.get(s).copied()),
                "alpha_from" => row.alpha_from = v.as_str().and_then(|s| IDS.get(s).copied()),
                _ => extras.push((key.clone(), v.to_string())),
            }
        }
        if game && row.set {
            row.mode = GAME;
        }
        if m.key == "radar_edge_aa" && fields.contains_key("scalar") {
            row.flag = row.scalar > 0.;
        }
        let only_linked = fields.contains_key("colours_from") && !row.flag;
        row.clean(m);
        if only_linked && row.link.is_none() {
            if m.light() {
                row.mode = GAME;
                row.clean(m);
            } else if m.kind == Palette {
                row = m.stock();
            }
        }
        Ok(row)
    }

    fn write(&self, out: &mut String, m: &Meta) {
        out.push_str("\n      \"overridden\": true,\n      \"mode\": \"");
        out.push_str(if self.is_game() {
            "stock"
        } else {
            MODES[self.mode]
        });
        out.push('"');
        if self.is_game() {
            out.push_str(",\n      \"stock\": true");
        }
        for (key, x) in [
            ("h", self.h),
            ("s", self.s),
            ("v", self.v),
            ("brightness", self.brightness),
            ("alpha", self.alpha),
            ("scalar", self.scalar),
        ] {
            number(out, key, x);
        }
        out.push_str(",\n      \"flag\": ");
        out.push_str(if self.flag { "true" } else { "false" });
        if self.from_theme {
            out.push_str(",\n      \"from_theme\": true");
        }
        if m.effects || m.cap {
            if m.effects {
                out.push_str(",\n      \"effect_mode\": \"");
                out.push_str(EFFECTS[self.effect]);
            } else {
                out.push_str(",\n      \"cap_mode\": \"");
                out.push_str(CAPS[self.cap]);
            }
            out.push('"');
            number(out, "h2", self.h2);
            number(out, "s2", self.s2);
            number(out, "v2", self.v2);
            if m.effects {
                number(out, "effect_strength", self.strength);
                number(out, "effect_speed", self.speed);
            } else {
                number(out, "h3", self.h3);
                number(out, "s3", self.s3);
                number(out, "v3", self.v3);
            }
        }
        if let Some(to) = self.link {
            out.push_str(",\n      \"colours_from\": \"");
            out.push_str(&ROWS[to].key);
            out.push('"');
        }
        if let Some(from) = self.alpha_from {
            out.push_str(",\n      \"alpha_from\": \"");
            out.push_str(&ROWS[from].key);
            out.push('"');
        }
    }
}

fn number(out: &mut String, key: &str, x: f32) {
    out.push_str(",\n      \"");
    out.push_str(key);
    out.push_str("\": ");
    float(out, x);
}

// Start with six rounded digits, then use %g's cutoffs and exponent width.
// Rust's default Display instead chooses the shortest round-tripping decimal.
pub(crate) fn float(out: &mut String, x: f32) {
    use std::fmt::Write;
    if !x.is_finite() {
        out.push('0');
        return;
    }
    if x.is_sign_negative() {
        out.push('-');
    }
    let x = x.abs();
    if x == 0. {
        out.push('0');
        return;
    }
    if x == 1. {
        out.push('1');
        return;
    }
    if x < 1e6 && x.fract() == 0. {
        write!(out, "{}", x as u32).unwrap();
        return;
    }
    let scientific = format!("{x:.5e}");
    let (mantissa, exp) = scientific.split_once('e').unwrap();
    let e = exp.parse::<i32>().unwrap();
    let m = mantissa.trim_end_matches('0').trim_end_matches('.');
    if !(-4..6).contains(&e) {
        write!(out, "{m}e{e:+03}").unwrap();
        return;
    }
    if e < 0 {
        out.push_str(&"0.000"[..(1 - e) as usize]);
        out.push_str(&m[..1]);
        if m.len() > 1 {
            out.push_str(&m[2..]);
        }
    } else {
        let split = e as usize + 2;
        out.push_str(&mantissa[..1]);
        out.push_str(&mantissa[2..split]);
        if split < m.len() {
            out.push('.');
            out.push_str(&m[split..]);
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Look {
    rows: Vec<Row>,
    unknown: Fields,
    extras: BTreeMap<usize, Fields>,
}

/// The rows that an edup-next does not know yet. Its program file has the names of those that it knows as plain text. None: this is
/// no edup-next with a HUD Customizer.
pub(crate) fn unknown_to(program: &[u8]) -> Option<Vec<usize>> {
    let mut known = vec![false; ROWS.len()];
    for text in program.split(|&b| b == 0) {
        if (4..=48).contains(&text.len())
            && let Some(&i) = str::from_utf8(text).ok().and_then(|key| IDS.get(key))
        {
            known[i] = true;
        }
    }
    known[id("sf_cockpit_hud")].then(|| (0..ROWS.len()).filter(|&i| !known[i]).collect())
}

pub(crate) fn hash(text: &str) -> String {
    hash_bytes(text.as_bytes())
}

pub(crate) fn hash_bytes(bytes: &[u8]) -> String {
    let h = bytes.iter().fold(14695981039346656037u64, |h, &b| {
        (h ^ b as u64).wrapping_mul(1099511628211)
    });
    format!("{h:016x}")
}

impl Look {
    pub fn stock() -> Self {
        Self {
            rows: ROWS.iter().map(Meta::stock).collect(),
            unknown: vec![],
            extras: BTreeMap::new(),
        }
    }
    pub fn from_params(params: &Value) -> Result<Self, String> {
        let params = params
            .as_object()
            .ok_or("The HUD params must be an object.")?;
        let mut look = Self::stock();
        for (key, row) in params {
            let fields = row.as_object().ok_or_else(|| {
                format!("Check the settings for {key}. Each row must be an object.")
            })?;
            let name = canonical(key);
            let Some(&i) = IDS.get(name) else {
                look.unknown.push((key.clone(), row.to_string()));
                continue;
            };
            if key != name && params.contains_key(name) {
                continue;
            }
            let mut extras = vec![];
            look.rows[i] = Row::parse(&ROWS[i], fields, &mut extras)?;
            if !extras.is_empty() {
                look.extras.insert(i, extras);
            }
        }
        look.break_light_loops();
        Ok(look)
    }
    pub fn params_text(&self) -> String {
        self.text(true)
    }
    fn text(&self, with_unknown: bool) -> String {
        let mut out = String::with_capacity(1024);
        out.push_str("  \"params\": {");
        let mut sep = "\n    ";
        for (i, row) in self.rows.iter().enumerate() {
            let extras = if with_unknown {
                self.extras.get(&i)
            } else {
                None
            };
            if !row.set && extras.is_none() {
                continue;
            }
            out.push_str(sep);
            sep = ",\n    ";
            out.push('"');
            out.push_str(&ROWS[i].key);
            out.push_str("\": {");
            if row.set {
                row.write(&mut out, &ROWS[i]);
            } else {
                out.push_str("\n      \"overridden\": false");
            }
            if let Some(fields) = extras {
                for (key, value) in fields {
                    out.push_str(",\n      ");
                    out.push_str(&Value::String(key.clone()).to_string());
                    out.push_str(": ");
                    out.push_str(value);
                }
            }
            out.push_str("\n    }");
        }
        if with_unknown {
            for (key, raw) in &self.unknown {
                out.push_str(sep);
                sep = ",\n    ";
                out.push_str(&Value::String(key.clone()).to_string());
                out.push_str(": ");
                out.push_str(raw);
            }
        }
        if sep.starts_with(',') {
            out.push_str("\n  ");
        }
        out.push('}');
        out
    }
    pub fn hash(&self) -> String {
        hash(&self.text(false))
    }
    pub(crate) fn clear_analysis(&mut self) {
        let i = id("sf_analysis_hud");
        self.rows[i] = ROWS[i].stock();
    }
    pub fn apply_theme(&mut self, theme: &Look) {
        self.clear_analysis();
        let bracket_follows = self.on("radar_bracket_match_radar");
        let reticles_follow = self.on("reticles_match_radar");
        let reticles = id("reticle_hostile")..=id("reticle_wing");
        let sets = |i: usize| {
            theme.rows[i].set
                && !(bracket_follows && ROWS[i].key == "radar_selected_bracket")
                && !(reticles_follow && reticles.contains(&i))
        };
        // The links between panels go with the old colours, so what a row follows is looked up without them.
        let unlinked = Look {
            rows: (0..ROWS.len()).map(|i| self.drawn(i)).collect(),
            ..Look::stock()
        };
        let mut chosen = vec![];
        for (i, m) in ROWS.iter().enumerate() {
            if !m.coloured() || m.key == "sf_analysis_hud" {
                continue;
            }
            let drawn = unlinked.rows[i];
            let (alpha, from) = if drawn.set {
                (drawn.alpha, drawn.alpha_from)
            } else if sets(i) {
                (self.shown(i).alpha, unlinked.source(i))
            } else {
                continue;
            };
            // A row without a colour in this theme follows the other one anyway.
            if (alpha - m.a).abs() > 1e-3 && (sets(i) || from.is_none()) {
                chosen.push((i, alpha, from));
            }
        }
        for (i, row) in self.rows.iter_mut().enumerate() {
            let m = &ROWS[i];
            match m.kind {
                Float if !row.set || row.from_theme => {
                    *row = if theme.rows[i].set {
                        theme.rows[i]
                    } else {
                        m.stock()
                    };
                    row.from_theme = row.set;
                    row.clean(m);
                }
                Palette | Color | Matrix => {
                    *row = if sets(i) {
                        theme.rows[i]
                    } else if m.light() && (row.is_game() || row.link.is_some()) {
                        // The theme has no colour for this light, so it gets the game's and stays as bright as the player has it.
                        Row {
                            mode: GAME,
                            link: None,
                            ..*row
                        }
                    } else {
                        m.stock()
                    };
                    // Under the next theme a theme's opacity would count as one the player chose.
                    row.alpha = m.a;
                    row.alpha_from = None;
                    row.clean(m);
                }
                _ => {}
            }
        }
        // Parents must have their final colours before an opacity-only child reads them.
        for (i, alpha, from) in chosen {
            let m = &ROWS[i];
            let mut row = self.rows[i];
            if !row.set {
                row = if m.light() {
                    Row {
                        mode: GAME,
                        ..m.stock()
                    }
                } else {
                    self.shown(i)
                };
                if m.kind == Palette && row.mode == 0 {
                    row.mode = 1;
                    (row.h, row.s, row.v) = (m.h, m.s, m.v);
                }
                row.set = true;
            }
            row.alpha = alpha;
            row.alpha_from = from;
            row.clean(m);
            self.rows[i] = row;
        }
        self.break_light_loops();
    }
}

#[derive(Clone, Debug)]
pub struct Theme {
    pub name: String,
    pub sparse: bool,
    pub author: Option<String>,
    pub look: Look,
}

#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub struct Swatches {
    pub cockpit: [u8; 3],
    pub panel: [u8; 3],
    pub text: [u8; 3],
    pub info: [u8; 3],
    pub arc: [u8; 3],
    pub ammo: [u8; 3],
    pub analysis: [u8; 3],
    pub shield: [u8; 3],
    pub hostile: [u8; 3],
    pub friendly: [u8; 3],
}

impl Theme {
    pub fn swatches(&self) -> Swatches {
        self.look.swatches()
    }
}

pub fn builtin() -> &'static [Theme] {
    static BUILTINS: LazyLock<Vec<Theme>> = LazyLock::new(|| {
        let data: Vec<Value> = serde_json::from_str(include_str!("../data/presets.json")).unwrap();
        data.iter()
            .map(|v| Theme {
                name: v["name"].as_str().unwrap().into(),
                sparse: true,
                author: None,
                look: Look::from_params(&v["file"]["params"]).unwrap(),
            })
            .collect()
    });
    &BUILTINS
}

impl Look {
    pub(crate) fn read_params(
        params: &Value,
        raw: Option<&serde_json::value::RawValue>,
    ) -> Result<Self, String> {
        let mut look = Self::from_params(params)?;
        if let Some(raw) = raw
            && (!look.unknown.is_empty() || !look.extras.is_empty())
        {
            let rows = crate::files::raw_fields(raw);
            for (key, text) in &mut look.unknown {
                *text = rows[key].get().into();
            }
            for (key, raw) in rows {
                if canonical(&key) != key && params.get(canonical(&key)).is_some() {
                    continue;
                }
                if let Some(i) = IDS.get(canonical(&key))
                    && let Some(extra) = look.extras.get_mut(i)
                {
                    let fields = crate::files::raw_fields(raw);
                    for (k, text) in extra {
                        if let Some(value) = fields.get(k) {
                            *text = value.get().into();
                        }
                    }
                }
            }
        }
        Ok(look)
    }
    /// For an edup-next that does not know these rows: because of them it would call the look edited, and it would drop them when it saves.
    /// The lights that it does know cannot follow others there, and one that is only dimmed has a colour all the same.
    pub(crate) fn leave_out(&mut self, unknown: &[usize]) {
        for &i in unknown {
            self.rows[i] = ROWS[i].stock();
            self.extras.remove(&i);
        }
        for (m, row) in ROWS.iter().zip(&mut self.rows) {
            if m.lights.iter().any(|light| unknown.contains(light)) {
                row.link = None;
                if row.is_game() {
                    *row = Row {
                        set: (row.alpha - m.a).abs() > 1e-3,
                        alpha: row.alpha,
                        ..m.stock()
                    };
                }
            }
        }
    }
    pub(crate) fn is_empty(&self) -> bool {
        self.unknown.is_empty() && self.extras.is_empty() && !self.rows.iter().any(|r| r.set)
    }
    pub(crate) fn preserve(&mut self, old: &Self) {
        fn merge(new: &mut Fields, old: &Fields) {
            if new.is_empty() || new == old {
                new.clone_from(old);
                return;
            }
            for (key, v) in old {
                if let Some((_, value)) = new.iter_mut().find(|(k, _)| k == key) {
                    *value = v.clone();
                } else {
                    new.push((key.clone(), v.clone()));
                }
            }
        }
        merge(&mut self.unknown, &old.unknown);
        for (i, fields) in &old.extras {
            merge(self.extras.entry(*i).or_default(), fields);
        }
    }

    pub(crate) fn render(&self) -> (String, String) {
        let text = self.params_text();
        let digest = if self.unknown.is_empty() && self.extras.is_empty() {
            hash(&text)
        } else {
            self.hash()
        };
        (text, digest)
    }
}
