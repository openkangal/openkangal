// SPDX-License-Identifier: AGPL-3.0-or-later
//! Surface textures and Voronoi cells as field leaves
//! (docs/design/surface-texture.md).
//!
//! - [`Texture`]: how deep a texture cuts into (or stands out of) chosen
//!   faces of a solid at a point: `depth · h(u, v) · w(p)` with `h` a
//!   pattern in `[0, 1]` over the face's coordinates (`u`, `v` from a
//!   [`Mapping`]) and `w` the weight of the chosen faces, falling to 0 at
//!   their borders. Added to the solid's signed distance it moves the
//!   surface by that much along the normal.
//! - [`VoronoiCells`]: the walls between the cells of seeded points in
//!   space, a fill like a TPMS sheet.
//!
//! Both are deterministic: own `atan2`, an integer hash for the seeds, and
//! the B-rep distance (itself deterministic) for the weight.

use crate::interval::Interval;
use crate::kind::DistanceKind;
use crate::leaf::{central_difference, difference_step, DistanceLeaf};
use glam::{DVec2, DVec3};
use kangal_geom::solid_distance::SolidDistance;
use std::f64::consts::{PI, TAU};
use std::sync::Arc;

/// The patterns of a surface texture.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Pattern {
    /// Grooves along both diagonals: pyramids (a diamond knurl).
    KnurlDiamond,
    /// V grooves across `u` (a straight knurl).
    KnurlStraight,
    /// Round hollows, hex packed.
    Dimples,
    /// Round bumps, hex packed.
    Bumps,
    /// Round-bottomed grooves across `u`.
    Grooves,
    /// Round-topped ribs across `u`.
    Ribs,
    /// Voronoi cells of seeded points sunk into the surface, their walls
    /// standing.
    Voronoi,
    /// A grayscale image: white stands out by the depth, black stays.
    Image,
}

impl Pattern {
    pub const ALL: [Pattern; 8] = [
        Pattern::KnurlDiamond,
        Pattern::KnurlStraight,
        Pattern::Dimples,
        Pattern::Bumps,
        Pattern::Grooves,
        Pattern::Ribs,
        Pattern::Voronoi,
        Pattern::Image,
    ];

    /// The name in files.
    pub fn name(self) -> &'static str {
        match self {
            Pattern::KnurlDiamond => "knurl_diamond",
            Pattern::KnurlStraight => "knurl_straight",
            Pattern::Dimples => "dimples",
            Pattern::Bumps => "bumps",
            Pattern::Grooves => "grooves",
            Pattern::Ribs => "ribs",
            Pattern::Voronoi => "voronoi",
            Pattern::Image => "image",
        }
    }

    pub fn from_name(name: &str) -> Option<Pattern> {
        Pattern::ALL.into_iter().find(|p| p.name() == name)
    }

    /// Does the pattern stand out of the surface (else it cuts in)?
    pub fn raised(self) -> bool {
        matches!(self, Pattern::Bumps | Pattern::Ribs | Pattern::Image)
    }
}

/// How a point gets its texture coordinates, in cells.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Mapping {
    /// The plane through `origin` across the unit `normal`: `u`, `v` along
    /// two axes in it.
    Planar { origin: DVec3, normal: DVec3 },
    /// Round the unit `axis` through `origin`: `u` the angle (a whole
    /// number of cells round the turn, the cell's arc taken at `radius`),
    /// `v` along the axis.
    Cylindrical {
        origin: DVec3,
        axis: DVec3,
        radius: f64,
    },
}

/// Two unit axes across the unit `n`, from the world axis least along it.
pub fn frame(n: DVec3) -> (DVec3, DVec3) {
    let a = if n.x.abs() <= n.y.abs() && n.x.abs() <= n.z.abs() {
        DVec3::X
    } else if n.y.abs() <= n.z.abs() {
        DVec3::Y
    } else {
        DVec3::Z
    };
    let e1 = (a - n * n.dot(a)).normalize();
    (e1, n.cross(e1))
}

