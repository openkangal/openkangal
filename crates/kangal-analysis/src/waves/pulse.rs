// SPDX-License-Identifier: AGPL-3.0-or-later
//! A pulse that goes straight at a wall of bodies which repeats sideways
//! (docs/design/waves-over-time.md): the solids become bricks for `kangal-pulse`, and one
//! run tells what comes back and gets through over a band.

use super::picture::{largest, WaveSkin};
use super::{Fill, Medium, Spread, WaveBody};
use crate::flow::{RoomError, Skins};
use crate::structure::BodyRange;
use crate::{AnalysisError, Stage, Watch};
use glam::DVec3;
use kangal_geom::brep::Solid;
use kangal_pulse::{
    divided, fitted, inside, through, Case, Grid, PulseError, Rest, Stretch, Stuff, Through, Wave,
};
use kangal_waves::{c64, wave_number, LIGHT, Z0};

/// Bricks of the empty room are smaller against the wave there by this: they are few.
const FINER: f64 = 3.0;
/// Pieces of a full circle, and triangles of a picture.
const SEGMENTS: usize = 64;
const TRIANGLES: usize = 20_000;
/// The run goes on for so many periods of the middle of the band at most.
const PERIODS: f64 = 500.0;
/// Bricks so much smaller than wanted are told.
const SLIVER: f64 = 0.3;
/// Wider bands ask for more late parts than are tried.
const WIDEST: f64 = 1e4;

/// What is wanted. The bodies repeat along the field and across it as in mirrors.
#[derive(Clone, Debug, PartialEq)]
pub struct PulseAsked {
    /// The wave goes up along this axis, its electric field stands along the other.
    pub axis: usize,
    pub field: usize,
    /// Between the bodies and their next neighbours along the field and across it, mm.
    pub apart: [f64; 2],
    /// Hz.
    pub from: f64,
    pub to: f64,
    pub points: usize,
    /// Hz, W/mm²: of the picture.
    pub shown: f64,
    pub density: f64,
    /// Bricks in the shortest wave.
    pub in_a_wave: usize,
}

/// At one frequency, over the wave that comes in; what goes on as a plane wave only.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PulsePoint {
    /// Hz.
    pub frequency: f64,
    pub back: c64,
    pub through: c64,
}

impl PulsePoint {
    /// The part of the power that neither comes back nor gets through.
    pub fn kept(&self) -> f64 {
        1.0 - self.back.norm_sqr() - self.through.norm_sqr()
    }
}

#[derive(Clone, Debug, Default)]
pub struct PulseResult {
    pub points: Vec<PulsePoint>,
    /// See [`Through::over_time`].
    pub over_time: Vec<[f64; 4]>,
    pub skin: WaveSkin,
    /// The largest electric field in a period on the skins, V/mm.
    pub electric: Vec<f64>,
    pub bricks: usize,
    /// mm: the smallest side of a brick, and what was wanted.
    pub smallest: f64,
    pub wanted: f64,
    /// The part of the skins that lies slanted to the bricks.
    pub slanted: f64,
    /// Hz: from here on a wave leaves the wall sideways too.
    pub sideways: f64,
    /// Hz: what still rings when the time ran out.
    pub rings: Option<f64>,
    pub notes: Vec<String>,
}

fn condition(text: impl Into<String>) -> AnalysisError {
    AnalysisError::Condition(text.into())
}

fn failed(e: PulseError) -> AnalysisError {
    match e {
        PulseError::Stopped => AnalysisError::Stopped,
        e => condition(e.to_string()),
    }
}

fn drawn(e: RoomError) -> AnalysisError {
    condition(e.to_string())
}

