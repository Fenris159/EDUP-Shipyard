use super::*;

fn rgb(row: Row) -> [f32; 3] {
    let h = row.h / 60.;
    let c = row.v * row.s;
    let x = c * (1. - (h % 2. - 1.).abs());
    let m = row.v - c;
    match h as u32 {
        0 => [c, x, 0.],
        1 => [x, c, 0.],
        2 => [0., c, x],
        3 => [0., x, c],
        4 => [x, 0., c],
        _ => [c, 0., x],
    }
    .map(|v| v + m)
}

fn set_rgb(row: &mut Row, [r, g, b]: [f32; 3]) {
    let v = r.max(g).max(b);
    let d = v - r.min(g).min(b);
    row.h = if d <= 1e-6 {
        0.
    } else if v == r {
        hue(60. * (((g - b) / d) % 6.))
    } else if v == g {
        hue(60. * ((b - r) / d + 2.))
    } else {
        hue(60. * ((r - g) / d + 4.))
    };
    row.s = if v > 1e-6 { (d / v).clamp(0., 1.) } else { 0. };
    row.v = v;
}

fn through(source: Row, [r, g, b]: [f32; 3]) -> [f32; 3] {
    let weights = [0.2126, 0.7152, 0.0722];
    let matrix = match source.mode {
        1 => {
            let delta = source.h - 26.4;
            let radians = if delta.abs() < 1e-5 {
                0.
            } else {
                f64::from(delta).to_radians()
            };
            let cos = radians.cos() as f32;
            let sin = 0.57735026 * radians.sin() as f32;
            let t = (1. - cos) * (1. / 3.);
            let (a, b, c) = (cos + t, t - sin, t + sin);
            [[a, b, c], [c, a, b], [b, c, a]].map(|rotation| {
                std::array::from_fn(|j| {
                    let sat = |i| (1. - source.s) * weights[j] + if i == j { source.s } else { 0. };
                    source.v * (rotation[0] * sat(0) + rotation[1] * sat(1) + rotation[2] * sat(2))
                })
            })
        }
        2 => rgb(source).map(|x| weights.map(|w| w * x)),
        _ => return [r, g, b],
    };
    matrix.map(|[x, y, z]| (x * r + y * g + z * b).max(0.))
}

const CONTACTS: [&str; 4] = [
    "radar_hostile",
    "radar_friendly",
    "radar_neutral",
    "radar_wing",
];
// What looks like another contact on the radar until it has a colour of its own.
const LIKE: [(&str, &str); 6] = [
    ("radar_limpet", "radar_neutral"),
    ("radar_missile", "radar_neutral"),
    ("radar_player_hostile", "radar_hostile"),
    ("radar_player_friendly", "radar_friendly"),
    ("radar_player_neutral", "radar_neutral"),
    ("radar_player_wing", "radar_wing"),
];
fn contact(i: usize) -> bool {
    (id("radar_hostile")..=id("radar_cargo_wake")).contains(&i)
}
fn shield(key: &str) -> bool {
    (id("hud_own_shield_outer")..=id("hud_tgt_shield_inner")).contains(&id(key))
}
fn module(key: &str) -> bool {
    (id("hud_analysis_arc_left")..=id("hud_analysis_ammo_right")).contains(&id(key))
}
fn accent(key: &str) -> bool {
    matches!(
        key,
        "hud_warning_alert" | "hud_analysis_accent" | "hud_friendly_accent"
    )
}
fn native(key: &str) -> bool {
    shield(key) || module(key) || accent(key) || key.starts_with("hud_law_")
}
fn native_rgb(m: &Meta) -> [f32; 3] {
    if shield(&m.key) {
        [130. / 255., 1., 1.]
    } else {
        rgb(m.stock())
    }
}

fn chain_end(start: usize, next: impl Fn(usize) -> Option<usize>) -> usize {
    let mut seen = vec![];
    let mut at = start;
    while let Some(to) = next(at) {
        seen.push(at);
        if seen.contains(&to) {
            return to;
        }
        at = to;
    }
    at
}

