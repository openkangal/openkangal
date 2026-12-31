// SPDX-License-Identifier: AGPL-3.0-or-later
//! Volume and sums over the volume, of a whole mesh or of what lies on one
//! side of a level. Between nodes everything runs straight, as in the surfaces
//! of equal value: a parabolic element counts as eight linear ones.

use glam::DVec3;

use crate::element::sub_tets;
use crate::error::PostError;
use crate::model::Model;

/// A volume and the sum of a value over it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Held {
    pub volume: f64,
    pub integral: f64,
}

impl Held {
    /// The mean by volume; `None` of nothing.
    pub fn mean(&self) -> Option<f64> {
        (self.volume > 0.0).then(|| self.integral / self.volume)
    }

    fn add(&mut self, o: Held, sign: f64) {
        self.volume += sign * o.volume;
        self.integral += sign * o.integral;
    }
}

/// A corner with its level and its value.
#[derive(Clone, Copy)]
struct Corner {
    at: DVec3,
    level: f64,
    value: f64,
}

impl Corner {
    /// Where the level is 0 between two corners on either side of it.
    fn between(self, o: Corner) -> Corner {
        let t = self.level / (self.level - o.level);
        Corner {
            at: self.at.lerp(o.at, t),
            level: 0.0,
            value: self.value + (o.value - self.value) * t,
        }
    }
}

fn whole(c: [Corner; 4]) -> Held {
    let [a, b, d, e] = c.map(|c| c.at);
    let volume = ((b - a).cross(d - a).dot(e - a) / 6.0).abs();
    let mean = c.iter().map(|c| c.value).sum::<f64>() / 4.0;
    Held {
        volume,
        integral: volume * mean,
    }
}

/// What of a tetrahedron has a level below 0.
fn below(mut c: [Corner; 4]) -> Held {
    c.sort_by(|a, b| a.level.total_cmp(&b.level));
    let [a, b, d, e] = c;
    let count = c.iter().filter(|c| c.level < 0.0).count();
    match count {
        0 => Held::default(),
        1 => whole([a, a.between(b), a.between(d), a.between(e)]),
        2 => {
            // A wedge from the line a b to the four points of the cut.
            let [ad, ae] = [a.between(d), a.between(e)];
            let [bd, be] = [b.between(d), b.between(e)];
            let mut out = whole([a, ad, ae, be]);
            out.add(whole([a, ad, bd, be]), 1.0);
            out.add(whole([a, b, bd, be]), 1.0);
            out
        }
        3 => {
            let mut out = whole(c);
            out.add(whole([e, e.between(a), e.between(b), e.between(d)]), -1.0);
            out
        }
        _ => whole(c),
    }
}

/// The volume of the mesh and the sum of `values`, one for each node, over it;
/// with a `level` for each node only where that is below 0.
pub fn over_volume(
    model: &Model,
    values: &[f64],
    level: Option<&[f64]>,
) -> Result<Held, PostError> {
    let nodes = model.node_count();
    let short = |l: &[f64]| l.len() != nodes || l.iter().any(|v| !v.is_finite());
    if short(values) || level.is_some_and(short) {
        return Err(PostError::Input("Every node needs a value"));
    }
    let mut out = Held::default();
    for element in 0..model.element_count() as u32 {
        let own = model.element(element);
        for tet in sub_tets(own.len()) {
            let corners = tet.map(|i| {
                let n = own[i] as usize;
                Corner {
                    at: model.node(own[i]),
                    level: level.map_or(-1.0, |l| l[n]),
                    value: values[n],
                }
            });
            out.add(below(corners), 1.0);
        }
    }
    Ok(out)
}
