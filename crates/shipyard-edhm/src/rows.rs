use crate::{
    FoundFiles,
    colour::{CYAN, Colour as C, ORANGE, PANEL, Surface},
    output::Rows,
    palette::Palette,
};

const AMBER: f64 = 42.;
// Two that lie side by side and must be told apart. The first gives way.
const BESIDE: [(&str, &str); 5] = [
    ("mining_deposits", "radar_dome"),
    ("region_marks", "mining_deposits"),
    ("pwa_core_motherlode", "pwa_colour"),
    ("wave_scanner_lower", "wave_scanner_upper"),
    ("pwa_ring_hotspot", "dss_ring_scan"),
];

impl Rows {
    pub(super) fn tell_apart(&mut self) {
        for (key, other) in BESIDE {
            let other = self.colours[other];
            if self.colours[key].apart(other) >= 18. {
                continue;
            }
            let theme = [
                "pwa_pulse_wave",
                "dss_probe_bar",
                "sf_info_panel",
                "sf_cockpit_hud",
            ]
            .map(|k| self.colours[k]);
            let spare = theme
                .into_iter()
                .filter(|x| x.1 >= 0.18 && x.lab()[0] >= 50.)
                .chain([C(AMBER, 0.85, 1.), C(195., 0.7, 1.)])
                .find(|x| x.apart(other) >= 25.);
            if let Some(c) = spare {
                self.colours.insert(key.into(), c);
            }
        }
    }

    pub(super) fn put(&mut self, keys: &[&str], colour: Option<C>, least: f64, follows: Option<C>) {
        if let Some(c) = colour {
            for &key in keys {
                let surface = Surface::of(key);
                let pick = surface.pick(c);
                let c = if pick.2 < least {
                    surface.seen(C(pick.0, pick.1, least))
                } else {
                    c
                };
                if !self.colours.contains_key(key) && follows.is_some_and(|base| c.apart(base) < 6.)
                {
                    continue;
                }
                self.colours.insert(key.into(), c);
            }
        }
    }
}