/// Deterministic `atan(x)` (IEEE operations only): reduced to `[0, 1]`,
/// then by `π/6` below `tan(π/12)`, then a Taylor series.
pub fn atan(x: f64) -> f64 {
    if x.is_nan() {
        return f64::NAN;
    }
    let (sign, a) = if x < 0.0 { (-1.0, -x) } else { (1.0, x) };
    let (a, base) = if a > 1.0 {
        (1.0 / a, PI / 2.0)
    } else {
        (a, 0.0)
    };
    // tan(π/12) = 2 − √3.
    const T12: f64 = 0.267_949_192_431_122_7;
    const SQRT3: f64 = 1.732_050_807_568_877_2;
    let (t, off) = if a > T12 {
        ((a * SQRT3 - 1.0) / (a + SQRT3), PI / 6.0)
    } else {
        (a, 0.0)
    };
    let t2 = t * t;
    let mut acc = 0.0;
    for k in (0..12).rev() {
        let c = if k % 2 == 0 { 1.0 } else { -1.0 } / (2 * k + 1) as f64;
        acc = c + t2 * acc;
    }
    let r = off + t * acc;
    let r = if base > 0.0 { base - r } else { r };
    sign * r
}

/// Deterministic `atan2(y, x)` in `(−π, π]`.
pub fn atan2(y: f64, x: f64) -> f64 {
    if x > 0.0 {
        atan(y / x)
    } else if x < 0.0 {
        if y >= 0.0 {
            atan(y / x) + PI
        } else {
            atan(y / x) - PI
        }
    } else if y > 0.0 {
        PI / 2.0
    } else if y < 0.0 {
        -PI / 2.0
    } else {
        0.0
    }
}

/// The distance from `x` to the nearest whole number, in `[0, ½]`.
fn dn(x: f64) -> f64 {
    (x - (x + 0.5).floor()).abs()
}

/// An integer hash of a cell and a seed in `[0, 1)` (splitmix64).
fn hash(i: i64, j: i64, k: i64, seed: u64, salt: u64) -> f64 {
    let mut z = seed
        .wrapping_add((i as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15))
        .wrapping_add((j as u64).wrapping_mul(0xC2B2_AE3D_27D4_EB4F))
        .wrapping_add((k as u64).wrapping_mul(0x1656_67B1_9E37_79F9))
        .wrapping_add(salt.wrapping_mul(0x27D4_EB2F_1656_67C5));
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^= z >> 31;
    (z >> 11) as f64 / (1u64 << 53) as f64
}

/// How far a seed may sit from its cell's centre, as a part of the cell:
/// small enough that the nearest seeds of a point are in the 3 × 3 (× 3)
/// cells round it.
const JITTER: f64 = 0.6;

/// The distance from `p` (in cells) to the boundary of its Voronoi cell,
/// with the seeds of the cells round it (`wrap`: the cells repeat every
/// that many along `x`); 2-D when `dims` is 2.
fn voronoi_wall(p: DVec3, seed: u64, dims: usize, wrap: Option<i64>) -> f64 {
    let base = [p.x.floor() as i64, p.y.floor() as i64, p.z.floor() as i64];
    let mut seeds = [DVec3::ZERO; 27];
    let mut n = 0;
    let kr = if dims == 3 { -1..=1 } else { 0..=0 };
    for dk in kr {
        for dj in -1..=1 {
            for di in -1..=1 {
                let (i, j, k) = (base[0] + di, base[1] + dj, base[2] + dk);
                let hi = wrap.map_or(i, |w| i.rem_euclid(w));
                let off = |salt: u64| 0.5 + JITTER * (hash(hi, j, k, seed, salt) - 0.5);
                let z = if dims == 3 { k as f64 + off(2) } else { p.z };
                seeds[n] = DVec3::new(i as f64 + off(0), j as f64 + off(1), z);
                n += 1;
            }
        }
    }
    let seeds = &seeds[..n];
    let (mut best, mut bi) = (f64::INFINITY, 0);
    for (i, s) in seeds.iter().enumerate() {
        let d = p.distance_squared(*s);
        if d < best {
            best = d;
            bi = i;
        }
    }
    let s1 = seeds[bi];
    let mut wall = f64::INFINITY;
    for (i, s) in seeds.iter().enumerate() {
        if i == bi {
            continue;
        }
        let gap = s.distance(s1);
        if gap > 0.0 {
            wall = wall.min((p.distance_squared(*s) - best) / (2.0 * gap));
        }
    }
    wall
}

/// A grayscale image, its rows from the top, values in `[0, 1]`.
#[derive(Clone, Debug, PartialEq)]
pub struct GrayImage {
    pub width: usize,
    pub height: usize,
    pub pixels: Vec<f32>,
    /// The largest step between neighbouring pixels.
    step: f64,
    /// A hash of the pixels (a key for caches).
    pub key: u64,
}

