use crate::{
    FoundFiles,
    colour::{CYAN, Colour as C, ORANGE},
    elements::Element,
    output::Rows,
    palette::Palette,
};

impl Rows {
    fn scale(&mut self, keys: &[&str], by: f64, least: f64) {
        for &key in keys {
            if let Some(c) = self.colours.get_mut(key) {
                *c = c.dim(by, least);
            }
        }
    }
}

impl FoundFiles {
    pub(super) fn extra(&self, out: &mut Rows, t: &Palette, catalog: &[Element]) {
        let c = |k, m| self.colour(k, m, ORANGE);
        let blue = |k, m| self.colour(k, m, CYAN);
        let by = |k| self.strength(k);
        let ratio = |k: &str, base: f64| self.values.get(k).copied().unwrap_or(base) / base;
        let old_lights = self.values.contains_key("y68");
        for e in catalog.iter().filter(|e| e.applies(false, old_lights)) {
            if let Some(mode) = e.paint {
                let col = self.colour(e.id(), mode, if e.blue { CYAN } else { ORANGE });
                let scale = e.slider.map_or(1., |k| ratio(k, e.base.unwrap_or(1.)));
                out.put(&e.rows, col.map(|x| x.dim(scale, 0.35)), 0.3, None);
            }
        }
        if self.mode("y68") == 101 {
            for (key, row) in [("x70", "light_left"), ("x71", "light_right")] {
                out.put(
                    &[row],
                    c(key, "y68").map(|x| x.dim(by("w71"), 0.3)),
                    0.3,
                    None,
                );
            }
        }
        let panels = [
            "sf_left_panel",
            "sf_right_panel",
            "sf_role_panel",
            "sf_menus",
            "sf_other_ui",
            "sf_gal_sys_maps",
        ];
        out.scale(&panels, by("w76"), 0.45);
        out.scale(
            &[
                "sf_left_panel_icons",
                "sf_right_panel_icons",
                "sf_role_panel_icons",
                "sf_menus_icons",
                "sf_other_ui_icons",
            ],
            by("w53"),
            0.45,
        );
        if self.mode("z119") == 101 || self.uses_matrix("z119") {
            out.put(
                &[
                    "rank_combat",
                    "rank_trade",
                    "rank_explorer",
                    "rank_mercenary",
                    "rank_exobiologist",
                ],
                c("x155", "z119"),
                0.45,
                None,
            );
        }
        if let Some(&v) = self.values.get("y157") {
            out.numbers.insert("holo_avatar_alpha", v / 1.2);
        }
        let text = c("x77", "w75");
        let analysis = match self.mode("w87") {
            100 => text,
            _ => blue("x144", "w87"),
        };
        out.put(
            &[
                "hud_analysis_name_left",
                "hud_analysis_name_right",
                "hud_analysis_ammo_left",
                "hud_analysis_ammo_right",
                "hud_analysis_label_primary",
                "hud_analysis_label_secondary",
            ],
            analysis,
            0.55,
            None,
        );
        let alt = match self.mode("w101") {
            101 => text,
            102 => c("x185", "z107"),
            _ => None,
        };
        if self.mode("z107") == 100 {
            out.put(
                &["hud_descent_alt_number"],
                alt.map(|x| x.dim(ratio("x97", 0.9), 0.45)),
                0.45,
                None,
            );
        }
        let approach = c("x52", "x140").map(|x| {
            let warning = if x.good() { C(26.1, 1., x.2) } else { x };
            warning.dim(by("w52"), 0.4)
        });
        out.put(
            &[
                "hud_cruise_speed_number",
                "hud_cruise_speed_bar",
                "hud_cruise_dist_number",
                "hud_cruise_dist_bar",
            ],
            approach,
            0.4,
            None,
        );
        if let Some(x) = c("x221", "x136") {
            out.put(
                &["hud_heat_gauge"],
                Some(x.dim(by("w221"), 0.35)),
                0.3,
                None,
            );
        }
        if let Some(x) = c("x227", "w133") {
            out.put(
                &["hud_power_frame"],
                Some(x.dim(by("w227"), 0.35)),
                0.45,
                Some(t["Main"]),
            );
        }

        let pip = c("x214", "w134").map(|x| x.dim(by("w214"), 0.35));
        out.put(
            &[
                "hud_pip_eng_filled",
                "hud_pip_wep_filled",
                "hud_power_letter_eng",
                "hud_power_letter_wep",
            ],
            pip,
            0.5,
            None,
        );
        if let (Some(full), Some(empty)) = (pip, out.colours.get("hud_pip_sys_empty")) {
            let scaled = empty.dim(by("z134"), 0.);
            if full.lab()[0] - scaled.lab()[0] >= 25. {
                out.put(
                    &[
                        "hud_pip_sys_empty",
                        "hud_pip_eng_empty",
                        "hud_pip_wep_empty",
                    ],
                    Some(scaled),
                    0.,
                    None,
                );
            }
        }
        if self.mode("y136") == 100 || self.uses_matrix("y136") {
            let top = c("x223", "y136").map(|x| x.dim(by("w223"), 0.35));
            out.put(
                &["hud_cap_sys", "hud_cap_eng", "hud_cap_wep"],
                top,
                0.45,
                None,
            );
        } else if let Some((kind, colours)) = &mut out.bars {
            let scales = if *kind == "bands" {
                ["w225", "w224", "w223"].map(by)
            } else {
                [by("w46"); 3]
            };
            for (x, scale) in colours.iter_mut().zip(scales) {
                *x = x.dim(scale, 0.45);
            }
        }

        for (target, key) in [
            ("hud_own_shield_percent", "w88"),
            ("hud_tgt_shield_percent", "z120"),
        ] {
            if by(key) != 1. {
                let percent = c("x88", "z105")
                    .filter(|x| !x.red())
                    .map(|x| x.dim(by(key), 0.45));
                out.put(&[target], percent, 0.45, None);
            }
        }
        let safe = [t["Main"], t["Second"], t["Analysis"]]
            .into_iter()
            .find(|x| x.good())
            .unwrap_or(t["Friendly"]);
        let outer = if self.mode("z105") == 100 {
            "x203"
        } else {
            "x228"
        };
        if c(outer, "z105").is_some_and(|x| x.red()) {
            out.put(
                &[
                    "hud_own_shield_outer",
                    "hud_tgt_shield_outer",
                    "shield_full",
                ],
                Some(safe),
                0.6,
                None,
            );
        }
        if blue("x34", "y30").is_some_and(|x| x.red()) {
            out.put(&["on_foot_shield_ring_outer"], Some(safe), 0.6, None);
        }
        if self.uses_matrix("y30") {
            let ring = blue("x34", "y30").filter(|x| !x.red());
            out.put(
                &[
                    "on_foot_shield_ring_outer",
                    "on_foot_shield_ring_middle",
                    "on_foot_shield_ring_inner",
                ],
                ring,
                0.45,
                None,
            );
        }
        out.scale(&["own_ship_holo_core"], ratio("x132", 0.7), 0.);
        let target = ratio("y73", 0.5);
        if let Some(n) = c("x72", "y101").filter(|x| !x.alarm())
            && (by("w72") != 1. || target != 1.)
        {
            out.put(
                &["target_holo_neutral"],
                Some(n.dim(by("w72") * target, 0.35)),
                0.35,
                None,
            );
        }
        if self.mode("y101") == 100 {
            for (tone, key, slider, base) in [
                ("Friendly", "target_holo_friendly", "z73", 0.5),
                ("Hostile", "target_holo_hostile", "x105", 1.),
                ("Wing", "target_holo_wing", "y105", 1.),
            ] {
                let scale = ratio(slider, base) * target;
                if self.mode("y112") == 100 || scale != 1. {
                    let colour = if self.mode("y112") == 100 {
                        t[tone]
                    } else {
                        match tone {
                            "Friendly" => C(125., 0.9, 1.),
                            "Hostile" => C(0., 0.95, 1.),
                            _ => C(192., 0.95, 1.),
                        }
                    };
                    out.put(&[key], Some(colour.dim(scale, 0.35)), 0.35, None);
                }
            }
        }
        for (key, row) in [
            ("z109", "own_scan_strength"),
            ("x73", "target_scan_strength"),
            ("w114", "fss_bg_brightness"),
            ("z121", "fx_space_dust_alpha"),
        ] {
            if self.values.get(key) == Some(&0.) {
                out.numbers.insert(row, 0.);
            }
        }
        if self.mode("z142") == 1
            && self.mode("z121") != 0
            && let Some(&v) = self.values.get("x175")
        {
            out.put(
                &["fx_space_dust"],
                Some(C::packed(v).dim(by("w175"), 0.15)),
                0.,
                None,
            );
        }
        let selector = match self.mode("y124") {
            1 => Some("x199"),
            2 => Some("x200"),
            3 => Some("x198"),
            _ => None,
        };
        if let Some(s) = selector {
            out.put(
                &["fss_tuning"],
                blue(s, "z118").map(|x| x.dim(by("z124"), 0.4)),
                0.4,
                None,
            );
        }
    }