impl FoundFiles {
    pub(super) fn rows(&self, t: &Palette) -> Rows {
        let c = |key, mode| self.colour(key, mode, ORANGE);
        let blue = |key, mode| self.colour(key, mode, CYAN);
        let dim = |x: Option<C>, key| x.map(|x| x.dim(self.light(key), 0.35));
        let mut out = Rows::paint(t);
        let main = t["Main"];
        let panels = [
            "sf_cockpit_hud",
            "sf_info_panel",
            "sf_comms_panel",
            "sf_left_panel",
            "sf_right_panel",
            "sf_role_panel",
            "sf_menus",
            "sf_other_ui",
        ];
        out.put(&["sf_info_panel"], c("x208", "w206"), 0.45, None);
        out.put(&["sf_comms_panel"], c("x232", "x137"), 0.45, None);
        out.put(&["sf_fss_dss"], blue("x200", "z118"), 0.45, None);
        out.put(&["sf_on_foot_hud"], blue("x31", "x30"), 0.45, None);
        for (i, panel) in panels.into_iter().enumerate() {
            let base = Some(out.colours[panel]);
            out.put(&[&format!("{panel}_fonts")], c("x77", "w75"), 0.55, base);
            if (3..6).contains(&i) {
                out.put(&[&format!("{panel}_icons")], c("x53", "z75"), 0.45, base);
            }
        }
        out.put(
            &["sf_comms_panel_icons"],
            c("x233", "y137"),
            0.45,
            Some(out.colours["sf_comms_panel"]),
        );
        out.put(&["on_foot_second"], blue("x37", "z30"), 0.3, None);
        out.put(&["nav_current"], blue("x98", "z97"), 0.3, None);

        out.put(
            &["hud_weapon_arc_left", "hud_weapon_arc_right"],
            dim(c("x55", "x141"), "w55"),
            0.3,
            Some(main),
        );
        out.put(
            &[
                "hud_weapon_ammo_left",
                "hud_weapon_ammo_right",
                "hud_utility_ammo",
            ],
            dim(c("x45", "x141"), "w45"),
            0.55,
            None,
        );
        out.put(
            &["hud_hull_bar"],
            dim(c("x212", "y134"), "w212"),
            0.3,
            Some(main),
        );
        out.put(
            &["hud_fuel_gauge"],
            dim(c("x216", "y135"), "w216"),
            0.3,
            Some(main),
        );
        out.put(
            &["hud_signature"],
            dim(c("x206", "w106"), "w207"),
            0.3,
            Some(main),
        );
        out.put(
            &["hud_throttle_gauge"],
            dim(c("x221", "x136"), "w221"),
            0.3,
            None,
        );
        out.put(&["hud_compass"], c("x219", "w135"), 0.3, None);
        let dot = dim(blue("x220", "w135"), "w220")
            .filter(|x| x.apart(out.colours["hud_compass"]) >= 25.);
        out.put(&["hud_compass_dot"], dot, 0.6, None);
        out.put(&["hud_power_frame"], c("x227", "w133"), 0.45, Some(main));
        let pips = dim(c("x214", "w134"), "w214");
        out.put(
            &["hud_pip_sys_filled", "hud_power_letter_sys"],
            pips,
            0.5,
            Some(main),
        );
        if let (Some(full), Some(empty)) = (pips, c("x122", "w134"))
            && full.lab()[0] - empty.lab()[0] >= 25.
        {
            out.put(&["hud_pip_sys_empty"], Some(empty), 0., None);
        }
        let own = dim(c("x248", "y101"), "z101");
        out.put(&["own_ship_holo_edge"], own, 0.3, None);
        out.put(
            &["own_ship_holo_core"],
            own.map(|x| x.dim(0.45, 0.)),
            0.,
            None,
        );
        out.put(
            &["target_holo_neutral"],
            c("x72", "y101"),
            0.45,
            Some(t["Neutral"]),
        );
        self.shields(&mut out);

        let pad = c("x255", "x139");
        out.put(&["holo_grid_x", "holo_grid_y"], dim(pad, "w254"), 0.4, None);
        out.put(&["holo_silhouette"], c("x249", "y101"), 0.5, None);
        let ground = c("x253", "y101");
        out.put(
            &["landing_map_surface"],
            ground.map(|x| x.at_most(0.7)),
            0.4,
            None,
        );
        out.put(&["terrain_boundary_holo"], ground, 0.7, None);
        out.put(&["side_lines", "fx_sc_lines"], c("x176", "w120"), 0.5, None);
        out.put(
            &[
                "pwa_pulse_wave",
                "nomad_wave",
                "analyser_wave",
                "hand_sampler_wave",
                "mining_deposits",
            ],
            dim(blue("x42", "w93"), "w42"),
            0.4,
            None,
        );
        out.put(&["pwa_colour"], blue("x41", "z93"), 0.5, None);
        out.put(&["fss_signal_glow"], blue("x199", "z118"), 0.5, None);
        out.put(
            &["fss_centre"],
            blue("x198", "z118"),
            0.45,
            Some(out.colours["sf_fss_dss"]),
        );
        // The SRV: its wave scanner's sweep and what that finds, and its turret's display. EDHM knows one kind of find, edup-next two.
        out.put(&["hud_wave_scanner"], c("x211", "w210"), 0.45, Some(main));
        out.put(&["wave_scanner_upper"], c("x210", "w210"), 0.8, None);
        out.put(&["sf_srv_hud"], c("x147", "w73"), 0.45, Some(main));
        if let Some(night) = blue("x43", "y93") {
            let by = self.light("w43");
            out.put(
                &["nv_ship_edge", "nv_srv_edge"],
                Some(night.lit(0.87).dim(by, 0.6)),
                0.,
                None,
            );
            out.put(
                &["nv_ship_fill", "nv_srv_fill"],
                Some(night.with_light(0.45).dim(by, 0.4)),
                0.,
                None,
            );
        }
        for (key, slider, rows) in [
            (
                "x126",
                "w126",
                &[
                    "on_foot_oxygen_bar",
                    "on_foot_oxygen_number",
                    "on_foot_oxygen_sign",
                ][..],
            ),
            (
                "x127",
                "w127",
                &["on_foot_energy_bar", "on_foot_energy_sign"][..],
            ),
        ] {
            out.put(rows, dim(blue(key, "w249"), slider), 0.5, None);
        }
        out.put(&["on_foot_radar_rings"], Some(t["Rings"]), 0.3, None);
        if self.strength("w115") != 1. {
            out.put(
                &["fss_orbit_lines"],
                Some(t["Orbit"].lit(0.6).dim(self.light("w115"), 0.15)),
                0.,
                None,
            );
        }
        self.lights(&mut out);
        self.shared(&mut out, t);
        let bar = |key| c(key, "y136");
        let mode = self.mode("y136");
        let bands = match (
            mode,
            bar("x223"),
            bar("x224"),
            bar("x225"),
            bar("x47"),
            bar("x46"),
        ) {
            (101, _, _, _, Some(a), Some(b)) => Some(("gradient", [b, a.between(b), a])),
            (102, Some(a), Some(b), Some(c), _, _) => Some(("bands", [c, b, a])),
            (103, Some(a), _, _, Some(b), Some(c)) => Some(("gradient", [c, b, a])),
            _ => None,
        };
        if let Some((kind, [lo, mid, hi])) = bands
            && lo.apart(hi).max(lo.apart(mid)) >= 20.
        {
            out.bars = Some((kind, [lo, mid, hi].map(|x| x.lit(0.45))));
        } else if mode == 100 {
            out.put(&["hud_cap_sys"], bar("x223"), 0.45, Some(main));
        }
        self.numbers(&mut out);
        out
    }

