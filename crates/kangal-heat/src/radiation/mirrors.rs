// SPDX-License-Identifier: AGPL-3.0-or-later
//! Planes of symmetry: what a face sees behind them is an image of the
//! model, and a line to an image is one that is thrown back on its way.

use super::lambert::Triangle;
use super::model::Mirror;
use super::rays::Obstacles;
use crate::vec3::{add, dot, norm, sub, V3};

/// Images of images, for planes that face each other. What lies farther is
/// shared out when the view of the patches is made whole.
const DEEP: usize = 12;

fn height(m: &Mirror, p: V3) -> f64 {
    dot(sub(p, m.point), m.normal)
}

fn thrown(m: &Mirror, mut p: V3) -> V3 {
    let h = height(m, p);
    add(&mut p, -2.0 * h, m.normal);
    p
}

/// The mirrors a point goes through, the first one first.
pub(crate) struct Image(Vec<usize>);

impl Image {
    pub fn is_the_thing(&self) -> bool {
        self.0.is_empty()
    }

    pub fn of(&self, mirrors: &[Mirror], t: &Triangle) -> Triangle {
        let [a, b, c] = t.map(|p| self.0.iter().fold(p, |p, m| thrown(&mirrors[*m], p)));
        // Every mirror turns the sense of rotation round.
        if self.0.len() % 2 == 1 {
            [a, c, b]
        } else {
            [a, b, c]
        }
    }
}

/// The thing itself and its images; `size` is that of the model and `inside`
/// a point of it.
pub(crate) fn images(mirrors: &[Mirror], inside: V3, size: f64) -> Vec<Image> {
    // Four points tell every place and turn apart.
    let marks = [[0.0; 3], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]].map(|d| {
        let mut p = inside;
        add(&mut p, size, d);
        p
    });
    let mut out = vec![Image(Vec::new())];
    let mut places = vec![marks];
    let mut from = 0;
    for _ in 0..DEEP {
        let to = out.len();
        for i in from..to {
            for (k, m) in mirrors.iter().enumerate() {
                let place = places[i].map(|p| thrown(m, p));
                let same = |other: &[V3; 4]| {
                    let off = other.iter().zip(&place).map(|(a, b)| norm(sub(*a, *b)));
                    off.fold(0.0, f64::max) < 1e-6 * size
                };
                if !places.iter().any(same) {
                    let mut way = out[i].0.clone();
                    way.push(k);
                    out.push(Image(way));
                    places.push(place);
                }
            }
        }
        from = to;
    }
    out
}

/// Does something stand on the way from `a` to `b`, a point of an image?
pub(crate) fn hidden(things: &Obstacles, mirrors: &[Mirror], mut a: V3, mut b: V3) -> bool {
    for _ in 0..=2 * DEEP {
        let way = sub(b, a);
        let mut next: Option<(f64, &Mirror)> = None;
        for m in mirrors {
            let end = height(m, b);
            if end >= -1e-9 * norm(way) {
                continue;
            }
            let start = height(m, a).max(0.0);
            let at = start / (start - end);
            if next.is_none_or(|(least, _)| at < least) {
                next = Some((at, m));
            }
        }
        let Some((at, m)) = next else {
            return things.between(a, b);
        };
        let mut meets = a;
        add(&mut meets, at, way);
        if at > 0.0 && things.between(a, meets) {
            return true;
        }
        a = meets;
        b = thrown(m, b);
    }
    false
}