fn panel_colour(m: &Meta, panel: Row) -> [f32; 3] {
    let input = native_rgb(m);
    let turned = panel.mode == 1 && ((panel.h - 26.4).abs() > 1e-3 || (panel.s - 1.).abs() > 1e-3);
    // A panel that is only dimmed dims every colour in it.
    if !turned && panel.mode != 2 && panel.effect == 0 {
        return through(panel, input);
    }
    if m.key.starts_with("hud_law_") {
        return input;
    }
    let result = through(panel, input);
    // Of the fixed native HUD colours only the shield's cyan is inside
    // the cockpit's Colorize band. A hue turn protects all of them.
    if !turned && shield(&m.key) {
        return result;
    }
    std::array::from_fn(|i| (result[i] + (input[i] - result[i])).max(0.))
}

impl Look {
    pub(super) fn on(&self, key: &str) -> bool {
        let row = self.rows[id(key)];
        row.set && row.flag
    }

    fn link_end(&self, base: usize) -> usize {
        chain_end(base, |at| self.rows[at].link)
    }

    // The light whose colour this one takes: the one it is linked to, or while it is unset the row for its whole group.
    fn light_link(&self, i: usize) -> Option<usize> {
        let row = self.rows[i];
        let whole = ROWS[i].whole.filter(|&whole| self.rows[whole].has_colour());
        row.link.or(whole.filter(|_| !row.set))
    }

    // Lights that follow each other in a circle, as a file can have them, or as they become when a light between them loses its colour:
    // each goes back to its own colour, or else to the game's.
    pub(super) fn break_light_loops(&mut self) {
        let looped = |&i: &usize| {
            let mut at = self.rows[i].link;
            for _ in 0..ROWS.len() {
                match at {
                    Some(next) if next != i => at = self.light_link(next),
                    _ => break,
                }
            }
            at == Some(i)
        };
        let lights = (0..ROWS.len()).filter(|&i| ROWS[i].light());
        for i in lights.filter(looped).collect::<Vec<_>>() {
            let row = &mut self.rows[i];
            row.link = None;
            if !row.flag {
                row.mode = GAME;
            }
            row.clean(&ROWS[i]);
        }
    }

    pub(super) fn held(&self, i: usize, drawn: bool) -> Option<usize> {
        let secondary = ROWS[i].key == "sf_menus_secondary";
        let part = if secondary { id("sf_menus") } else { i };
        let Some([base, font, icon]) = ROWS[part].panel else {
            return Some(i);
        };
        let end = self.link_end(base);
        if end == base {
            return Some(i);
        }
        if secondary && !drawn {
            return None;
        }
        let [b, f, c] = ROWS[end].panel?;
        Some(if i == font {
            f
        } else if i == icon {
            c
        } else {
            b
        })
    }

    // A linked row has the settings of the panel at the link's end.
    pub(super) fn drawn(&self, i: usize) -> Row {
        match self.held(i, true) {
            Some(at) if at != i => Row {
                alpha_from: None,
                ..self.rows[at]
            },
            _ => self.rows[i],
        }
    }

    fn own(&self, i: usize) -> Option<usize> {
        let at = self.held(i, false)?;
        let row = self.rows[at];
        (row.set && (ROWS[at].parent.is_none() || row.mode != 0)).then_some(at)
    }

    // The old radar tint colours the contacts, until one of them has a colour of its own.
    fn tinted(&self) -> bool {
        let coloured = |i: usize| self.rows[i].has_colour();
        self.rows[id("radar_matrix")].set
            && !(id("radar_hostile")..=id("radar_cargo_wake")).any(coloured)
            && !LIKE.iter().any(|(key, _)| coloured(id(key)))
    }

    /// The row whose setting draws this one. None: the game's own colour, also where that row is on "Stock".
    pub(super) fn source(&self, i: usize) -> Option<usize> {
        if ROWS[i].light() {
            let end = chain_end(i, |at| self.light_link(at));
            let row = self.rows[end];
            return (row.has_colour() && (row.link.is_none() || row.flag)).then_some(end);
        }
        self.setting(i).filter(|&at| !self.rows[at].is_game())
    }