    // EDHM has two colours for all the cabin's lights: one for what the game lights in orange, one for its white and pale lights.
    fn lights(&self, out: &mut Rows) {
        const ORANGE_ONES: [(&str, usize); 7] = [
            ("left_hologram", 0),
            ("radar", 1),
            ("right_hologram", 2),
            ("left_panel", 0),
            ("right_panel", 2),
            ("lower_panel", 1),
            ("instruments", 1),
        ];
        const WHITE_ONES: [(&str, usize); 12] = [
            ("seat_main_light", 1),
            ("footwell_lighting", 1),
            ("footwell_left", 0),
            ("footwell_right", 2),
            ("cabin_lighting", 1),
            ("cabin_left", 0),
            ("cabin_right", 2),
            ("nomad_main_light", 1),
            ("nomad_cabin", 1),
            ("nomad_cabin_left", 0),
            ("nomad_cabin_right", 2),
            ("srv_cabin", 1),
        ];
        // Left, middle and right. In the two-colour mode the first colour lights the left side and the second the right.
        // Older themes have both beside the single colour.
        let old = self.values.contains_key("y68");
        let two = if old { ["x70", "x71"] } else { ["x69", "x70"] };
        let sides = |own: &str, mode: &str, game: [f64; 3]| {
            let mode = if old && mode == "y19" { "y68" } else { mode };
            let shown = |key| self.shown(key, mode, game);
            if self.mode(mode) == 101 {
                let (left, right) = (shown(two[0])?, shown(two[1])?);
                Some([left, left.between(right), right])
            } else {
                Some([shown(own)?; 3])
            }
        };
        let srv = self.values.get("x186") == Some(&0.);
        if let Some(orange) = sides("x69", "y19", ORANGE) {
            for seat in ["seat", "nomad", "srv"] {
                for (light, side) in ORANGE_ONES.iter().filter(|_| srv || seat != "srv") {
                    out.put(&[&format!("{seat}_{light}")], Some(orange[*side]), 0., None);
                }
            }
        }
        // A warm white, as most of them are.
        if let Some(white) = sides("x70", "w160", [1., 0.95, 0.85]) {
            for (light, side) in WHITE_ONES {
                if srv || light != "srv_cabin" {
                    let whole = match light {
                        "footwell_left" | "footwell_right" => out.colours.get("footwell_lighting"),
                        "cabin_left" | "cabin_right" => out.colours.get("cabin_lighting"),
                        "nomad_cabin_left" | "nomad_cabin_right" => out.colours.get("nomad_cabin"),
                        _ => None,
                    };
                    let whole = whole.copied();
                    out.put(&[light], Some(white[side]), 0., whole);
                }
            }
        }
        // The consoles show their lights as a glow on the panels, so they stay visible.
        let bright = if old && self.mode("y68") == 101 {
            "w71"
        } else {
            "w69"
        };
        let glow = |x: Option<C>| x.map(|x| x.dim(self.strength(bright), 0.5));
        let orange = sides("x69", "y19", ORANGE).or(sides("x70", "w160", ORANGE));
        let white = sides("x70", "w160", ORANGE).or(sides("x69", "y19", ORANGE));
        out.put(&["light_left"], glow(orange.map(|x| x[0])), 0.3, None);
        out.put(&["light_right"], glow(orange.map(|x| x[2])), 0.3, None);
        out.put(
            &["light_center", "light_overhead"],
            glow(white.map(|x| x[1])),
            0.3,
            None,
        );
    }