impl GrayImage {
    /// An image of `width × height` values in `[0, 1]` (clamped); `None`
    /// when empty or the sizes do not match.
    pub fn new(width: usize, height: usize, mut pixels: Vec<f32>) -> Option<GrayImage> {
        if width == 0 || height == 0 || pixels.len() != width * height {
            return None;
        }
        let mut step = 0.0f64;
        let mut key = 0xcbf2_9ce4_8422_2325u64 ^ (width as u64) << 32 ^ height as u64;
        for y in 0..height {
            for x in 0..width {
                let v = pixels[y * width + x];
                let v = if v.is_finite() {
                    v.clamp(0.0, 1.0)
                } else {
                    0.0
                };
                pixels[y * width + x] = v;
                key = (key ^ u64::from(v.to_bits())).wrapping_mul(0x0100_0000_01b3);
            }
        }
        for y in 0..height {
            for x in 0..width {
                let v = pixels[y * width + x];
                let r = pixels[y * width + (x + 1) % width];
                let d = pixels[((y + 1) % height) * width + x];
                step = step
                    .max(f64::from((v - r).abs()))
                    .max(f64::from((v - d).abs()));
            }
        }
        Some(GrayImage {
            width,
            height,
            pixels,
            step,
            key,
        })
    }

    /// The value at `(u, v)` in images (one image per unit, repeated; `v`
    /// up), bilinear between pixel centres.
    pub fn sample(&self, u: f64, v: f64) -> f64 {
        let (w, h) = (self.width as f64, self.height as f64);
        let x = (u - u.floor()) * w - 0.5;
        // Row 0 is the top: v grows upwards.
        let y = (1.0 - (v - v.floor())) * h - 0.5;
        let (x0, y0) = (x.floor(), y.floor());
        let (fx, fy) = (x - x0, y - y0);
        let at = |xi: f64, yi: f64| {
            let xi = (xi as i64).rem_euclid(self.width as i64) as usize;
            let yi = (yi as i64).rem_euclid(self.height as i64) as usize;
            f64::from(self.pixels[yi * self.width + xi])
        };
        let a = at(x0, y0) + (at(x0 + 1.0, y0) - at(x0, y0)) * fx;
        let b = at(x0, y0 + 1.0) + (at(x0 + 1.0, y0 + 1.0) - at(x0, y0 + 1.0)) * fx;
        a + (b - a) * fy
    }

    /// The steepest slope of [`GrayImage::sample`] per image width.
    fn slope(&self) -> f64 {
        self.step * self.width.max(self.height) as f64 * std::f64::consts::SQRT_2
    }
}

/// The chosen faces of a solid and how the texture fades at their
/// borders.
#[derive(Clone, Debug)]
pub struct Region {
    pub solid: Arc<SolidDistance>,
    /// The faces textured (by index).
    pub chosen: Vec<bool>,
    /// The width over which the texture fades in from a chosen face's
    /// border, mm.
    pub falloff: f64,
}

/// What a texture is made of; see [`Texture`].
#[derive(Clone, Debug)]
pub struct TextureSpec {
    pub pattern: Pattern,
    pub mapping: Mapping,
    /// The cell along `u` (and `v`), mm. For an image: its width.
    pub cell: f64,
    /// The depth of the pattern, mm (> 0).
    pub depth: f64,
    /// The pattern's feature size as a part of the cell, in `(0, 1]`: a
    /// dimple's or bump's diameter, a groove's or rib's width, a Voronoi
    /// wall's width.
    pub size: f64,
    /// The seed of the Voronoi points.
    pub seed: u64,
    pub image: Option<Arc<GrayImage>>,
    pub stand: Stand,
}

/// How a pattern stands on its faces.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Stand {
    /// Turned about the normal, radians. Round a cylinder the nearest angle
    /// at which the pattern closes. A Voronoi pattern has no direction.
    pub turn: f64,
    /// An image is there once, its middle at `at`.
    pub once: bool,
    /// Where an image that is there once has its middle: mm along `u` and `v`
    /// from the origin of the mapping.
    pub at: DVec2,
    /// Of an image black stands out and white stays.
    pub inverted: bool,
}