    // Some Horizons coordinates were reused for unrelated Odyssey controls.
    pub(super) fn legacy(&self) -> Self {
        let mut e = Self {
            matrix: self.matrix,
            game_colours: true,
            ..Self::default()
        };
        for (old, new, scale) in [
            ("x72", "x72", 1.),
            ("w72", "w72", 1.),
            ("z101", "z101", 1.),
            ("z109", "z109", 1.),
            ("w109", "x73", 1.),
            ("z121", "z121", 1.),
            ("w152", "w237", 0.8),
            ("x106", "w236", 0.8),
            ("y117", "w39", 0.8 / 0.3),
            ("w120", "w176", 0.8 / 0.6),
            ("w103", "w69", 1.),
            ("x111", "w90", 1.),
        ] {
            if let Some(&v) = self.values.get(old) {
                e.values.insert(new.into(), v * scale);
            }
        }
        for (key, value) in [("y101", 100.), ("y19", 100.), ("x89", 100.)] {
            e.values.insert(key.into(), value);
        }
        if self.mode("x117") == 9 {
            e.values.insert("y75".into(), 199.);
        }
        if self.mode("w113") == 1 {
            e.values.insert("x141".into(), 199.);
            e.values.insert("w140".into(), 199.);
        }
        if let Some(&v) = self.values.get("x122") {
            e.values.insert("w55".into(), v);
        }
        match self.mode("w116") {
            1 => {
                e.values.insert("x77".into(), 16777215.);
                e.values.insert("w75".into(), 100.);
            }
            3 => {
                e.values.insert("w75".into(), 199.);
            }
            4 => {
                if let Some(&v) = self.values.get("x116") {
                    e.values.insert("x77".into(), v);
                    e.values.insert("w75".into(), 100.);
                }
            }
            _ => {}
        }
        e
    }