    // What EDHM colours together with something else, and edup-next on its own.
    fn shared(&self, out: &mut Rows, t: &Palette) {
        let c = |key, mode| self.colour(key, mode, ORANGE);
        // The marks around a target are in its colour on the radar.
        for (row, tone) in [
            ("reticle_hostile", "Hostile"),
            ("reticle_friendly", "Friendly"),
            ("reticle_neutral", "Neutral"),
            ("reticle_wing", "Wing"),
        ] {
            out.put(&[row], Some(t[tone]), 0.5, None);
        }
        out.put(
            &["hud_speed_turn_marks"],
            c("x222", "x136").map(|x| x.dim(self.light("w222"), 0.35)),
            0.4,
            None,
        );
        out.put(
            &["hud_own_stand_rings", "hud_tgt_stand_rings"],
            c("x226", "z133")
                .map(|x| x.dim(self.light("w226"), 0.35))
                .or(c("x205", "x134")),
            0.3,
            None,
        );
        // The rest of the turret's display has the interface's colour by itself, its wedge only when it is told.
        if !out.colours.contains_key("hud_turret_direction") {
            let display = out.colours.get("sf_srv_hud").copied().unwrap_or(t["Main"]);
            out.put(&["hud_turret_direction"], Some(display), 0.45, None);
        }
        // The mist on the panels is their background. It has seven tenths of the panel's own strength in the game.
        let mist = match self.mode("x89") {
            101 => Some(C(0., 0., 0.2)),
            _ => self.shown("x90", "x89", ORANGE),
        };
        out.put(
            &["panel_cloud_a", "panel_cloud_b"],
            mist.map(|x| x.dim(0.7f64.powf(PANEL), 0.)),
            0.05,
            None,
        );
        // Signs that have the interface's orange in the game.
        out.put(
            &[
                "hud_law_faction",
                "hud_law_power",
                "hud_law_federation",
                "hud_law_cargo",
                "hud_law_passenger",
            ],
            Some(t["Body"]),
            0.45,
            None,
        );
        let scanner = out.colours["sf_fss_dss"];
        out.put(&["fss_markers", "fss_wave"], Some(scanner), 0.45, None);
        let mission = match self.mode("z111") {
            100 => c("x91", "z111"),
            199 => Some(t["Body"]),
            _ => None,
        };
        out.put(&["fss_mission"], mission, 0.5, None);
        out.put(
            &["exclusion_zones"],
            c("x44", "y75").map(|x| x.dim(self.light("w44"), 0.4)),
            0.4,
            None,
        );
    }

    fn shields(&self, out: &mut Rows) {
        let ring = |k| self.colour(k, "z105", ORANGE);
        let rings = if self.mode("z105") == 100 {
            ["x203", "x202", "x201"].map(ring)
        } else {
            [ring("x228"); 3]
        };
        let [outer, middle, inner] = rings;
        for (prefix, mid, by) in [
            ("hud_own_shield", "mid", "w228"),
            ("hud_tgt_shield", "mid", "x121"),
            ("on_foot_shield_ring", "middle", "w228"),
        ] {
            for (part, col) in [("outer", outer), (mid, middle), ("inner", inner)] {
                let col = col.map(|x| x.dim(self.light(by), 0.35));
                out.put(&[&format!("{prefix}_{part}")], col, 0.45, None);
            }
        }
        out.put(&["shield_full"], outer, 0.6, None);
        if self.mode("y30") == 100 {
            for (part, key) in [("outer", "x34"), ("middle", "x33"), ("inner", "x32")] {
                let col = self.colour(key, "y30", CYAN);
                out.put(&[&format!("on_foot_shield_ring_{part}")], col, 0.45, None);
            }
        }
        out.put(&["shield_dead"], ring("x159"), 0.5, None);
        for ship in ["own", "tgt"] {
            let base = out.colours[&format!("hud_{ship}_shield_outer")];
            out.put(
                &[&format!("hud_{ship}_shield_percent")],
                ring("x88"),
                0.55,
                Some(base),
            );
        }
    }

    fn numbers(&self, out: &mut Rows) {
        let mut put = |keys: &[&'static str], v: f64, least: f64| {
            for &key in keys {
                out.numbers.insert(key, v.max(least));
            }
        };
        if self.mode("y19") != 200 || self.mode("w160") != 200 {
            put(
                &["cabin_ambient", "cabin_accent"],
                self.strength("w69"),
                0.1,
            );
        }
        if self.mode("x89") != 200 {
            put(&["glass_left", "glass_right"], self.strength("w90"), 0.3);
        }
        put(
            &[
                "radar_hostile_brightness",
                "radar_friendly_brightness",
                "radar_neutral_brightness",
                "radar_wing_brightness",
                "radar_cargo_wake_brightness",
            ],
            self.strength("x114"),
            0.5,
        );
        put(&["radar_stalk_brightness"], self.strength("y115"), 0.2);
        put(&["radar_base_dot_brightness"], self.strength("x113"), 0.2);
        if self.mode("z93") == 100 {
            put(&["pwa_opacity"], self.strength("w41"), 0.2);
        }
        if self.mode("w120") == 0 {
            put(&["side_lines_alpha"], 0., 0.);
        } else {
            put(&["side_lines_alpha"], self.strength("w176").min(1.), 0.1);
        }
        if let Some(&v) = self.values.get("w114")
            && v > 0.
        {
            put(&["fss_bg_brightness"], v, 0.);
        }
    }
}
