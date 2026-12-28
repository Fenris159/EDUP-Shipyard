use crate::{
    FoundFiles,
    colour::{CYAN, Colour as C, ORANGE},
    output::Rows,
    palette::Palette,
};

// A scan's waves and what they find. A find is nothing bad, so none of these is alarm red, though the theme's own warm colour may be.
const FINDS: [&str; 21] = [
    "pwa_pulse_wave",
    "analyser_wave",
    "hand_sampler_wave",
    "nomad_wave",
    "mining_wave",
    "pwa_colour",
    "analyser_finds",
    "pwa_core_motherlode",
    "pwa_module_highlight",
    "pwa_ring_hotspot",
    "dss_ring_scan",
    "dss_planet_grid",
    "dss_probe_impact",
    "dss_heatmap_direct",
    "dss_heatmap_edge",
    "fss_signal_glow",
    "region_marks",
    "mining_deposits",
    "hud_wave_scanner",
    "wave_scanner_upper",
    "wave_scanner_lower",
];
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
    pub(super) fn clear_finds(&mut self) {
        for key in FINDS {
            if let Some(c) = self.colours.get_mut(key).filter(|c| c.alarm()) {
                *c = C(AMBER, c.1, c.2.max(0.6));
            }
        }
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
                .filter(|x| x.1 >= 0.18 && x.lab()[0] >= 50. && !x.red())
                .chain([C(AMBER, 0.85, 1.), C(195., 0.7, 1.)])
                .find(|x| x.apart(other) >= 25.);
            if let Some(c) = spare {
                self.colours.insert(key.into(), c);
            }
        }
    }

    pub(super) fn put(&mut self, keys: &[&str], colour: Option<C>, least: f64, follows: Option<C>) {
        if let Some(c) = colour.map(|x| x.lit(least)) {
            for &key in keys {
                if !self.colours.contains_key(key) && follows.is_some_and(|base| c.apart(base) < 6.)
                {
                    continue;
                }
                self.colours.insert(key.into(), c);
            }
        }
    }

    pub(super) fn calm_target(&mut self) {
        let text = ["hud_target_info", "sf_cockpit_hud_fonts", "sf_cockpit_hud"]
            .iter()
            .find_map(|&k| self.colours.get(k));
        if text.is_some_and(|x| x.alarm())
            && let Some(&bar) = self.colours.get("hud_hull_bar")
        {
            self.colours
                .entry("hud_tgt_hull_number".into())
                .or_insert(bar);
        }
    }
}

