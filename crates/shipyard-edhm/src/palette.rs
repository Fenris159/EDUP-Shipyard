use crate::{
    FoundFiles,
    colour::{CYAN, Colour as C, ORANGE, PANEL, linear},
};
use std::collections::BTreeMap;

pub(crate) type Palette = BTreeMap<&'static str, C>;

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

    /// Everything on a panel or in a menu that has no setting of its own.
    pub(super) fn body(&self) -> Option<C> {
        self.mixed(ORANGE, self.game_matrix).map(C::lit_by)
    }

    /// Whether the matrix colours what this mode is for: EDHM's own only where the mode asks for it, the game's also what EDHM leaves alone.
    pub(super) fn uses_matrix(&self, mode: &str) -> bool {
        // Light and glow in the world, and the suit's bars: the game draws these without the HUD's matrix.
        const PLAIN: [&str; 7] = ["y93", "z93", "w93", "w249", "y19", "w160", "w159"];
        let named = self.values.contains_key(mode) || self.inferred_modes.contains_key(mode);
        self.mode(mode) == 199
            || (self.mode(mode) == 200
                && (self.game_matrix || !named)
                && !PLAIN.contains(&mode)
                && self
                    .matrix
                    .is_some_and(|m| m != [[1., 0., 0.], [0., 1., 0.], [0., 0., 1.]]))
    }

    /// The colour an element has in EDHM, also black. `game` is what it is without EDHM.
    pub(super) fn shown(&self, key: &str, mode: &str, game: [f64; 3]) -> Option<C> {
        let light = in_light(key, mode);
        if self.uses_matrix(mode) {
            let game = match key {
                // EDHM's suit XML mode deliberately starts with the ship's orange.
                "x31" | "x37" if self.mode(mode) == 199 => ORANGE,
                "x246" => [0., 1., 0.],
                "x247" | "x159" => [1., 0., 0.],
                "x238" | "x228" | "x88" => CYAN,
                _ => game,
            };
            let after = light || self.mode(mode) != 199;
            return self.mixed(game, after).map(C::lit_by);
        }
        if !(100..=103).contains(&self.mode(mode)) {
            return None;
        }
        let packed = *self.values.get(key)?;
        // A see-through colour is a darker one on a dark screen. 0 is a file that says nothing about it.
        let clear = match (packed as i64 >> 24) & 255 {
            0 => 1.,
            _ if mode == "y139" => 1.,
            n => n as f64 / 255.,
        };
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

    pub(super) fn palette(&self) -> Palette {
        let c = |key, mode| self.colour(key, mode, ORANGE);
        let blue = |key, mode| self.colour(key, mode, CYAN);
        let main = c("x204", "z104")
            .or(c("x76", "x75"))
            .or(self.body())
            .unwrap_or(C::lit_by(ORANGE.map(|x| x.powf(PANEL))))
            .lit(0.45);
        let body = self.body().or(c("x76", "x75")).unwrap_or(main).lit(0.45);
        let second = [
            blue("x178", "z75"),
            c("x53", "z75"),
            c("x208", "w206"),
            c("x232", "x137"),
            c("x76", "x75"),
            Some(body),
            c("x98", "z97"),
            blue("x51", "x140"),
        ]
        .into_iter()
        .flatten()
        .find(|x| x.apart(main) > 15.)
        .unwrap_or(C(main.0, 0.55 * main.1, 1.))
        .lit(0.45);
        let analysis = blue("x54", "w140")
            .or(blue("x129", "z114"))
            .or(blue("x200", "z118"))
            .unwrap_or(second)
            .lit(0.45);
        let accents = [
            c("x45", "x141"),
            c("x52", "x140"),
            c("x58", "y141"),
            c("x56", "y141"),
            c("x59", "y141"),
            blue("x220", "w135"),
            c("x55", "x141"),
        ];
        let status = accents
            .into_iter()
            .flatten()
            .find(|x| x.warm())
            .or(accents.into_iter().flatten().next())
            .unwrap_or(C(40., 0.85, 1.))
            .lit(0.75);

        let hostile = c("x247", "y139").unwrap_or(C(2., 0.92, 1.)).lit(0.7);
        let friendly = c("x246", "y139").unwrap_or(C(125., 0.8, 1.)).lit(0.6);
        let neutral = c("x245", "y139").unwrap_or(C(40., 0.85, 1.)).lit(0.6);
        let wing = c("x238", "y139").unwrap_or(C(205., 0.8, 1.)).lit(0.6);
        let grey = [0.75, 0.5, 0.4]
            .map(|v| C(0., 0., v))
            .into_iter()
            .find(|x| x.nearest(&[hostile, friendly, neutral, wing]) >= 20.)
            .unwrap_or(C(0., 0., 0.4));
        let disc = c("x237", "y106").unwrap_or(main.dim(0.7, 0.));
        let rings = c("x236", "y106").unwrap_or(main);
        let orbit = c("x39", "y75").unwrap_or(main);
        Palette::from([
            ("Main", main),
            ("Body", body),
            ("Second", second),
            ("MainSecond", main.between(second)),
            ("Analysis", analysis),
            ("Status", status),
            ("Hostile", hostile),
            ("Friendly", friendly),
            ("Neutral", neutral),
            ("Wing", wing),
            ("Cargo", grey),
            ("Planets", c("x241", "z138").unwrap_or(second)),
            ("Disc", disc.lit(0.35).dim(self.light("w237"), 0.2)),
            ("Rings", rings.lit(0.45).dim(self.light("w236"), 0.25)),
            ("Cone", second),
            ("OwnShip", C(0., 0., 1.)),
            ("Illegal", C(285., 0.55, 1.)),
            ("Orbit", orbit.lit(0.45).dim(self.light("w39"), 0.15)),
        ])
    }
}