    fn setting(&self, i: usize) -> Option<usize> {
        let m = &ROWS[i];
        let key = m.key.as_str();
        // The game draws the selected target's bracket through the old radar tint, also on "Stock".
        let stock_bracket = key == "radar_selected_bracket" && self.rows[i].is_game();
        if let Some(at) = self.own(i)
            && !stock_bracket
        {
            return Some(at);
        }
        if let Some(p) = m.parent {
            return if m.rest == Some(1) {
                None
            } else {
                self.setting(p)
            };
        }
        let own = |key: &str| self.own(id(key));
        let first_contact = || CONTACTS.into_iter().find_map(own);
        let matrix = || self.tinted().then(|| id("radar_matrix"));
        if let Some((_, other)) = LIKE.iter().find(|(contact, _)| *contact == key) {
            return Some(id(other));
        }
        if contact(i) {
            return matrix();
        }
        if (id("target_holo_hostile")..=id("target_holo_wing")).contains(&i) {
            let at = id(CONTACTS[i - id("target_holo_hostile")]);
            let switch = self.rows[id("target_holo_match_radar")];
            return ((!switch.set || switch.flag) && (self.rows[at].set || matrix().is_some()))
                .then_some(at);
        }
        if (id("reticle_hostile")..=id("reticle_wing")).contains(&i) {
            return if self.on("reticles_match_radar") {
                own(CONTACTS[i - id("reticle_hostile")])
            } else {
                None
            };
        }
        for (edge, fill) in [
            ("nv_onfoot_edge", "nv_onfoot_fill"),
            ("nv_srv_edge", "nv_srv_fill"),
            ("nv_nomad_edge", "nv_nomad_fill"),
        ] {
            if key == edge || key == fill {
                if own(edge).is_some() || own(fill).is_some() {
                    return None;
                }
                return own(if key == edge {
                    "nv_ship_edge"
                } else {
                    "nv_ship_fill"
                });
            }
        }
        if let Some([base, font, icon]) = m.panel {
            if ROWS[base].map() {
                if i != base
                    && let Some(at) = self.own(base)
                {
                    return Some(at);
                }
                if self.link_end(base) != base {
                    return None;
                }
                return own("sf_gal_sys_maps")
                    .or_else(|| {
                        if i == font {
                            own("sf_fss_dss_fonts")
                        } else if i == icon {
                            own("sf_fss_dss_icons")
                        } else {
                            None
                        }
                    })
                    .or_else(|| own("sf_fss_dss"));
            }
            if i != base {
                return self.own(base);
            }
        }
        let reaching = |at: &usize| {
            let p = self.rows[*at];
            !p.is_game()
                && (p.brightness != 1.
                    || p.alpha != 1.
                    || panel_colour(m, p)
                        .iter()
                        .zip(native_rgb(m))
                        .any(|(x, y)| (x - y).abs() > 0.5 / 255.))
        };
        let cockpit = || {
            if module(key)
                && let Some(analysis) = own("sf_analysis_hud")
            {
                return Some(analysis);
            }
            own("sf_cockpit_hud")
        };
        let fonts = || own("sf_cockpit_hud_fonts").or_else(cockpit);
        if (shield(key) || module(key))
            && let Some(at) = own("hud_analysis_accent")
        {
            return Some(at);
        }
        match key {
            "radar_selected_bracket" if self.on("radar_bracket_match_radar") && !stock_bracket => {
                first_contact().or_else(matrix)
            }
            "radar_glitch" => own("radar_dome").or_else(matrix),
            "radar_selected_bracket"
            | "radar_dome"
            | "radar_player_icon"
            | "radar_sensor_cone"
            | "radar_planet_poi" => matrix(),
            "map_spot_ready" => own("bio_scan_pulse"),
            "map_spot_too_close" => own("find_too_close"),
            "map_spot_other" => own("find_other_species"),
            "map_spot_done" => own("find_done"),
            "pwa_core_motherlode" | "analyser_finds" => own("pwa_colour"),
            "mining_deposits" | "mining_radar_sweep" => own("mining_wave"),
            "pwa_ring_hotspot" => own("region_marks"),
            "dss_ring_scan" => own("dss_heatmap_direct"),
            "fss_orbit_lines" => own("orbit_lines"),
            "sf_gal_sys_maps" => own("sf_fss_dss"),
            "sf_menus_secondary" => own("sf_menus"),
            "sf_target_sights" | "sf_fuel_scoop" | "sf_srv_hud" => cockpit(),
            "wave_scanner_upper" | "wave_scanner_lower" => own("hud_wave_scanner")
                .or_else(|| own("sf_target_sights"))
                .or_else(cockpit),
            "sf_mining_rig" | "hud_sight_arc" | "hud_sight_center" => {
                own("sf_target_sights").or_else(cockpit)
            }
            "hud_target_info" if self.on("target_info_match_radar") => {
                first_contact().or_else(|| Some(id("radar_neutral")))
            }
            "hud_target_info"
            | "hud_weapon_name_left"
            | "hud_weapon_name_right"
            | "hud_weapon_ammo_left"
            | "hud_weapon_ammo_right" => fonts(),
            "hud_pip_sys_empty" | "hud_pip_eng_empty" | "hud_pip_wep_empty" => {
                self.own(i - 1).or_else(cockpit)
            }
            _ if key.starts_with("hud_law_") => own("sf_cockpit_hud_icons")
                .or_else(cockpit)
                .filter(reaching),
            _ if accent(key) => ROWS
                .iter()
                .enumerate()
                .filter(|(_, p)| p.panel_base())
                .filter_map(|(at, _)| self.own(at))
                .find(reaching),
            _ if module(key) && !key.starts_with("hud_analysis_arc_") => fonts().filter(reaching),
            _ if shield(key) || module(key) => cockpit().filter(reaching),
            _ if (id("hud_pip_sys_filled")..=id("hud_target_info")).contains(&i)
                || key == "hud_signature" =>
            {
                cockpit()
            }
            _ => None,
        }
    }

