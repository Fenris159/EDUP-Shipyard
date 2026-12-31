/// A colour as it is seen on screen: hue, saturation, value. The rules below judge what the player sees, wherever the colour is used.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Colour(pub f64, pub f64, pub f64);

// The interface's own two colours, as the game's menus have them.
pub(crate) const ORANGE: [f64; 3] = [1., 111. / 255., 0.];
pub(crate) const CYAN: [f64; 3] = [0., 0.8, 1.];
/// The game turns the numbers of a menu or panel into light with this power, not with the one of a picture file.
pub(crate) const PANEL: f64 = 1.6;

pub(crate) fn linear(x: f64) -> f64 {
    if x <= 0.04045 {
        x / 12.92
    } else {
        ((x + 0.055) / 1.055).powf(2.4)
    }
}
pub(crate) fn srgb(x: f64) -> f64 {
    if x <= 0.0031308 {
        12.92 * x
    } else {
        1.055 * x.powf(1. / 2.4) - 0.055
    }
}
fn largest(rgb: [f64; 3]) -> f64 {
    rgb.into_iter().fold(0., f64::max)
}

/// What a row of edup-next makes of the colour picked for it.
#[derive(Clone, Copy, PartialEq)]
pub(crate) enum Surface {
    /// Panels, menus, gauges: a number that the game turns into light like its own.
    Panel,
    /// Holograms, the radar, lights and lines in space: the picked colour, its value a plain share of the light.
    Scene,
    /// What scanners and mining light up: the picked numbers are the light.
    Glow,
}

impl Surface {
    pub fn of(key: &str) -> Self {
        const GLOW: [&str; 10] = [
            "pwa_colour",
            "pwa_core_motherlode",
            "pwa_pulse_wave",
            "pwa_ring_hotspot",
            "analyser_finds",
            "analyser_wave",
            "mining_wave",
            "mining_deposits",
            "mining_radar_sweep",
            "dss_ring_scan",
        ];
        const SCENE: [&str; 13] = [
            "orbit_lines",
            "fss_orbit_lines",
            "exclusion_zones",
            "side_lines",
            "landing_map_surface",
            "terrain_boundary_holo",
            "dss_planet_grid",
            "dss_probe_impact",
            "fss_signal_glow",
            "pwa_module_highlight",
            "region_marks",
            "hand_sampler_wave",
            "shield_dead",
        ];
        const GROUPS: [&str; 15] = [
            "nv_",
            "radar_",
            "reticle_",
            "own_ship_holo_",
            "target_holo_",
            "holo_",
            "fx_",
            "light_",
            "seat_",
            "footwell_",
            "cabin_",
            "srv_",
            "nomad_",
            "dss_heatmap_",
            "shield_full",
        ];
        if GLOW.contains(&key) {
            Self::Glow
        } else if SCENE.contains(&key) || GROUPS.iter().any(|g| key.starts_with(g)) {
            Self::Scene
        } else {
            Self::Panel
        }
    }

    /// The pick that looks like this colour.
    pub fn pick(self, c: Colour) -> Colour {
        let light = c.light();
        match self {
            Self::Panel => Colour::hsv(light.map(|x| x.powf(1. / PANEL))),
            Self::Scene => {
                let most = largest(light);
                if most == 0. {
                    return Colour(0., 0., 0.);
                }
                let Colour(h, s, _) = Colour::hsv(light.map(|x| srgb(x / most)));
                Colour(h, s, most)
            }
            Self::Glow => Colour::hsv(light),
        }
    }

    /// What a pick looks like.
    pub fn seen(self, c: Colour) -> Colour {
        Colour::lit_by(match self {
            Self::Panel => c.rgb().map(|x| x.powf(PANEL)),
            Self::Scene => Colour(c.0, c.1, 1.).rgb().map(|x| linear(x) * c.2),
            Self::Glow => c.rgb(),
        })
    }
}

