// SPDX-License-Identifier: AGPL-3.0-or-later
//! One blade as a net of B-spline faces: its skin in pieces along the round
//! and in bands from the hub outwards (hub fillet, blade, ring fillet).
//!
//! Every face interpolates points of the exact shape on a grid; faces share
//! the points of their common edge and so the edge itself. The grid is
//! refined until the edges that lie on a wall or on the rim are within
//! [`ON_SURFACE`] of it between the points as well.

use super::{Band, WheelError};
use crate::blade::skin::Piece;
use crate::blade::wall::Contact;
use crate::blade::{Meridian, Skin, Station, Tail, Wall};
use glam::{DVec2, DVec3};
use kangal_kernel::bspline::{BsplineCurve, BsplineSurface};
use kangal_kernel::parallel;
use std::f64::consts::TAU;
use std::sync::Arc;

/// Largest distance of an edge from the surface it lies on, mm.
const ON_SURFACE: f64 = 4e-7;
/// Degrees along the round and across it.
const DEGREE: [usize; 2] = [7, 5];
/// Intervals along a piece: at first, and at most.
const ALONG: [usize; 2] = [16, 120];
/// Intervals tried across every band.
const ACROSS: [usize; 4] = [6, 8, 12, 18];

/// The faces of one blade. `faces[piece][band]` has its first parameter
/// along the round and its second from the hub outwards.
#[derive(Clone, Debug)]
pub struct Patches {
    pub pieces: Vec<Piece>,
    pub bands: Vec<Band>,
    pub faces: Vec<Vec<Arc<BsplineSurface>>>,
    /// The round is closed; an open one starts and ends on the rim.
    pub closed: bool,
    /// Range of the walls' line parameters the feet take: hub, outer.
    pub feet: [[f64; 2]; 2],
    /// The lines of both walls.
    pub lines: [Meridian; 2],
}

/// Where one station meets both walls.
#[derive(Clone, Copy)]
struct Column {
    at: Station,
    hub: Contact,
    outer: Contact,
}

/// The surroundings a blade is fitted into.
pub struct Fit<'a> {
    pub skin: &'a Skin,
    pub hub: &'a Wall,
    pub outer: &'a Wall,
    pub rim: Option<f64>,
}