    pub(super) fn shown(&self, i: usize) -> Row {
        let m = &ROWS[i];
        let key = m.key.as_str();
        let mut value = m.stock();
        if m.parent.is_some() && self.rows[i].set {
            value.alpha = self.rows[i].alpha;
        }
        if m.light() {
            // No swatch shows a light. Only the opacity of an unset one is asked for: its whole row's.
            if let Some(whole) = m.whole.filter(|&whole| self.rows[whole].set) {
                value.alpha = self.rows[whole].alpha;
            }
            return value;
        }
        let Some(from) = self.source(i) else {
            return value;
        };
        let mut src = self.rows[from];
        src.link = None;
        src.alpha_from = None;
        if from == i {
            return src;
        }
        if from == id("radar_matrix") {
            let colour = through(src, rgb(value));
            set_rgb(&mut value, colour);
            value.brightness = src.brightness;
            return value;
        }
        if contact(from) && !src.set {
            src = ROWS[from].stock();
            let matrix = self.rows[id("radar_matrix")];
            if self.tinted() {
                let colour = through(matrix, rgb(src)).map(|x| x * matrix.brightness);
                set_rgb(&mut src, colour);
            }
        }
        if m.kind == Palette || matches!(key, "nv_onfoot_edge" | "nv_srv_edge" | "nv_nomad_edge") {
            src.set = false;
            return src;
        }
        if native(key) && ROWS[from].kind == Palette {
            set_rgb(&mut value, panel_colour(m, src));
        } else if ROWS[from].kind == Color || src.mode != 0 {
            (value.h, value.s, value.v) = (src.h, src.s, src.v);
            if matches!(
                key,
                "hud_pip_sys_empty" | "hud_pip_eng_empty" | "hud_pip_wep_empty"
            ) && ROWS[from].kind == Color
            {
                value.v *= 0.3;
            }
        }
        value.brightness = src.brightness;
        if m.parent.is_none() || !self.rows[i].set {
            value.alpha = src.alpha;
        }
        value
    }

    pub(crate) fn swatches(&self) -> Swatches {
        let sample = |key: &str| {
            let i = id(key);
            let mut row = self.shown(i);
            let colour = if shield(key) && self.source(i).is_none() {
                native_rgb(&ROWS[i])
            } else if (row.mode == 0 && ROWS[i].kind == Palette)
                || (!row.set && row.h == 26.4 && row.s == 1. && row.v == 1.)
            {
                [1., 111. / 255., 0.]
            } else {
                row.v *= row.brightness;
                rgb(row)
            };
            colour.map(|x| (x * 255.).round() as u8)
        };
        Swatches {
            cockpit: sample("sf_cockpit_hud"),
            panel: sample("sf_left_panel"),
            text: sample("sf_left_panel_fonts"),
            info: sample("sf_info_panel"),
            arc: sample("hud_weapon_arc_left"),
            ammo: sample("hud_weapon_ammo_left"),
            analysis: sample("hud_analysis_arc_left"),
            shield: sample("hud_own_shield_outer"),
            hostile: sample("radar_hostile"),
            friendly: sample("radar_friendly"),
        }
    }
}