/// What a filling is for a run over time, and what was taken for granted.
fn stuff(
    name: &str,
    fill: &Fill,
    band: [f64; 2],
) -> Result<(Stuff, Option<String>), AnalysisError> {
    let Fill::Wave(m) = fill else {
        return Ok((Stuff::Metal, None));
    };
    let mut out = Wave {
        permittivity: m.permittivity,
        permeability: m.permeability,
        conductivity: m.resistivity.map_or(0.0, |r| 1.0 / r),
        rests: Vec::new(),
        along: m.along,
    };
    let middle = (band[0] * band[1]).sqrt();
    let mut note = None;
    let law = match m.spread {
        None if m.loss_tangent == 0.0 => return Ok((Stuff::Wave(out), None)),
        None => {
            note = Some(format!(
                "{name} has one loss tangent, which no material has over a band: it is taken to \
                 lose evenly, with its values at {:.4} GHz",
                middle * 1e-9
            ));
            Spread::Even { at: middle }
        }
        Some(Spread::Relaxing { end, at }) => {
            out.permittivity = end;
            out.rests = vec![Rest {
                share: m.permittivity - end,
                at,
            }];
            return Ok((Stuff::Wave(out), None));
        }
        Some(even) => even,
    };
    // Without its steady current, which the bricks have beside it.
    let alone = Medium {
        spread: Some(law),
        resistivity: None,
        along: [1.0; 3],
        ..*m
    };
    let at = |f: f64| {
        let e = alone.permittivity_at(wave_number(f));
        [e.re, e.im]
    };
    let Some((end, rests)) = fitted(band, at) else {
        return Err(condition(format!(
            "{name}: its loss over this band cannot be made of parts that follow the field late: \
             take a narrower band"
        )));
    };
    (out.permittivity, out.rests) = (end, rests);
    Ok((Stuff::Wave(out), note))
}

/// The size of the bricks for a wave of this frequency in the densest of the bodies, mm.
fn size(bodies: &[WaveBody], highest: f64, in_a_wave: usize) -> f64 {
    let k = wave_number(highest);
    let of = |b: &WaveBody| match &b.fill {
        Fill::Metal(_) => 1.0,
        Fill::Wave(m) => {
            let all = m
                .permittivities_at(k)
                .map(|e| (e.norm() * m.permeability).sqrt());
            kangal_field::largest(all)
        }
    };
    let index = kangal_field::largest(bodies.iter().map(of));
    LIGHT / highest / kangal_field::larger(1.0, index) / in_a_wave as f64
}

struct Laid {
    grid: Grid,
    on: Stretch,
    skins: Skins,
    slanted: f64,
    smallest: f64,
    /// The sides of the piece that repeats, mm, along the field and across it.
    wide: [f64; 2],
}

fn laid(
    bodies: &[WaveBody],
    asked: &PulseAsked,
    band: [f64; 2],
    size: f64,
) -> Result<Laid, AnalysisError> {
    let solids: Vec<&Solid> = bodies.iter().map(|b| b.solid).collect();
    let skins = Skins::new(&solids, SEGMENTS, 2.0 * size, TRIANGLES).map_err(drawn)?;
    let corners = |t: &[u32; 3]| t.map(|n| skins.nodes[n as usize]);
    // Bricks end at the ends of each body and at its flat sides.
    let mut planes: [Vec<f64>; 3] = Default::default();
    for [nodes, _] in &skins.of_bodies {
        let own = &skins.nodes[nodes[0]..nodes[1]];
        let low = own.iter().copied().fold(DVec3::INFINITY, DVec3::min);
        let high = own.iter().copied().fold(DVec3::NEG_INFINITY, DVec3::max);
        for a in 0..3 {
            planes[a].extend([low[a], high[a]]);
        }
    }
    let (mut whole, mut slanted) = (0.0, 0.0);
    for t in &skins.triangles {
        let [a, b, c] = corners(t);
        let normal = 0.5 * (b - a).cross(c - a);
        let area = normal.length();
        whole += area;
        let most = normal.abs().max_position();
        if normal[most] == 0.0 || normal[most].abs() < (1.0 - 1e-9) * area {
            slanted += area;
        } else {
            planes[most].push(a[most]);
        }
    }
    let other = 3 - asked.axis - asked.field;
    let mut wide = [0.0; 2];
    for (k, a) in [asked.field, other].into_iter().enumerate() {
        let low = planes[a].iter().copied().fold(f64::INFINITY, f64::min);
        let high = planes[a].iter().copied().fold(f64::NEG_INFINITY, f64::max);
        let aside = 0.5 * asked.apart[k];
        planes[a].extend([low - aside, high + aside]);
        wide[k] = high - low + asked.apart[k];
    }
    let mut lines = planes.map(|p| divided(&p, size));
    if lines.iter().any(|l| l.len() < 2) {
        return Err(condition("the bodies have no size against the wave"));
    }
    let of_room = LIGHT / band[1] / (FINER * asked.in_a_wave as f64);
    let on = Stretch::around(&lines[asked.axis], LIGHT / band[0] / 4.0, of_room);
    lines[asked.axis] = on.lines.clone();
    let steps = lines.iter().flat_map(|l| l.windows(2)).map(|w| w[1] - w[0]);
    let smallest = steps.fold(f64::INFINITY, f64::min);
    let mut grid = Grid {
        lines,
        of: Vec::new(),
    };
    grid.of = vec![0; grid.bricks().iter().product()];
    for (i, [_, own]) in skins.of_bodies.iter().enumerate() {
        let skin: Vec<_> = skins.triangles[own[0]..own[1]]
            .iter()
            .map(|t| corners(t).map(|p| p.to_array()))
            .collect();
        let is_in = inside(&grid.lines, &skin, asked.axis)
            .map_err(|e| condition(format!("{}: {e}", bodies[i].name)))?;
        // The empty room is the first material.
        for (of, _) in grid.of.iter_mut().zip(is_in).filter(|(_, is_in)| *is_in) {
            *of = i as u16 + 1;
        }
    }
    Ok(Laid {
        grid,
        on,
        skins,
        slanted: if whole > 0.0 { slanted / whole } else { 0.0 },
        smallest,
        wide,
    })
}