impl Colour {
    pub fn hsv(rgb: [f64; 3]) -> Self {
        let [r, g, b] = rgb.map(|x| x.clamp(0., 1.));
        let v = r.max(g).max(b);
        let chroma = v - r.min(g).min(b);
        if chroma == 0. {
            return Self(0., 0., v);
        }
        let [rc, gc, bc] = [r, g, b].map(|x| (v - x) / chroma);
        let h = if r == v {
            bc - gc
        } else if g == v {
            2. + rc - bc
        } else {
            4. + gc - rc
        };
        Self((h / 6.).rem_euclid(1.) * 360., chroma / v, v)
    }

    pub fn packed(n: f64) -> Self {
        let n = n as i64;
        Self::hsv([16, 8, 0].map(|shift| ((n >> shift) & 255_i64) as f64 / 255.))
    }

    pub fn rgb(self) -> [f64; 3] {
        let Self(h, s, v) = self;
        let sector = h / 60.;
        let f = sector.fract();
        let (p, q, t) = (v * (1. - s), v * (1. - s * f), v * (1. - s * (1. - f)));
        match sector as usize % 6 {
            0 => [v, t, p],
            1 => [q, v, p],
            2 => [p, v, t],
            3 => [p, q, v],
            4 => [t, p, v],
            _ => [v, p, q],
        }
    }
    pub fn light(self) -> [f64; 3] {
        self.rgb().map(linear)
    }
    pub fn lit_by(light: [f64; 3]) -> Self {
        Self::hsv(light.map(srgb))
    }
    /// The same colour with this much light in its strongest channel.
    pub fn with_light(self, light: f64) -> Self {
        let most = largest(self.light());
        if most == 0. {
            Self::lit_by([light; 3])
        } else {
            Self::lit_by(self.light().map(|x| x * light / most))
        }
    }

    pub fn between(self, other: Self) -> Self {
        let turn = (other.0 - self.0 + 540.) % 360. - 180.;
        Self(
            (self.0 + turn / 2.).rem_euclid(360.),
            (self.1 + other.1) / 2.,
            (self.2 + other.2) / 2.,
        )
    }

    // `least` is a value as a panel's row has it.
    pub fn lit(self, least: f64) -> Self {
        let least = least.powf(PANEL);
        if largest(self.light()) < least {
            self.with_light(least)
        } else {
            self
        }
    }
    /// `by` is a share of the light.
    pub fn dim(self, by: f64, least: f64) -> Self {
        let now = largest(self.light());
        if by == 1. {
            return self;
        }
        self.with_light((now * by).clamp(least.powf(PANEL).min(now), 1.))
    }
    pub fn at_most(self, most: f64) -> Self {
        self.with_light(largest(self.light()).min(most))
    }
    pub fn warm(self) -> bool {
        self.1 >= 0.18 && (self.0 <= 68. || self.0 >= 338.)
    }

    // Distances in CIELAB let us reject contacts that look alike even across the hue wrap.
    pub fn lab(self) -> [f64; 3] {
        let [r, g, b] = self.light();
        let [x, y, z] = [
            (0.4124 * r + 0.3576 * g + 0.1805 * b) / 0.9505,
            0.2126 * r + 0.7152 * g + 0.0722 * b,
            (0.0193 * r + 0.1192 * g + 0.9505 * b) / 1.089,
        ]
        .map(|t| {
            if t > 0.008856 {
                t.powf(1. / 3.)
            } else {
                7.787 * t + 16. / 116.
            }
        });
        [116. * y - 16., 500. * (x - y), 200. * (y - z)]
    }
    pub fn apart(self, other: Self) -> f64 {
        let [x, y, z] = self.lab();
        let [a, b, c] = other.lab();
        (x - a).hypot(y - b).hypot(z - c)
    }
    pub fn nearest(self, others: &[Self]) -> f64 {
        others
            .iter()
            .map(|&c| self.apart(c))
            .fold(f64::INFINITY, f64::min)
    }
}