impl Fit<'_> {
    /// Where a station meets both walls, searched from a neighbour.
    fn column(&self, at: Station, near: Option<Column>) -> Result<Column, WheelError> {
        let hub = self.hub_contact(at, near)?;
        let outer = self.outer_contact(at, near)?;
        if outer.s - hub.s < 0.02 {
            return Err(WheelError::Fillet);
        }
        Ok(Column { at, hub, outer })
    }

    /// The column for the points of one band: a fillet needs its own wall
    /// only, and takes the other one's place from the neighbour.
    fn column_for(&self, band: Band, at: Station, near: Column) -> Result<Column, WheelError> {
        match band {
            Band::HubFillet => {
                let hub = self.hub_contact(at, Some(near))?;
                Ok(Column { at, hub, ..near })
            }
            Band::RingFillet => {
                let outer = self.outer_contact(at, Some(near))?;
                Ok(Column { at, outer, ..near })
            }
            Band::Blade => self.column(at, Some(near)),
        }
    }

    /// The parameter of a wall's line next to the skin at the span `s`.
    fn beside(&self, wall: &Wall, at: Station, s: f64) -> f64 {
        let p = self.skin.point(at, s);
        wall.line.closest(DVec2::new(p.truncate().length(), p.z))
    }

    fn hub_contact(&self, at: Station, near: Option<Column>) -> Result<Contact, WheelError> {
        let (s, t) = near.map_or_else(
            || (0.05, self.beside(self.hub, at, 0.0)),
            |c| (c.hub.s, c.hub.t),
        );
        self.hub
            .contact(self.skin, at, s, t)
            .ok_or(WheelError::Fillet)
    }

    fn outer_contact(&self, at: Station, near: Option<Column>) -> Result<Contact, WheelError> {
        let (s, t) = near.map_or_else(
            || (0.95, self.beside(self.outer, at, 1.0)),
            |c| (c.outer.s, c.outer.t),
        );
        let miss = if self.outer.fillet > 0.0 {
            WheelError::Fillet
        } else {
            WheelError::Tip
        };
        self.outer.contact(self.skin, at, s, t).ok_or(miss)
    }

    /// The point at `v` of a band.
    fn point(&self, c: &Column, band: Band, v: f64) -> DVec3 {
        match band {
            Band::HubFillet => c.hub.arc(v),
            Band::RingFillet => c.outer.arc(1.0 - v),
            Band::Blade if v <= 0.0 => c.hub.on_blade,
            Band::Blade if v >= 1.0 => c.outer.on_blade,
            Band::Blade => self.skin.point(c.at, c.hub.s + (c.outer.s - c.hub.s) * v),
        }
    }

    /// How far along a side the row at `v` of a band reaches the rim.
    fn way_to_rim(
        &self,
        sign: f64,
        band: Band,
        v: f64,
        rim: f64,
    ) -> Result<(f64, Column), WheelError> {
        let side = |way: f64| Station::Side { sign, way };
        let mut c = self.column(side(1.0), None)?;
        let radius = |c: &Column| self.point(c, band, v).truncate().length() - rim;
        let (mut w0, mut w1) = (1.0, 0.995);
        let mut g0 = radius(&c);
        for _ in 0..30 {
            c = self.column_for(band, side(w1), c)?;
            let g1 = radius(&c);
            let step = g1 * (w1 - w0) / (g1 - g0);
            if g1.abs() < 1e-9 || !step.is_finite() {
                break;
            }
            (w0, g0) = (w1, g1);
            w1 -= step.clamp(-0.1, 0.1);
            if step.abs() < 1e-13 {
                break;
            }
        }
        if (radius(&c)).abs() > 1e-8 || !(0.5..=1.5).contains(&w1) {
            return Err(WheelError::BadValue("rim"));
        }
        Ok((w1, c))
    }

    /// The grids of all bands over a piece, `[band][along][across]`.
    fn grids(&self, piece: Piece, bands: &[Band], size: Size) -> Result<Vec<Grid>, WheelError> {
        if let (Piece::Side(sign), Some(rim)) = (piece, self.rim) {
            return bands
                .iter()
                .map(|&b| self.grid_to_rim(sign, b, rim, size))
                .collect();
        }
        let mut columns = Vec::with_capacity(size.along + 1);
        let mut near = None;
        for i in 0..=size.along {
            let c = self.column(piece.station(size.u(i)), near)?;
            near = Some(c);
            columns.push(c);
        }
        let grid = |&band: &Band| -> Grid {
            let across = |c: &Column| {
                (0..=size.across)
                    .map(|j| self.point(c, band, size.v(j)))
                    .collect()
            };
            columns.iter().map(across).collect()
        };
        Ok(bands.iter().map(grid).collect())
    }

    /// The grid of a side that ends on the rim: every row has its own way
    /// there.
    fn grid_to_rim(&self, sign: f64, band: Band, rim: f64, size: Size) -> Result<Grid, WheelError> {
        let rows = parallel::map_if(true, size.across + 1, |j| {
            let v = size.v(j);
            let (end, mut near) = self.way_to_rim(sign, band, v, rim)?;
            let mut row = vec![self.point(&near, band, v)];
            for i in 1..=size.along {
                let way = end * (1.0 - size.u(i));
                near = self.column_for(band, Station::Side { sign, way }, near)?;
                row.push(self.point(&near, band, v));
            }
            if sign < 0.0 {
                row.reverse();
            }
            Ok(row)
        });
        let rows = rows.into_iter().collect::<Result<Vec<_>, WheelError>>()?;
        Ok((0..=size.along)
            .map(|i| rows.iter().map(|r| r[i]).collect())
            .collect())
    }

    /// The largest distance between the edges of a face that lie on a wall
    /// and that wall, half way between the points they were made from.
    fn off_walls(&self, s: &BsplineSurface, band: Band, size: Size) -> f64 {
        let off = |wall: &Wall, v: f64| {
            let mut t = None;
            (0..size.along)
                .map(|i| {
                    let p = s.eval(DVec2::new(0.5 * (size.u(i) + size.u(i + 1)), v));
                    let q = DVec2::new(p.truncate().length(), p.z);
                    let near = t.unwrap_or_else(|| wall.line.closest(q));
                    let at = wall.line.closest_from(q, near);
                    t = Some(at);
                    wall.line.point(at).distance(q)
                })
                // What is not a number is as far off as can be.
                .map(|d| if d.is_nan() { f64::INFINITY } else { d })
                .fold(0.0, f64::max)
        };
        let mut worst: f64 = 0.0;
        if band == Band::HubFillet || (band == Band::Blade && self.hub.fillet == 0.0) {
            worst = worst.max(off(self.hub, 0.0));
        }
        if band == Band::RingFillet || (band == Band::Blade && self.outer.fillet == 0.0) {
            worst = worst.max(off(self.outer, 1.0));
        }
        worst
    }

    /// The same for the edge of a face on the rim.
    fn off_rim(&self, s: &BsplineSurface, piece: Piece) -> f64 {
        const SAMPLES: u32 = 50;
        let (Piece::Side(sign), Some(rim)) = (piece, self.rim) else {
            return 0.0;
        };
        let u = if sign > 0.0 { 0.0 } else { 1.0 };
        (0..SAMPLES)
            .map(|j| {
                let v = (f64::from(j) + 0.5) / f64::from(SAMPLES);
                (s.eval(DVec2::new(u, v)).truncate().length() - rim).abs()
            })
            .fold(0.0, f64::max)
    }

    /// Lays the blade out.
    pub fn patches(&self) -> Result<Patches, WheelError> {
        if self.skin.noses() > 0.9 {
            return Err(WheelError::Noses);
        }
        let pieces = self.skin.pieces();
        let closed = self.skin.shape().tail != Tail::Cut;
        let mut bands = vec![Band::Blade];
        if self.hub.fillet > 0.0 {
            bands.insert(0, Band::HubFillet);
        }
        if self.outer.fillet > 0.0 {
            bands.push(Band::RingFillet);
        }
        let mut grids = Vec::new();
        for across in ACROSS {
            let made = pieces
                .iter()
                .map(|&p| self.piece_grids(p, &bands, across))
                .collect::<Result<Vec<_>, _>>()?;
            let good = made.iter().all(|m| m.1);
            grids = made.into_iter().map(|m| m.0).collect();
            if good {
                break;
            }
        }
        // Neighbouring pieces share the points of their common edge.
        let joints = if closed {
            pieces.len()
        } else {
            pieces.len() - 1
        };
        for k in 0..joints {
            let next = (k + 1) % pieces.len();
            for b in 0..bands.len() {
                let end = grids[k][b][grids[k][b].len() - 1].clone();
                grids[next][b][0] = end;
            }
        }
        let feet = [(self.hub, 0), (self.outer, bands.len() - 1)].map(|(wall, b)| {
            foot_range(
                wall,
                grids.iter().map(|g| &g[b]),
                if b == 0 { 0 } else { usize::MAX },
            )
        });
        let faces = grids
            .iter()
            .map(|g| {
                g.iter()
                    .map(|g| through_grid(g))
                    .collect::<Result<Vec<_>, _>>()
            })
            .collect::<Result<Vec<_>, _>>()?;
        Ok(Patches {
            pieces,
            bands,
            faces,
            closed,
            feet,
            lines: [self.hub.line.clone(), self.outer.line.clone()],
        })
    }

    /// The grids of all bands of a piece, fine enough along it; and whether
    /// they are fine enough across it.
    fn piece_grids(
        &self,
        piece: Piece,
        bands: &[Band],
        across: usize,
    ) -> Result<(Vec<Grid>, bool), WheelError> {
        let [mut along, most] = ALONG;
        loop {
            let size = Size { along, across };
            let grids = self.grids(piece, bands, size)?;
            let mut off: f64 = 0.0;
            let mut good = true;
            for (g, &b) in grids.iter().zip(bands) {
                let s = through_grid(g)?;
                off = off.max(self.off_walls(&s, b, size));
                good &= self.off_rim(&s, piece) <= ON_SURFACE;
            }
            if off <= ON_SURFACE || !good || along >= most {
                return Ok((grids, good));
            }
            // The distance falls with about the seventh power of the steps.
            let finer = (2.0 * off / ON_SURFACE).powf(1.0 / 7.0).clamp(1.2, 2.5);
            along = ((along as f64 * finer).ceil() as usize).min(most);
        }
    }
}

