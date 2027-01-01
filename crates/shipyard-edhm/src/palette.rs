use crate::{
    FoundFiles,
    colour::{CYAN, Colour as C, ORANGE, PANEL, linear},
};

/// EDHM puts most colours into a menu's own picture, before the game turns that into light. These rows go into the finished light
/// instead: holograms, radar, lines in space, cabin lights, and the gauges it draws over the panels. So the same colour looks as picked
/// here and deeper there.
fn in_light(key: &str, mode: &str) -> bool {
    let row = key[1..].parse().unwrap_or(0);
    // The turret display's brightness shares its row with the cabin's second colour.
    mode == "y68"
        || key != "w70"
            && matches!(
                row,
                29 | 39..=44 | 46 | 47 | 69 | 70 | 72 | 73 | 90 | 94 | 101 | 105 | 115 | 132 | 145 | 170 | 175 | 176
                    | 184 | 199 | 212 | 214..=218 | 221..=227 | 231..=233 | 236..=255
            )
}

impl FoundFiles {
    pub(super) fn mode(&self, key: &str) -> i32 {
        self.values
            .get(key)
            .map(|n| *n as i32)
            .or_else(|| self.inferred_modes.get(key).copied())
            .unwrap_or(200)
    }

    pub(super) fn has_matrix(&self) -> bool {
        self.matrix
            .is_some_and(|m| m != [[1., 0., 0.], [0., 1., 0.], [0., 0., 1.]])
    }

    /// The matrix on a colour of the game, as light. Each channel ends at full: a matrix that asks for more changes the hue.
    fn mixed(&self, game: [f64; 3], in_light: bool) -> Option<[f64; 3]> {
        let rows = self.matrix?;
        let light = game.map(|x| x.powf(PANEL));
        let of = if in_light { light } else { game };
        let out = [0, 1, 2].map(|j| {
            let sum: f64 = (0..3).map(|i| rows[i][j] * of[i]).sum();
            sum.clamp(0., 1.)
        });
        Some(if in_light {
            out
        } else {
            out.map(|x| x.powf(PANEL))
        })
    }

    /// Everything on a panel or in a menu that has no setting of its own. None when the theme leaves the matrix at stock orange.
    pub(super) fn body(&self) -> Option<C> {
        self.has_matrix()
            .then(|| self.mixed(ORANGE, self.game_matrix).map(C::lit_by))
            .flatten()
    }

    /// Whether the matrix colours what this mode is for: EDHM's own only where the mode asks for it, the game's also what EDHM leaves alone.
    pub(super) fn uses_matrix(&self, mode: &str) -> bool {
        // Light and glow in the world, and the suit's bars: the game draws these without the HUD's matrix.
        const PLAIN: [&str; 7] = ["y93", "z93", "w93", "w249", "y19", "w160", "w159"];
        let named = self.values.contains_key(mode) || self.inferred_modes.contains_key(mode);
        self.has_matrix()
            && (self.mode(mode) == 199
                || (self.mode(mode) == 200
                    && (self.game_matrix || !named)
                    && !PLAIN.contains(&mode)))
    }

    /// The alpha channel of a 4-component EDHM colour (0..1). 1 when unset or driven by the matrix.
    pub(super) fn alpha(&self, key: &str, mode: &str) -> f64 {
        if self.uses_matrix(mode) {
            return 1.;
        }
        if let Some(&w) = self.alphas.get(key) {
            return w.clamp(0., 1.);
        }
        let Some(&packed) = self.values.get(key) else {
            return 1.;
        };
        match (packed as i64 >> 24) & 255 {
            0 => 1.,
            _ if mode == "y139" => 1.,
            n => n as f64 / 255.,
        }
    }

    fn matrix_colour(&self, key: &str, mode: &str, game: [f64; 3], light: bool) -> Option<C> {
        let game = match key {
            // EDHM's suit XML mode deliberately starts with the ship's orange.
            "x31" | "x37" if self.mode(mode) == 199 => ORANGE,
            "x246" => [0., 1., 0.],
            "x247" | "x159" => [1., 0., 0.],
            "x238" | "x228" | "x88" => CYAN,
            _ => game,
        };
        let after = light || self.mode(mode) != 199;
        self.mixed(game, after).map(C::lit_by)
    }

    /// The colour an element has in EDHM, also black. `game` is what it is without EDHM.
    pub(super) fn shown(&self, key: &str, mode: &str, game: [f64; 3]) -> Option<C> {
        let light = in_light(key, mode);
        if self.uses_matrix(mode) {
            return self.matrix_colour(key, mode, game, light);
        }
        if !(100..=103).contains(&self.mode(mode)) {
            return None;
        }
        let packed = *self.values.get(key)?;
        // A see-through colour is a darker one on a dark screen. 0 in packed JSON means no alpha byte was stored.
        let clear = self.alpha(key, mode);
        // EDHM adds the compass's own red, green and a booster up and multiplies its colour with that. Full is the most a panel holds, so
        // a bright colour becomes paler.
        let boost = match key {
            "x219" => {
                ORANGE[0] + ORANGE[1] + self.values.get("w219").copied().unwrap_or(1.).max(0.)
            }
            _ => 1.,
        };
        let number = C::packed(packed)
            .rgb()
            .map(|x| (linear(x) * clear * boost).min(1.));
        Some(C::lit_by(if light {
            number
        } else {
            number.map(|x| x.powf(PANEL))
        }))
    }

    /// The same, but none for what the theme makes so dark that it is meant to be off.
    pub(super) fn colour(&self, key: &str, mode: &str, game: [f64; 3]) -> Option<C> {
        let dark = if self.uses_matrix(mode) {
            false
        } else {
            C::packed(*self.values.get(key)?).2 < 0.22
        };
        self.shown(key, mode, game).filter(|c| !dark && c.2 >= 0.05)
    }

    /// Pure RGB colour without folding alpha into brightness, keeping intentional dark hues for HDR scene layers (radar disc, landing terrain).
    /// Only pure black (`0x000000`) is treated as switched off.
    pub(super) fn scene_rgb(&self, key: &str, mode: &str, game: [f64; 3]) -> Option<C> {
        let light = in_light(key, mode);
        if self.uses_matrix(mode) {
            return self.matrix_colour(key, mode, game, light);
        }
        if !(100..=103).contains(&self.mode(mode)) {
            return None;
        }
        let packed = *self.values.get(key)?;
        if packed as i64 & 0xffffff == 0 {
            return None;
        }
        let number = C::packed(packed).rgb().map(linear);
        Some(C::lit_by(if light {
            number
        } else {
            number.map(|x| x.powf(PANEL))
        }))
    }

    fn template(key: &str) -> f64 {
        match key {
            "w39" | "w176" | "w236" | "w237" => 0.8,
            "w115" | "y73" | "z73" => 0.5,
            "w70" => 1.1,
            "w44" | "x132" => 0.7,
            "x97" => 0.9,
            _ => 1.,
        }
    }
    /// A slider against EDHM's own setting, which is 1.
    pub(super) fn strength(&self, key: &str) -> f64 {
        let base = Self::template(key);
        self.values.get(key).copied().unwrap_or(base) / base
    }
    /// The same as a share of the light.
    pub(super) fn light(&self, key: &str) -> f64 {
        let x = self.strength(key).max(0.);
        if in_light(key, "") { x } else { x.powf(PANEL) }
    }
}
