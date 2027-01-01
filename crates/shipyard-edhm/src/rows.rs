use crate::{
    FoundFiles,
    colour::{CYAN, Colour as C, ORANGE, PANEL, Surface},
    output::Rows,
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

fn stock_orange() -> C {
    C::lit_by(ORANGE.map(|x| x.powf(PANEL)))
}

fn stock_cyan() -> C {
    C::lit_by(CYAN.map(|x| x.powf(PANEL)))
}

fn stock_beside(key: &str) -> C {
    let scene = |h, s, v| Surface::Scene.seen(C(h, s, v));
    let glow = |h, s, v| Surface::Glow.seen(C(h, s, v));
    match key {
        "mining_deposits" => glow(300., 1., 1.),
        "radar_dome" => scene(26.4, 1., 1.),
        "region_marks" => scene(24., 1., 1.),
        "pwa_core_motherlode" => glow(312., 1., 1.),
        "pwa_colour" => glow(38., 1., 1.),
        "wave_scanner_lower" => C(36., 1., 1.),
        "wave_scanner_upper" => C(195., 0.9, 1.),
        "pwa_ring_hotspot" => scene(42., 1., 1.),
        "dss_ring_scan" => glow(195., 0.9, 1.),
        _ => stock_orange(),
    }
}

impl Rows {
    fn effective_beside(&self, key: &str) -> C {
        if let Some(&c) = self.colours.get(key) {
            return c;
        }
        match key {
            "wave_scanner_lower" => self
                .colours
                .get("hud_wave_scanner")
                .or_else(|| self.colours.get("sf_cockpit_hud"))
                .copied()
                .unwrap_or_else(|| stock_beside(key)),
            "pwa_core_motherlode" => self
                .colours
                .get("pwa_colour")
                .copied()
                .unwrap_or_else(|| stock_beside(key)),
            "pwa_ring_hotspot" => self
                .colours
                .get("region_marks")
                .copied()
                .unwrap_or_else(|| stock_beside(key)),
            "dss_ring_scan" => self
                .colours
                .get("dss_heatmap_direct")
                .copied()
                .unwrap_or_else(|| stock_beside(key)),
            _ => stock_beside(key),
        }
    }

    pub(super) fn tell_apart(&mut self) {
        for (key, other) in BESIDE {
            if !self.colours.contains_key(key) && !self.colours.contains_key(other) {
                continue;
            }
            let a = self.effective_beside(key);
            let b = self.effective_beside(other);
            if a.apart(b) >= 18. {
                continue;
            }
            let theme = [
                "pwa_pulse_wave",
                "dss_probe_bar",
                "sf_info_panel",
                "sf_cockpit_hud",
            ]
            .into_iter()
            .filter_map(|k| self.colours.get(k).copied());
            let spare = theme
                .filter(|x| x.1 >= 0.18 && x.lab()[0] >= 50.)
                .chain([C(AMBER, 0.85, 1.), C(195., 0.7, 1.)])
                .find(|x| x.apart(b) >= 25.);
            if let Some(c) = spare {
                self.colours.insert(key.into(), c);
            }
        }
    }

    /// Writes `colour` to `keys`. `least` is always a panel-scale floor (converted via `^PANEL` for linear Scene/Glow surfaces).
    pub(super) fn put(&mut self, keys: &[&str], colour: Option<C>, least: f64, follows: Option<C>) {
        if let Some(c) = colour {
            for &key in keys {
                let surface = Surface::of(key);
                let floor = if surface == Surface::Panel {
                    least
                } else {
                    least.powf(PANEL)
                };
                let pick = surface.pick(c);
                let c = if pick.2 < floor {
                    surface.seen(C(pick.0, pick.1, floor))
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

    /// Writes a linear Scene colour scaled by `ratio` (e.g. an EDHM 2X brightness slider).
    /// Values above `1.0` overflow into `"brightness"` (up to `2.0`) instead of clipping at `v = 1.0`.
    pub(super) fn put_scaled(&mut self, keys: &[&str], colour: Option<C>, ratio: f64, least: f64) {
        let Some(c) = colour else {
            return;
        };
        let ratio = ratio.max(0.);
        for &key in keys {
            let surface = Surface::of(key);
            let pick = surface.pick(c);
            let floor = if surface == Surface::Panel {
                least
            } else {
                least.powf(PANEL)
            };
            if ratio <= 0.005 {
                self.colours
                    .insert(key.into(), surface.seen(C(pick.0, pick.1, 0.)));
                self.bright.remove(key);
                continue;
            }
            let target = pick.2 * ratio;
            let (v, bright) = if target > 1. {
                (1., target.min(2.))
            } else if target < floor && ratio >= 0.1 {
                (floor, 1.)
            } else {
                (target, 1.)
            };
            self.colours
                .insert(key.into(), surface.seen(C(pick.0, pick.1, v)));
            if bright > 1.005 {
                self.bright.insert(key.into(), bright);
            } else {
                self.bright.remove(key);
            }
        }
    }
}

impl FoundFiles {
    pub(super) fn rows(&self) -> Rows {
        let c = |key, mode| self.colour(key, mode, ORANGE);
        let blue = |key, mode| self.colour(key, mode, CYAN);
        let dim = |x: Option<C>, key| x.map(|x| x.dim(self.light(key), 0.35));
        let mut out = Rows::default();
        let body = self.body();

        // Panels and menus that follow the theme's XML colour matrix in EDHM. Unprotected children follow their panel in edup-next.
        out.put(
            &[
                "sf_left_panel",
                "sf_right_panel",
                "sf_role_panel",
                "sf_menus",
                "sf_other_ui",
                "sf_gal_sys_maps",
            ],
            body,
            0.45,
            None,
        );
        out.put(&["holo_avatar_colour"], body, 0.35, None);

        // Panel roots with their own EDHM settings; omitted on Elite default (200) without a game matrix so they stay Stock.
        out.put(&["sf_cockpit_hud"], c("x204", "z104"), 0.45, None);
        out.put(&["sf_info_panel"], c("x208", "w206"), 0.45, None);
        out.put(&["sf_comms_panel"], c("x232", "x137"), 0.45, None);
        out.put(&["sf_fss_dss"], blue("x200", "z118"), 0.45, None);
        out.put(&["sf_on_foot_hud"], blue("x31", "x30"), 0.45, None);

        let cockpit = out
            .colours
            .get("sf_cockpit_hud")
            .copied()
            .unwrap_or_else(stock_orange);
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
        for (i, panel) in panels.into_iter().enumerate() {
            let base = out
                .colours
                .get(panel)
                .copied()
                .or_else(|| Some(stock_orange()));
            out.put(&[&format!("{panel}_fonts")], c("x77", "w75"), 0.55, base);
            if (3..6).contains(&i) {
                out.put(&[&format!("{panel}_icons")], c("x53", "z75"), 0.45, base);
            }
        }
        out.put(
            &["sf_comms_panel_icons"],
            c("x233", "y137"),
            0.45,
            Some(
                out.colours
                    .get("sf_comms_panel")
                    .copied()
                    .unwrap_or_else(stock_orange),
            ),
        );
        // Cyan nav-panel icons (landable planets & Odyssey settlements).
        out.put(&["nav_landfall"], blue("x178", "z75"), 0.35, None);
        out.put(&["on_foot_second"], blue("x37", "z30"), 0.3, None);
        out.put(&["nav_current"], blue("x98", "z97"), 0.3, None);

        // Combat & Analysis HUD arcs.
        out.put(
            &["hud_weapon_arc_left", "hud_weapon_arc_right"],
            dim(c("x55", "x141"), "w55"),
            0.3,
            Some(cockpit),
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
            &[
                "hud_analysis_arc_left",
                "hud_analysis_arc_right",
                "sight_scan_arc",
            ],
            blue("x54", "w140"),
            0.35,
            None,
        );

        // Cockpit gauges and distributor (omitted on mode 200 without game XML so they inherit sf_cockpit_hud).
        out.put(
            &["hud_hull_bar"],
            dim(c("x212", "y134"), "w212"),
            0.3,
            Some(cockpit),
        );
        out.put(
            &["hud_fuel_gauge"],
            dim(c("x216", "y135"), "w216"),
            0.3,
            Some(cockpit),
        );
        out.put(
            &["hud_signature"],
            dim(c("x206", "w106"), "w207"),
            0.3,
            Some(cockpit),
        );
        out.put(
            &["hud_throttle_gauge"],
            dim(c("x221", "x136"), "w221"),
            0.3,
            None,
        );
        out.put(&["hud_compass"], c("x219", "w135"), 0.3, None);
        let compass_base = out.colours.get("hud_compass").copied().unwrap_or(cockpit);
        let dot = dim(blue("x220", "w135"), "w220").filter(|x| x.apart(compass_base) >= 25.);
        out.put(&["hud_compass_dot"], dot, 0.6, None);
        out.put(&["hud_power_frame"], c("x227", "w133"), 0.45, Some(cockpit));
        let pips = dim(c("x214", "w134"), "w214");
        out.put(
            &["hud_pip_sys_filled", "hud_power_letter_sys"],
            pips,
            0.5,
            Some(cockpit),
        );
        if let (Some(full), Some(empty)) = (pips, c("x122", "w134"))
            && full.lab()[0] - empty.lab()[0] >= 25.
        {
            out.put(&["hud_pip_sys_empty"], Some(empty), 0., None);
        }

        // Radar contacts, reticles, disc, range rings, sensor cone and bodies.
        self.radar(&mut out);

        // Holograms & planetary landing map (omitted when y101/x139 are Elite default without a game matrix).
        let own = dim(c("x248", "y101"), "z101");
        out.put(&["own_ship_holo_edge"], own, 0.25, None);
        out.put(
            &["own_ship_holo_core"],
            own.map(|x| x.dim(0.45, 0.)),
            0.,
            None,
        );
        let neutral_ref = out
            .colours
            .get("radar_neutral")
            .copied()
            .unwrap_or_else(stock_orange);
        out.put(
            &["target_holo_neutral"],
            c("x72", "y101"),
            0.35,
            Some(neutral_ref),
        );
        self.shields(&mut out);

        let pad = dim(c("x255", "x139"), "w254");
        out.put(
            &["holo_grid_x", "holo_grid_y", "holo_radial", "holo_stalk"],
            pad,
            0.3,
            None,
        );
        out.put(&["holo_silhouette"], c("x249", "y101"), 0.35, None);
        // Landing map terrain: keep EDHM's actual linear luminance (default x253 is ~0.20) and map w253^2 to strength.
        let ground = self
            .scene_rgb("x253", "y101", ORANGE)
            .map(|col| (col, "x253"))
            .or_else(|| {
                self.scene_rgb("x252", "y101", ORANGE)
                    .map(|col| (col, "x252"))
            });
        if let Some((col, gk)) = ground {
            let col = if self.uses_matrix("y101") {
                col.dim(self.light("z101"), 0.15)
            } else {
                col
            };
            out.put(&["landing_map_surface"], Some(col), 0.15, None);
            out.put(&["terrain_boundary_holo"], Some(col), 0.22, None);
            let w = self.alpha(gk, "y101");
            if w < 0.995 {
                let s = (w * w).clamp(0.05, 1.);
                out.numbers.insert("landing_map_surface_strength", s);
                out.numbers.insert("landing_map_edge_strength", s.max(0.1));
            }
        }

        // Orbit lines and supercruise streaks.
        out.put_scaled(&["orbit_lines"], c("x39", "y75"), self.light("w39"), 0.2);
        out.put(
            &["side_lines", "fx_sc_lines"],
            c("x176", "w120"),
            0.35,
            None,
        );

        // Scanners & mining waves.
        out.put(
            &[
                "pwa_pulse_wave",
                "nomad_wave",
                "analyser_wave",
                "hand_sampler_wave",
                "mining_deposits",
            ],
            dim(blue("x42", "w93"), "w42"),
            0.35,
            None,
        );
        out.put(&["pwa_colour"], blue("x41", "z93"), 0.35, None);
        out.put(&["fss_signal_glow"], blue("x199", "z118"), 0.35, None);
        out.put(
            &["fss_centre"],
            blue("x198", "z118"),
            0.45,
            Some(
                out.colours
                    .get("sf_fss_dss")
                    .copied()
                    .unwrap_or_else(stock_cyan),
            ),
        );

        // The SRV: its wave scanner's sweep and what that finds, and its turret's display.
        out.put(
            &["hud_wave_scanner"],
            c("x211", "w210"),
            0.45,
            Some(cockpit),
        );
        out.put(&["wave_scanner_upper"], c("x210", "w210"), 0.65, None);
        out.put(&["sf_srv_hud"], c("x147", "w73"), 0.45, Some(cockpit));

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
        if self.strength("w115") != 1. {
            let orbit = out
                .colours
                .get("orbit_lines")
                .copied()
                .unwrap_or_else(stock_cyan);
            out.put(
                &["fss_orbit_lines"],
                Some(orbit.lit(0.6).dim(self.light("w115"), 0.15)),
                0.,
                None,
            );
        }
        self.lights(&mut out);
        self.shared(&mut out, body);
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
            out.put(&["hud_cap_sys"], bar("x223"), 0.45, Some(cockpit));
        }
        self.numbers(&mut out);
        out
    }

    fn radar(&self, out: &mut Rows) {
        let c = |key, mode| self.colour(key, mode, ORANGE);
        // Contacts and world reticles (only set when y139 is custom or matrix-driven).
        let hostile = c("x247", "y139");
        let friendly = c("x246", "y139");
        let neutral = c("x245", "y139");
        let wing = c("x238", "y139");
        out.put(&["radar_hostile", "reticle_hostile"], hostile, 0.5, None);
        out.put(
            &["radar_friendly", "reticle_friendly"],
            friendly,
            0.45,
            None,
        );
        out.put(&["radar_neutral", "reticle_neutral"], neutral, 0.45, None);
        out.put(&["radar_wing", "reticle_wing"], wing, 0.45, None);
        out.put(&["hud_pip_crew"], wing, 0.45, None);

        // Keep cargo/wake distinguishable if a custom contact was made white/pale grey.
        if hostile.is_some() || friendly.is_some() || neutral.is_some() || wing.is_some() {
            let contacts = [
                hostile.unwrap_or(C(2., 0.92, 1.)),
                friendly.unwrap_or(C(125., 0.8, 1.)),
                neutral.unwrap_or(C(40., 0.85, 1.)),
                wing.unwrap_or(C(205., 0.8, 1.)),
            ];
            if C(0., 0., 1.).nearest(&contacts) < 20. {
                let grey = [0.75, 0.5, 0.4]
                    .map(|v| C(0., 0., v))
                    .into_iter()
                    .find(|x| x.nearest(&contacts) >= 20.)
                    .unwrap_or(C(0., 0., 0.4));
                out.put(&["radar_cargo_wake"], Some(grey), 0., None);
            }
        }

        // Radar disc/grid and outer rim (sensor cone follows the radar disc, not an unrelated accent).
        let disc = self.scene_rgb("x237", "y106", ORANGE);
        let rings = self.scene_rgb("x236", "y106", ORANGE);
        out.put_scaled(
            &["radar_dome", "radar_sensor_cone"],
            disc,
            self.light("w237"),
            0.12,
        );
        out.put_scaled(&["radar_spheres"], rings, self.light("w236"), 0.16);

        // Planets and station hologram.
        let planets = c("x241", "z138")
            .or_else(|| c("x242", "z138"))
            .or_else(|| c("x243", "z138"));
        out.put(
            &["radar_planet_poi", "target_holo_station"],
            planets,
            0.35,
            None,
        );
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
    fn shared(&self, out: &mut Rows, body: Option<C>) {
        let c = |key, mode| self.colour(key, mode, ORANGE);
        out.put(
            &["hud_speed_turn_marks"],
            self.colour("x222", "x136", CYAN)
                .map(|x| x.dim(self.light("w222"), 0.35)),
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
        if let Some(&scanner) = out.colours.get("sf_fss_dss") {
            out.put(&["fss_wave"], Some(scanner), 0.45, None);
        }
        let mission = match self.mode("z111") {
            100 => c("x91", "z111"),
            199 => body,
            _ => None,
        };
        out.put(&["fss_mission"], mission, 0.5, None);
        out.put(
            &["exclusion_zones"],
            c("x44", "y75").map(|x| x.dim(self.light("w44"), 0.4)),
            0.35,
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
        ] {
            for (part, col) in [("outer", outer), (mid, middle), ("inner", inner)] {
                let col = col.map(|x| x.dim(self.light(by), 0.35));
                out.put(&[&format!("{prefix}_{part}")], col, 0.45, None);
            }
        }
        out.put(&["shield_full"], outer, 0.5, None);
        if self.mode("y30") == 100 {
            for (part, key) in [("outer", "x34"), ("middle", "x33"), ("inner", "x32")] {
                let col = self.colour(key, "y30", CYAN);
                out.put(&[&format!("on_foot_shield_ring_{part}")], col, 0.45, None);
            }
        }
        out.put(&["shield_dead"], ring("x159"), 0.45, None);
        for ship in ["own", "tgt"] {
            let base = out
                .colours
                .get(&format!("hud_{ship}_shield_outer"))
                .copied();
            out.put(
                &[&format!("hud_{ship}_shield_percent")],
                ring("x88"),
                0.55,
                base,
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
