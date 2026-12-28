#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Colour(pub f64, pub f64, pub f64);

pub(crate) const ORANGE: [f64; 3] = [1., 0.435, 0.];
pub(crate) const CYAN: [f64; 3] = [0., 0.8, 1.];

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

    pub fn between(self, other: Self) -> Self {
        let turn = (other.0 - self.0 + 540.) % 360. - 180.;
        Self(
            (self.0 + turn / 2.).rem_euclid(360.),
            (self.1 + other.1) / 2.,
            (self.2 + other.2) / 2.,
        )
    }

    pub fn lit(self, least: f64) -> Self {
        Self(self.0, self.1, self.2.max(least))
    }
    pub fn dim(self, by: f64, least: f64) -> Self {
        Self(self.0, self.1, (self.2 * by).clamp(least.min(self.2), 1.))
    }
    pub fn red(self) -> bool {
        self.1 >= 0.3 && (self.0 <= 34. || self.0 >= 338.)
    }
    /// Strong enough to be read as red: a tan or a brown is red by its hue alone.
    pub fn bad(self) -> bool {
        self.red() && (self.1 >= 0.6 || !(20. ..=34.).contains(&self.0))
    }
    pub fn alarm(self) -> bool {
        self.red() && self.1 > 0.5 && !(20. ..=34.).contains(&self.0)
    }
    pub fn warm(self) -> bool {
        self.1 >= 0.18 && (self.0 <= 68. || self.0 >= 338.)
    }
    pub fn good(self) -> bool {
        self.1 >= 0.18 && (76. ..=262.).contains(&self.0)
    }

    // Distances in CIELAB let us reject contacts that look alike even across the hue wrap.
    pub fn lab(self) -> [f64; 3] {
        let Self(h, s, v) = self;
        let sector = h / 360. * 6.;
        let f = sector.fract();
        let (p, q, t) = (v * (1. - s), v * (1. - s * f), v * (1. - s * (1. - f)));
        let [r, g, b] = match sector as usize % 6 {
            0 => [v, t, p],
            1 => [q, v, p],
            2 => [p, v, t],
            3 => [p, q, v],
            4 => [t, p, v],
            _ => [v, p, q],
        }
        .map(|x| {
            if x <= 0.04045 {
                x / 12.92
            } else {
                ((x + 0.055) / 1.055).powf(2.4)
            }
        });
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