/// Where the field is read for each node of the skins: half a brick inside of what a wave
/// goes through, before metal.
fn near(bodies: &[WaveBody], skins: &Skins, size: f64) -> Vec<[f64; 3]> {
    let mut out: Vec<[f64; 3]> = skins.nodes.iter().map(|p| p.to_array()).collect();
    for (body, [_, own]) in bodies.iter().zip(&skins.of_bodies) {
        let triangles = &skins.triangles[own[0]..own[1]];
        let corners = |t: &[u32; 3]| t.map(|n| skins.nodes[n as usize]);
        let volume: f64 = triangles
            .iter()
            .map(|t| {
                let [a, b, c] = corners(t);
                a.dot(b.cross(c))
            })
            .sum();
        let out_of = if volume < 0.0 { -1.0 } else { 1.0 };
        let way = match body.fill {
            Fill::Metal(_) => 0.5 * size * out_of,
            Fill::Wave(_) => -0.5 * size * out_of,
        };
        for t in triangles {
            let [a, b, c] = corners(t);
            let aside = way * (b - a).cross(c - a).normalize_or_zero();
            for n in t {
                out[*n as usize] = (skins.nodes[*n as usize] + aside).to_array();
            }
        }
    }
    out
}

impl PulseAsked {
    fn check(&self) -> Result<(), AnalysisError> {
        let good = |v: f64| v > 0.0 && v.is_finite();
        if !(good(self.from) && good(self.to) && good(self.shown)) {
            return Err(AnalysisError::BadInput("the range of frequencies"));
        }
        if self.to <= self.from || self.points < 2 {
            return Err(condition(
                "a pulse tells a band: the highest frequency has to be above the lowest",
            ));
        }
        if self.to > WIDEST * self.from {
            return Err(condition(
                "the band is too wide for one pulse: take a higher lowest frequency",
            ));
        }
        if self.shown < self.from || self.shown > self.to {
            return Err(condition(
                "the frequency of the picture lies outside of the band the pulse tells",
            ));
        }
        if self.axis > 2 || self.field > 2 || self.axis == self.field {
            return Err(condition(
                "the electric field stands across the way of the wave: take another axis for it",
            ));
        }
        let apart = self.apart.iter().all(|a| *a >= 0.0 && a.is_finite());
        match apart && good(self.density) && self.in_a_wave > 0 {
            true => Ok(()),
            false => Err(AnalysisError::BadInput("the wall and its wave")),
        }
    }
}

