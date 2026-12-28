use crate::{
    FoundFiles,
    colour::{CYAN, Colour as C, ORANGE},
};
use std::collections::BTreeMap;

pub(crate) type Palette = BTreeMap<&'static str, C>;

impl FoundFiles {
    pub(super) fn mode(&self, key: &str) -> i32 {
        self.values
            .get(key)
            .map(|n| *n as i32)
            .or_else(|| self.inferred_modes.get(key).copied())
            .unwrap_or(200)
    }

    pub(super) fn through(&self, rgb: [f64; 3]) -> Option<C> {
        let rows = self.matrix?;
        let out = [0, 1, 2].map(|j| (0..3).map(|i| rows[i][j] * rgb[i]).sum::<f64>());
        let scale = out.into_iter().fold(1., f64::max);
        Some(C::hsv(out.map(|x| x / scale)))
    }

    pub(super) fn uses_matrix(&self, mode: &str) -> bool {
        // Light and glow in the world, and the suit's bars: the game draws these without the HUD's matrix.
        const PLAIN: [&str; 7] = ["y93", "z93", "w93", "w249", "y19", "w160", "w159"];
        self.mode(mode) == 199
            || (self.game_colours
                && !PLAIN.contains(&mode)
                && self.mode(mode) == 200
                && self
                    .matrix
                    .is_some_and(|m| m != [[1., 0., 0.], [0., 1., 0.], [0., 0., 1.]]))
    }

    pub(super) fn colour(&self, key: &str, mode: &str, game: [f64; 3]) -> Option<C> {
        let c = match self.mode(mode) {
            _ if self.uses_matrix(mode) => {
                let native = match key {
                    // EDHM's suit XML mode deliberately starts with the ship's orange.
                    "x31" | "x37" if self.game_colours && self.mode(mode) == 199 => ORANGE,
                    "x246" if self.game_colours => [0., 1., 0.],
                    "x247" | "x159" if self.game_colours => [1., 0., 0.],
                    "x238" | "x228" | "x88" if self.game_colours => CYAN,
                    _ => game,
                };
                self.through(native)?
            }
            100..=103 => C::packed(*self.values.get(key)?),
            _ => return None,
        };
        (c.2 >= 0.22).then_some(c)
    }

    pub(super) fn strength(&self, key: &str) -> f64 {
        let base = match key {
            "w39" | "w176" | "w236" | "w237" => 0.8,
            "w115" => 0.5,
            _ => 1.,
        };
        self.values.get(key).copied().unwrap_or(base) / base
    }

    pub(super) fn palette(&self) -> Palette {
        let c = |key, mode| self.colour(key, mode, ORANGE);
        let blue = |key, mode| self.colour(key, mode, CYAN);
        let main = c("x204", "z104")
            .or(c("x76", "x75"))
            .or(self.through(ORANGE))
            .unwrap_or(C(26.1, 1., 1.))
            .lit(0.45);
        let second = [
            blue("x178", "z75"),
            c("x53", "z75"),
            c("x208", "w206"),
            c("x232", "x137"),
            c("x76", "x75"),
            c("x98", "z97"),
            blue("x51", "x140"),
        ]
        .into_iter()
        .flatten()
        .find(|x| x.apart(main) > 15. && !(x.red() && x.1 > 0.6))
        .unwrap_or(C(main.0, 0.55 * main.1, 1.))
        .lit(0.45);
        let analysis = blue("x54", "w140")
            .or(blue("x129", "z114"))
            .or(blue("x200", "z118"))
            .filter(|x| !(x.red() && x.1 > 0.6))
            .unwrap_or(second)
            .lit(0.45);
        let status = [
            c("x45", "x141"),
            c("x52", "x140"),
            c("x58", "y141"),
            c("x56", "y141"),
            c("x59", "y141"),
            blue("x220", "w135"),
            c("x55", "x141"),
        ]
        .into_iter()
        .flatten()
        .find(|x| x.warm() && !(x.red() && x.1 > 0.75 && x.0 < 20.))
        .unwrap_or(C(40., 0.85, 1.))
        .lit(0.75);

        let hostile = c("x247", "y139")
            .filter(|x| x.bad())
            .unwrap_or(C(2., 0.92, 1.))
            .lit(0.7);
        let friendly = c("x246", "y139")
            .filter(|x| x.good())
            .unwrap_or(C(125., 0.8, 1.))
            .lit(0.6);
        let neutral = [
            c("x245", "y139").unwrap_or(C(40., 0.85, 1.)).lit(0.6),
            C(45., 0.8, 1.),
        ]
        .into_iter()
        .find(|x| !x.alarm() && x.nearest(&[hostile, friendly]) >= 32.)
        .unwrap_or(C(0., 0., 1.));
        let contacts = [hostile, friendly, neutral];
        let mut wing = c("x238", "y139").unwrap_or(C(205., 0.8, 1.)).lit(0.6);
        if wing.nearest(&contacts) < 25. || (self.game_colours && wing.red()) {
            wing = C(205., 0.8, 1.);
            for alt in [C(255., 0.6, 1.), C(300., 0.5, 1.)] {
                if alt.nearest(&contacts) > wing.nearest(&contacts) {
                    wing = alt;
                }
            }
        }
        let grey = [0.75, 0.5, 0.4]
            .map(|v| C(0., 0., v))
            .into_iter()
            .find(|x| x.nearest(&[hostile, friendly, neutral, wing]) >= 20.)
            .unwrap_or(C(0., 0., 0.4));
        let disc = c("x237", "y106").unwrap_or(C(main.0, main.1, main.2 * 0.8));
        let rings = c("x236", "y106").unwrap_or(main);
        let mut orbit = c("x39", "y75").unwrap_or(main);
        if orbit.alarm() {
            orbit = if second.alarm() { analysis } else { second };
        }
        Palette::from([
            ("Main", main),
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
            ("Disc", disc.lit(0.35).dim(self.strength("w237"), 0.2)),
            ("Rings", rings.lit(0.45).dim(self.strength("w236"), 0.25)),
            ("Cone", second),
            ("OwnShip", C(0., 0., 1.)),
            ("Illegal", C(285., 0.55, 1.)),
            ("Orbit", orbit.lit(0.45).dim(self.strength("w39"), 0.15)),
        ])
    }
}