/// How far a surface texture moves the surface at a point (positive cuts
/// in), as a field leaf.
#[derive(Debug)]
pub struct Texture {
    name: String,
    spec: TextureSpec,
    region: Option<Region>,
    /// The faces not chosen (the weight's other distance).
    rest: Vec<bool>,
    /// The cells round a cylinder (0: planar).
    around: f64,
    /// The cell along `v`, mm.
    cell_v: f64,
    /// The pattern's steepest slope per cell.
    slope: f64,
    /// The turn as it is made: a cosine and a sine, times the stretch that
    /// lets the pattern close round a cylinder.
    turned: DVec2,
}

impl Texture {
    /// A texture over the whole space (`region` `None`) or over chosen
    /// faces of a solid.
    pub fn new(name: impl Into<String>, spec: TextureSpec, region: Option<Region>) -> Texture {
        let cell = spec.cell.max(1e-6);
        let around = match spec.mapping {
            Mapping::Cylindrical { radius, .. } => (TAU * radius.abs() / cell).round().max(1.0),
            Mapping::Planar { .. } => 0.0,
        };
        let cell_v = match (spec.pattern, &spec.image) {
            (Pattern::Image, Some(img)) => cell * img.height as f64 / img.width as f64,
            _ => cell,
        };
        let size = spec.size.clamp(0.05, 1.0);
        let slope = match spec.pattern {
            Pattern::KnurlStraight => 2.0,
            Pattern::KnurlDiamond => 2.0 * std::f64::consts::SQRT_2,
            Pattern::Dimples | Pattern::Bumps | Pattern::Grooves | Pattern::Ribs => PI / size,
            Pattern::Voronoi => 1.0 / (0.25 * (1.0 - size).max(0.05)),
            Pattern::Image => spec.image.as_ref().map_or(0.0, |i| i.slope()),
        };
        let once = spec.stand.once && spec.pattern == Pattern::Image;
        let turned = match spec.pattern {
            Pattern::Voronoi => DVec2::X,
            _ if around > 0.0 && !once => {
                closing(spec.stand.turn, around * cell, spec.pattern, cell, cell_v)
            }
            _ => DVec2::new(
                crate::det::cos(spec.stand.turn),
                crate::det::sin(spec.stand.turn),
            ),
        };
        let rest = region
            .as_ref()
            .map_or_else(Vec::new, |r| r.chosen.iter().map(|c| !c).collect());
        Texture {
            name: name.into(),
            spec: TextureSpec { size, ..spec },
            region,
            rest,
            around,
            cell_v,
            slope: slope * turned.length(),
            turned,
        }
    }

    pub fn spec(&self) -> &TextureSpec {
        &self.spec
    }

    /// The texture coordinates of `p`, in cells, and how many mm one unit
    /// of `u` spans there (`None` near a cylinder's axis, where the angle
    /// is not continuous).
    fn uv(&self, p: DVec3) -> (DVec2, Option<f64>) {
        match self.spec.mapping {
            Mapping::Planar { origin, normal } => {
                let (e1, e2) = frame(normal);
                let q = p - origin;
                (
                    DVec2::new(q.dot(e1) / self.spec.cell, q.dot(e2) / self.cell_v),
                    Some(self.spec.cell),
                )
            }
            Mapping::Cylindrical { origin, axis, .. } => {
                let (e1, e2) = frame(axis);
                let q = p - origin;
                let (x, y) = (q.dot(e1), q.dot(e2));
                let rho = (x * x + y * y).sqrt();
                let u = atan2(y, x) / TAU * self.around;
                let span = rho * TAU / self.around;
                (
                    DVec2::new(u, q.dot(axis) / self.cell_v),
                    (rho > 1e-9).then_some(span),
                )
            }
        }
    }

    /// The place of the pattern read at `uv` (cells); none beside an image
    /// that is there once.
    fn stood(&self, uv: DVec2) -> Option<DVec2> {
        let stand = &self.spec.stand;
        if self.turned == DVec2::X && !stand.once {
            return Some(uv);
        }
        let size = DVec2::new(self.spec.cell, self.cell_v);
        let mut at = uv * size;
        let once = stand.once && self.spec.pattern == Pattern::Image;
        if once {
            at -= stand.at;
            if self.around > 0.0 {
                // The nearer way round.
                let turn = self.around * self.spec.cell;
                at.x -= turn * (at.x / turn + 0.5).floor();
            }
        }
        let (c, s) = (self.turned.x, self.turned.y);
        let at = DVec2::new(c * at.x + s * at.y, c * at.y - s * at.x) / size;
        if !once {
            return Some(at);
        }
        let at = at + DVec2::splat(0.5);
        let inside = at.cmpge(DVec2::ZERO).all() && at.cmplt(DVec2::ONE).all();
        inside.then_some(at)
    }