/// What the wall of `bodies` in empty space does to a pulse.
pub fn compute_pulse(
    bodies: &[WaveBody],
    asked: &PulseAsked,
    watch: &mut Watch,
) -> Result<PulseResult, AnalysisError> {
    asked.check()?;
    if bodies.is_empty() {
        return Err(AnalysisError::BadInput("no body"));
    }
    if !(watch.stage)(Stage::Mesh) {
        return Err(AnalysisError::Stopped);
    }
    let band = [asked.from, asked.to];
    let mut notes = Vec::new();
    let mut stuffs = vec![Stuff::Wave(Wave::EMPTY)];
    for b in bodies {
        let (own, note) = stuff(&b.name, &b.fill, band)?;
        stuffs.push(own);
        notes.extend(note);
    }
    let wanted = size(bodies, asked.to, asked.in_a_wave);
    let made = laid(bodies, asked, band, wanted)?;
    let step = (asked.to - asked.from) / (asked.points - 1) as f64;
    let at: Vec<f64> = (0..asked.points)
        .map(|i| asked.from + step * i as f64)
        .collect();
    let near = near(bodies, &made.skins, made.smallest);
    if !(watch.stage)(Stage::Solve) {
        return Err(AnalysisError::Stopped);
    }
    let case = Case {
        grid: &made.grid,
        stuffs: &stuffs,
        axis: asked.axis,
        field: asked.field,
        on: &made.on,
        band,
        at: &at,
        shown: asked.shown,
        near: &near,
        longest: PERIODS / (0.5 * (band[0] + band[1])),
    };
    let found: Through = through(&case, &mut |_| (watch.stopped)()).map_err(failed)?;
    if stuffs.contains(&Stuff::Metal) {
        notes.push("metal loses nothing in a run over time".into());
    }
    if made.smallest < SLIVER * wanted {
        notes.push(format!(
            "sides of the bodies lie so near to each other that bricks of {:.3} mm stand between \
             them, where {wanted:.3} mm would do for the wave: they make every step short",
            made.smallest
        ));
    }
    let number = |[re, im]: [f64; 2]| c64::new(re, im);
    let strength = (2.0 * Z0 * asked.density).sqrt();
    let electric = found
        .near
        .iter()
        .map(|v| strength * largest(&v.map(number)));
    let points = found.points.iter().map(|p| PulsePoint {
        frequency: p.frequency,
        back: number(p.back),
        through: number(p.through),
    });
    let ranges = made.skins.of_bodies.iter().map(|[nodes, skin]| BodyRange {
        nodes: nodes[0]..nodes[1],
        skin: skin[0]..skin[1],
    });
    Ok(PulseResult {
        points: points.collect(),
        electric: electric.collect(),
        bricks: made.grid.of.len(),
        smallest: made.smallest,
        wanted,
        slanted: made.slanted,
        sideways: LIGHT / (2.0 * kangal_field::larger(made.wide[0], made.wide[1])),
        rings: found.rings,
        notes,
        over_time: found.over_time,
        skin: WaveSkin {
            bodies: ranges.collect(),
            nodes: made.skins.nodes,
            triangles: made.skins.triangles,
            faces: made.skins.faces,
        },
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::MeshSpec;
    use kangal_geom::geom::Frame;
    use kangal_geom::primitive::make_box;
    use kangal_waves::Metal;

    const ASKED: PulseAsked = PulseAsked {
        axis: 0,
        field: 1,
        apart: [0.0; 2],
        from: 3e9,
        to: 9e9,
        points: 3,
        shown: 6e9,
        density: 1e-5,
        in_a_wave: 40,
    };

    fn body(solid: &Solid, fill: Fill) -> WaveBody<'_> {
        WaveBody {
            name: "Plate".into(),
            solid,
            mesh: MeshSpec::of_size(5.0),
            fill,
            density: None,
        }
    }

    fn computed(bodies: &[WaveBody], asked: &PulseAsked) -> Result<PulseResult, AnalysisError> {
        compute_pulse(
            bodies,
            asked,
            &mut Watch {
                stage: &mut |_| true,
                stopped: || false,
            },
        )
    }

    /// The exact answers of a plate of 10 mm with a permittivity of 4.
    #[test]
    fn a_drawn_plate_is_that_of_the_formula() {
        let solid = make_box(&Frame::WORLD, 10.0, 2.0, 2.0).unwrap();
        let plate = body(&solid, Fill::Wave(Medium::insulator(4.0, 0.0)));
        let r = computed(&[plate], &ASKED).unwrap();
        let wanted = [
            [-0.56224, -0.14571, 0.20422, -0.78800],
            [-0.27011, 0.29851, -0.67876, -0.61418],
            [-0.27283, -0.29877, -0.67530, 0.61666],
        ];
        for (p, w) in r.points.iter().zip(wanted) {
            assert!((p.back - c64::new(w[0], w[1])).norm() < 6e-3, "{p:?}");
            assert!((p.through - c64::new(w[2], w[3])).norm() < 6e-3, "{p:?}");
            assert!(p.kept().abs() < 5e-3);
        }
        assert!(r.slanted == 0.0 && r.rings.is_none() && r.notes.is_empty());
        assert_eq!(r.electric.len(), r.skin.nodes.len());
        // On its back stands what gets through, in front the wave with what comes back.
        let strength = (2.0 * Z0 * ASKED.density).sqrt();
        let of = |x: f64| {
            let on = r.skin.nodes.iter().zip(&r.electric);
            let own: Vec<f64> = on.filter(|(p, _)| p.x == x).map(|(_, e)| *e).collect();
            own.iter().sum::<f64>() / own.len() as f64 / strength
        };
        let front = (c64::new(1.0, 0.0) + r.points[1].back).norm();
        assert!((of(0.0) - front).abs() < 0.05, "{} {front}", of(0.0));
        let back = r.points[1].through.norm();
        assert!((of(10.0) - back).abs() < 0.05, "{} {back}", of(10.0));
    }

    #[test]
    fn metal_that_fills_the_wall_sends_all_back() {
        let solid = make_box(&Frame::WORLD, 2.0, 5.0, 5.0).unwrap();
        let own = body(&solid, Fill::Metal(Metal::Perfect));
        // The phase on bricks is wrong by about (2π / 40)² / 24 = 1e-3 with 40 in
        // a wave, and by a quarter of that with 80.
        let fine = PulseAsked {
            in_a_wave: 80,
            ..ASKED
        };
        let r = computed(std::slice::from_ref(&own), &fine).unwrap();
        for p in &r.points {
            assert!((p.back + c64::new(1.0, 0.0)).norm() < 1e-3, "{p:?}");
            assert!(p.through.norm() < 1e-6);
        }
        assert!(r.notes[0].contains("metal"));
        // With gaps beside it something gets through, and nothing is lost.
        let open = PulseAsked {
            apart: [2.0, 2.0],
            ..ASKED
        };
        let r = computed(&[own], &open).unwrap();
        for p in &r.points {
            assert!(p.through.norm() > 1e-3 && p.kept().abs() < 5e-3, "{p:?}");
        }
        assert!((r.sideways - LIGHT / 14.0).abs() < 1.0);
    }

    #[test]
    fn a_loss_becomes_late_parts() {
        let fill = Fill::Wave(Medium::insulator(4.3, 0.02));
        let (own, note) = stuff("Board", &fill, [1e9, 10e9]).unwrap();
        let Stuff::Wave(own) = own else {
            panic!("no metal");
        };
        assert!(own.rests.len() == 3 && note.unwrap().contains("Board"));
        // In the middle of the band the values typed.
        let f = 10f64.powf(9.5);
        let (mut re, mut im) = (own.permittivity, 0.0);
        for r in &own.rests {
            let x = f / r.at;
            re += r.share / (1.0 + x * x);
            im -= r.share * x / (1.0 + x * x);
        }
        assert!(
            (re - 4.3).abs() < 5e-3 && (im + 0.086).abs() < 2e-3,
            "{re} {im}"
        );
    }

    #[test]
    fn what_a_pulse_cannot_tell_is_refused() {
        let solid = make_box(&Frame::WORLD, 10.0, 2.0, 2.0).unwrap();
        let plate = [body(&solid, Fill::Wave(Medium::insulator(4.0, 0.0)))];
        for bad in [
            PulseAsked { field: 0, ..ASKED },
            PulseAsked { to: 3e9, ..ASKED },
            PulseAsked {
                shown: 1e9,
                ..ASKED
            },
        ] {
            assert!(computed(&plate, &bad).is_err());
        }
    }
}