/// Where along a face the points at `x` lie: crowded towards its ends, where
/// a curve through even ones would swing.
pub(crate) fn place(x: f64) -> f64 {
    x - 0.6 * (TAU * x).sin() / TAU
}

/// Points of a face, `[along][across]`.
type Grid = Vec<Vec<DVec3>>;

/// Intervals of a grid.
#[derive(Clone, Copy)]
struct Size {
    along: usize,
    across: usize,
}

impl Size {
    fn u(self, i: usize) -> f64 {
        place(i as f64 / self.along as f64)
    }

    fn v(self, j: usize) -> f64 {
        j as f64 / self.across as f64
    }
}

/// The range of the wall's parameter over the points on it.
fn foot_range<'a>(wall: &Wall, grids: impl Iterator<Item = &'a Grid>, across: usize) -> [f64; 2] {
    let mut out = [f64::INFINITY, f64::NEG_INFINITY];
    for column in grids.flatten() {
        let p = column[across.min(column.len() - 1)];
        let t = wall.line.closest(DVec2::new(p.truncate().length(), p.z));
        out = [out[0].min(t), out[1].max(t)];
    }
    out
}

/// The surface through a grid, both parameters from 0 to 1: crowded
/// along it as by [`place`], in even steps across.
pub(crate) fn through_grid(grid: &[Vec<DVec3>]) -> Result<Arc<BsplineSurface>, WheelError> {
    let bad = |_| WheelError::BadValue("grid");
    let even = |n: usize| -> Vec<f64> { (0..n).map(|i| i as f64 / (n - 1) as f64).collect() };
    let (us, vs) = (
        even(grid.len()).into_iter().map(place).collect::<Vec<_>>(),
        even(grid[0].len()),
    );
    let rows = grid
        .iter()
        .map(|r| BsplineCurve::interpolate_at(r, &vs, DEGREE[1], false))
        .collect::<Result<Vec<_>, _>>()
        .map_err(bad)?;
    let columns = (0..vs.len())
        .map(|j| {
            let c: Vec<DVec3> = rows.iter().map(|r| r.points()[j]).collect();
            BsplineCurve::interpolate_at(&c, &us, DEGREE[0], false)
        })
        .collect::<Result<Vec<_>, _>>()
        .map_err(bad)?;
    let points = (0..us.len())
        .flat_map(|i| columns.iter().map(move |c| c.points()[i]))
        .collect();
    BsplineSurface::new(
        [columns[0].degree(), rows[0].degree()],
        [columns[0].knots().to_vec(), rows[0].knots().to_vec()],
        [us.len(), vs.len()],
        points,
        None,
    )
    .map(Arc::new)
    .map_err(|_| WheelError::BadValue("grid"))
}