    /// The pattern's height at `(u, v)` (cells), in `[0, 1]`.
    pub fn height(&self, uv: DVec2) -> f64 {
        let Some(DVec2 { x: s, y: t }) = self.stood(uv) else {
            return 0.0;
        };
        let size = self.spec.size;
        let bump = |d: f64, r: f64| {
            if d >= r {
                0.0
            } else {
                0.5 * (1.0 + crate::det::cos(PI * d / r))
            }
        };
        match self.spec.pattern {
            Pattern::KnurlStraight => 1.0 - 2.0 * dn(s),
            Pattern::KnurlDiamond => (1.0 - 2.0 * dn(s + t)).max(1.0 - 2.0 * dn(s - t)),
            Pattern::Dimples | Pattern::Bumps => {
                const R3: f64 = 1.732_050_807_568_877_2;
                let a = (dn(s).powi(2) + (R3 * dn(t / R3)).powi(2)).sqrt();
                let b = (dn(s - 0.5).powi(2) + (R3 * dn((t - 0.5 * R3) / R3)).powi(2)).sqrt();
                bump(a.min(b), 0.5 * size)
            }
            Pattern::Grooves | Pattern::Ribs => bump(dn(s), 0.5 * size),
            Pattern::Voronoi => {
                let wrap = (self.around > 0.0).then_some(self.around as i64);
                let e = voronoi_wall(DVec3::new(s, t, 0.0), self.spec.seed, 2, wrap);
                // The wall is `size` of the cell wide; the cell's floor is
                // reached over a quarter of what is left.
                let half = 0.5 * size * 0.5;
                let ramp = 0.25 * (1.0 - size).max(0.05);
                ((e - half) / ramp).clamp(0.0, 1.0)
            }
            Pattern::Image => {
                let gray = self.spec.image.as_ref().map_or(0.0, |i| i.sample(s, t));
                if self.spec.stand.inverted {
                    1.0 - gray
                } else {
                    gray
                }
            }
        }
    }

    /// The weight of the chosen faces at `p`: 1 on them away from their
    /// borders, falling (smoothly) to 0 at the borders and where another
    /// face is nearer.
    fn weight(&self, p: DVec3) -> f64 {
        self.weight_near(p, 0.0).0
    }

    /// The weight at `p`, and whether it is the same everywhere within
    /// `around / 2` of `p`: 1 (or 0) with a margin the distances do not
    /// use up.
    fn weight_near(&self, p: DVec3, around: f64) -> (f64, bool) {
        let Some(r) = &self.region else {
            return (1.0, true);
        };
        let nearest = r.solid.nearest(p);
        let is = |marked: &[bool]| r.solid.on_marked(&nearest, marked);
        let d = nearest.distance;
        if !is(&r.chosen) || is(&self.rest) {
            // Another face is as near: 0 here; around too when the chosen
            // ones are farther by the margin.
            let far = around > 0.0
                && r.solid
                    .nearest_on_faces_within(p, &r.chosen, d + 2.0 * around)
                    .is_none();
            return (0.0, far);
        }
        // Farther than the fade (and the margin), how far does not matter.
        let falloff = r.falloff.max(1e-6);
        let rest = r
            .solid
            .nearest_on_faces_within(p, &self.rest, d + falloff + 2.0 * around);
        let Some(rest) = rest else {
            return (1.0, true);
        };
        let x = ((rest.distance - d) / falloff).clamp(0.0, 1.0);
        (x * x * (3.0 - 2.0 * x), false)
    }

    /// The sign: positive cuts in.
    fn signed_depth(&self) -> f64 {
        if self.spec.pattern.raised() {
            -self.spec.depth
        } else {
            self.spec.depth
        }
    }

    /// The largest slope of the value, per mm, where a unit of `u` spans
    /// at least `span` mm.
    fn lipschitz(&self, span: f64) -> f64 {
        let along = self.slope / span.min(self.cell_v).max(1e-9);
        let fade = self
            .region
            .as_ref()
            .map_or(0.0, |r| 3.0 / r.falloff.max(1e-6));
        self.spec.depth * (along + fade)
    }
}

impl DistanceLeaf for Texture {
    fn name(&self) -> &str {
        &self.name
    }