    pub(super) fn legacy_rows(&self, out: &mut Rows) {
        if let Some(&v) = self.values.get("y100") {
            out.numbers.insert("global_gui_brightness", v / 5.);
        }
        for (name, c) in &mut out.colours {
            if name.ends_with("_fonts") {
                *c = c.dim(self.strength("w151"), 0.45);
            }
        }
        out.scale(
            &["hud_analysis_arc_left", "hud_analysis_arc_right"],
            self.strength("x122"),
            0.35,
        );
        if self.mode("x157") == 1 {
            for (base, keys) in [
                (
                    153,
                    &["sf_left_panel", "sf_right_panel", "sf_role_panel"][..],
                ),
                (158, &["sf_menus"][..]),
            ] {
                let mut m = [[0.; 3]; 3];
                let mut complete = true;
                for (i, row) in m.iter_mut().enumerate() {
                    for (j, axis) in ["x", "y", "z"].iter().enumerate() {
                        if let Some(&x) = self.values.get(&format!("{axis}{}", i + base)) {
                            row[j] = x;
                        } else {
                            complete = false;
                        }
                    }
                }
                if complete {
                    let e = Self {
                        matrix: Some(m),
                        ..Self::default()
                    };
                    out.put(keys, e.through(ORANGE), 0.45, None);
                }
            }
        }
        out.scale(
            &["sf_left_panel", "sf_right_panel", "sf_role_panel"],
            self.strength("z157"),
            0.45,
        );
    }
}
