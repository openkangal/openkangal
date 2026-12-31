// SPDX-License-Identifier: AGPL-3.0-or-later
//! A fluid that grows warmer on its way through a channel, without cells: the
//! wall is cut into pieces along the way, and over each the fluid comes nearer
//! to the wall by the part `1 - exp(-h A / (m c))`, which is exact where the
//! wall is even. What the wall gives is just what the fluid takes.
//! Design: `docs/design/heat.md`, "Streams in channels".

use crate::curve::{Amount, Moment};
use crate::surface::SurfaceFace;
use crate::vec3::{dot, norm, sub, V3};

/// What flows along faces.
#[derive(Clone, Debug, PartialEq)]
pub struct Stream {
    /// The way it goes, two points or more, mm.
    pub path: Vec<[f64; 3]>,
    /// Mass flow times specific heat, mW/K; above 0.
    pub carries: Amount,
    /// mW/(mm²·K).
    pub film: Amount,
    /// The temperature it comes with, K.
    pub enters: Amount,
    /// Into so many pieces the way is cut.
    pub pieces: usize,
}

impl Stream {
    pub(crate) fn is_usable(&self) -> bool {
        let known = self.path.iter().flatten().all(|v| v.is_finite());
        self.pieces > 0 && self.path.len() > 1 && known && length(&self.path) > 0.0
    }

    /// Which piece of the way lies nearest to `place`.
    fn piece(&self, place: V3) -> usize {
        let mut before = 0.0;
        let mut best = (f64::MAX, 0.0);
        for w in self.path.windows(2) {
            let line = sub(w[1], w[0]);
            let long = norm(line);
            if long == 0.0 {
                continue;
            }
            let to = sub(place, w[0]);
            let part = (dot(to, line) / (long * long)).clamp(0.0, 1.0);
            let off = norm(sub(to, line.map(|x| part * x)));
            if off < best.0 {
                best = (off, before + part * long);
            }
            before += long;
        }
        let part = best.1 / before;
        ((part * self.pieces as f64) as usize).min(self.pieces - 1)
    }
}

fn length(path: &[[f64; 3]]) -> f64 {
    path.windows(2).map(|w| norm(sub(w[1], w[0]))).sum()
}

/// A stream on the points of its faces.
pub(crate) struct StreamPart {
    /// The piece of each point.
    pieces: Vec<usize>,
    /// The wall of each piece, mm².
    areas: Vec<f64>,
}

/// The temperature of the fluid beside each piece of the wall, and behind the
/// last one.
pub(crate) struct Marched {
    pub beside: Vec<f64>,
    pub leaves: f64,
}

impl StreamPart {
    pub fn new(stream: &Stream, faces: &[SurfaceFace]) -> StreamPart {
        let points = faces.iter().flat_map(|f| &f.points);
        let mut areas = vec![0.0; stream.pieces];
        let of = |p: &crate::surface::FacePoint| {
            let piece = stream.piece(p.place);
            areas[piece] += p.area;
            piece
        };
        StreamPart {
            pieces: points.map(of).collect(),
            areas,
        }
    }

    pub fn piece_of(&self, point: u32) -> usize {
        self.pieces[point as usize]
    }

    /// Goes along the way past walls at the temperatures `t`.
    pub fn march(
        &self,
        stream: &Stream,
        moment: Moment,
        faces: &[SurfaceFace],
        t: &[f64],
    ) -> Marched {
        let mut walls = vec![0.0; self.areas.len()];
        for f in faces {
            let warm = f.pick(t);
            for p in &f.points {
                walls[self.piece_of(p.number)] += p.area * p.value(&warm);
            }
        }
        let (film, carries) = (stream.film.at(moment), stream.carries.at(moment));
        let mut now = stream.enters.at(moment);
        let mut beside = Vec::with_capacity(walls.len());
        for (sum, area) in walls.iter().zip(&self.areas) {
            if *area == 0.0 {
                beside.push(now);
                continue;
            }
            let wall = sum / area;
            let units = film * area / carries;
            // 1 - exp(-units), with all its digits when small.
            let part = -(-units).exp_m1();
            let mean = if units > 0.0 { part / units } else { 1.0 };
            beside.push(wall - (wall - now) * mean);
            now += part * (wall - now);
        }
        Marched {
            beside,
            leaves: now,
        }
    }
}