    fn kind(&self) -> DistanceKind {
        DistanceKind::Field
    }

    fn eval(&self, p: DVec3) -> f64 {
        let (uv, _) = self.uv(p);
        let h = self.height(uv);
        if h == 0.0 {
            return 0.0;
        }
        let w = self.weight(p);
        if w == 0.0 {
            return 0.0;
        }
        self.signed_depth() * h * w
    }

    fn gradient(&self, p: DVec3) -> DVec3 {
        self.eval_gradient(p).1
    }

    /// The central differences of the value; where the weight does not
    /// change around `p` (most points: it does in the fade only) they need
    /// no distances of their own.
    fn eval_gradient(&self, p: DVec3) -> (f64, DVec3) {
        let height = |q: DVec3| self.height(self.uv(q).0);
        let (w, steady) = self.weight_near(p, 2.0 * difference_step(p));
        let depth = |h: f64, w: f64| {
            if h == 0.0 || w == 0.0 {
                0.0
            } else {
                self.signed_depth() * h * w
            }
        };
        let v = depth(height(p), w);
        if !steady {
            return (v, central_difference(p, |q| self.eval(q)));
        }
        if w == 0.0 {
            return (v, DVec3::ZERO);
        }
        (v, central_difference(p, |q| depth(height(q), w)))
    }

    fn interval(&self, lo: DVec3, hi: DVec3) -> Interval {
        let d = self.signed_depth();
        let all = Interval::new(d.min(0.0), d.max(0.0));
        // A picture that is there once ends in a step.
        if self.spec.stand.once && self.spec.pattern == Pattern::Image {
            return all;
        }
        let c = (lo + hi) * 0.5;
        let r = (hi - lo).length() * 0.5;
        // The smallest span of a unit of `u` in the box.
        let span = match self.spec.mapping {
            Mapping::Planar { .. } => Some(self.spec.cell),
            Mapping::Cylindrical { origin, axis, .. } => {
                let q = c - origin;
                let rho = (q - axis * q.dot(axis)).length() - r;
                (rho > 0.0).then(|| rho * TAU / self.around)
            }
        };
        let Some(span) = span else { return all };
        let reach = self.lipschitz(span) * r * (1.0 + 1e-9) + 1e-12;
        // The whole range, whatever the value at the centre.
        if reach >= all.width() {
            return all;
        }
        let v = self.eval(c);
        Interval::new((v - reach).max(all.lo), (v + reach).min(all.hi))
    }
}

/// The turn nearest to `angle` with which a pattern closes round a cylinder of
/// `round` mm: the way round leads from one place of the pattern to the like
/// one, a whole number of cells along `u` and along `v`.
fn closing(angle: f64, round: f64, pattern: Pattern, cell: f64, cell_v: f64) -> DVec2 {
    let along_v = match pattern {
        // The rows of round marks repeat every root of three.
        Pattern::Dimples | Pattern::Bumps => cell * 3f64.sqrt(),
        _ => cell_v,
    };
    let (c, s) = (crate::det::cos(angle), crate::det::sin(angle));
    let to = DVec2::new(
        (round * c / cell).round() * cell,
        (round * s / along_v).round() * along_v,
    );
    // A turn of nothing is no way round.
    if to == DVec2::ZERO {
        return DVec2::X;
    }
    to / round
}

/// The walls between the Voronoi cells of seeded points, `wall` thick
/// (negative inside a wall): a fill like a TPMS sheet. The points are one
/// per cube of `cell`, placed by `seed`.
#[derive(Debug)]
pub struct VoronoiCells {
    name: String,
    pub cell: f64,
    pub wall: f64,
    pub seed: u64,
}

impl VoronoiCells {
    pub fn new(name: impl Into<String>, cell: f64, wall: f64, seed: u64) -> VoronoiCells {
        VoronoiCells {
            name: name.into(),
            cell: cell.max(1e-6),
            wall,
            seed,
        }
    }
}

impl DistanceLeaf for VoronoiCells {
    fn name(&self) -> &str {
        &self.name
    }

    fn kind(&self) -> DistanceKind {
        DistanceKind::Bound
    }

    fn eval(&self, p: DVec3) -> f64 {
        voronoi_wall(p / self.cell, self.seed, 3, None) * self.cell - 0.5 * self.wall
    }
}

#[cfg(test)]
#[path = "texture_tests.rs"]
mod tests;