impl FoundFiles {
    pub(super) fn rows(&self, t: &Palette) -> Rows {
        let c = |key, mode| self.colour(key, mode, ORANGE);
        let blue = |key, mode| self.colour(key, mode, CYAN);
        let dim = |x: Option<C>, key| x.map(|x| x.dim(self.strength(key), 0.35));
        let mut out = Rows::paint(t);
        let main = t["Main"];
        let side = c("x76", "x75").unwrap_or(main);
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
        out.put(&panels[3..], Some(side), 0.45, None);
        out.put(&["sf_gal_sys_maps"], Some(side), 0.45, None);
        out.put(&["sf_info_panel"], c("x208", "w206"), 0.45, None);
        out.put(&["sf_comms_panel"], c("x232", "x137"), 0.45, None);
        out.put(&["sf_fss_dss"], blue("x200", "z118"), 0.45, None);
        out.put(
            &["sf_on_foot_hud"],
            blue("x31", "x30").or(Some(main)),
            0.45,
            None,
        );
        for (i, panel) in panels.into_iter().enumerate() {
            let base = Some(out.colours[panel]);
            out.put(&[&format!("{panel}_fonts")], c("x77", "w75"), 0.55, base);
            if i >= 3 {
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
            own.map(|C(h, s, v)| C(h, s, 0.45 * v)),
            0.,
            None,
        );
        // Red is a hostile's hologram.
        out.put(
            &["target_holo_neutral"],
            c("x72", "y101").filter(|x| !x.alarm()),
            0.45,
            Some(t["Neutral"]),
        );
        self.shields(&mut out, t);

        let pad = c("x255", "x139").filter(|x| !x.alarm());
        out.put(&["holo_grid_x", "holo_grid_y"], dim(pad, "w254"), 0.4, None);
        out.put(
            &["holo_silhouette"],
            c("x249", "y101").filter(|x| !x.red()),
            0.5,
            None,
        );
        let ground = c("x253", "y101");
        out.put(
            &["landing_map_surface"],
            ground.map(|C(h, s, v)| C(h, s, v.min(0.7))),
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
        // A strip in alarm red follows the interface, like the display it stands in.
        out.put(
            &["hud_wave_scanner"],
            c("x211", "w210").filter(|x| !x.alarm()),
            0.45,
            Some(main),
        );
        out.put(&["wave_scanner_upper"], c("x210", "w210"), 0.8, None);
        out.put(&["sf_srv_hud"], c("x147", "w73"), 0.45, Some(main));
        if let Some(night) = blue("x43", "y93")
            && (self.game_colours || self.mode("y93") == 100)
        {
            let by = self.strength("w43");
            out.put(
                &["nv_ship_edge", "nv_srv_edge"],
                Some(night.lit(0.8).dim(by, 0.45)),
                0.,
                None,
            );
            out.put(
                &["nv_ship_fill", "nv_srv_fill"],
                Some(C(night.0, night.1, 0.45).dim(by, 0.25)),
                0.,
                None,
            );
        }
        if self.game_colours || self.mode("w249") == 100 {
            out.put(
                &[
                    "on_foot_oxygen_bar",
                    "on_foot_oxygen_number",
                    "on_foot_oxygen_sign",
                ],
                dim(blue("x126", "w249"), "w126").filter(|x| !x.alarm()),
                0.5,
                None,
            );
        }
        out.put(&["on_foot_radar_rings"], Some(t["Rings"]), 0.3, None);
        if self.strength("w115") != 1. {
            out.put(
                &["fss_orbit_lines"],
                Some(t["Orbit"].lit(0.6).dim(self.strength("w115"), 0.15)),
                0.,
                None,
            );
        }
        let light = |k, m| {
            c(k, m)
                .filter(|_| self.game_colours || matches!(self.mode(m), 100..=103))
                .map(|x| x.lit(0.6))
        };
        let (cabin, trim) = (light("x69", "y19"), light("x70", "w160"));
        out.put(
            &["light_left", "light_right"],
            dim(cabin.or(trim), "w69"),
            0.3,
            None,
        );
        out.put(
            &["light_center", "light_overhead"],
            dim(trim.or(cabin), "w69"),
            0.3,
            None,
        );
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

    fn shields(&self, out: &mut Rows, t: &Palette) {
        let ring = |k| self.colour(k, "z105", ORANGE);
        let rings = if self.mode("z105") == 100 {
            ["x203", "x202", "x201"].map(ring)
        } else {
            [ring("x228"); 3]
        };
        if let [Some(a), Some(b), Some(c)] = rings
            && !a.red()
        {
            for (prefix, mid, by) in [
                ("hud_own_shield", "mid", "w228"),
                ("hud_tgt_shield", "mid", "x121"),
                ("on_foot_shield_ring", "middle", "w228"),
            ] {
                for (part, col) in [("outer", a), (mid, b), ("inner", c)] {
                    out.put(
                        &[&format!("{prefix}_{part}")],
                        Some(col.dim(self.strength(by), 0.35)),
                        0.45,
                        None,
                    );
                }
            }
            out.put(&["shield_full"], Some(a), 0.6, None);
        }
        let foot = ["x34", "x33", "x32"].map(|k| self.colour(k, "y30", CYAN));
        if self.mode("y30") == 100
            && let [Some(a), Some(b), Some(c)] = foot
            && !a.red()
        {
            for (part, col) in [("outer", a), ("middle", b), ("inner", c)] {
                out.put(
                    &[&format!("on_foot_shield_ring_{part}")],
                    Some(col),
                    0.45,
                    None,
                );
            }
        }
        out.put(
            &["shield_dead"],
            ring("x159").filter(|x| x.bad()),
            0.5,
            None,
        );
        for ship in ["own", "tgt"] {
            let base = out.colours[&format!("hud_{ship}_shield_outer")];
            out.put(
                &[&format!("hud_{ship}_shield_percent")],
                ring("x88").filter(|x| !x.red()),
                0.55,
                Some(base),
            );
        }
        let calm = [t["Main"], t["Second"], t["Analysis"]]
            .into_iter()
            .find(|x| !x.alarm())
            .unwrap_or(t["Friendly"]);
        for key in [
            "hud_own_shield_outer",
            "hud_tgt_shield_outer",
            "on_foot_shield_ring_outer",
            "hud_own_shield_mid",
            "hud_tgt_shield_mid",
            "on_foot_shield_ring_middle",
            "on_foot_shield_number",
            "shield_full",
            "hud_hull_bar",
            "hud_fuel_gauge",
            "hud_fuel_reserve",
            "holo_silhouette",
            "holo_grid_x",
            "holo_grid_y",
            "orbit_lines",
            "on_foot_oxygen_bar",
            "on_foot_oxygen_number",
            "on_foot_oxygen_sign",
        ] {
            let base = if key.starts_with("on_foot") {
                out.colours["sf_on_foot_hud"]
            } else {
                t["Main"]
            };
            if out.colours.get(key).copied().unwrap_or(base).alarm() {
                out.colours.insert(key.into(), calm);
            }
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
                0.3,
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
