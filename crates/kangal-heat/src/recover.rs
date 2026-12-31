// SPDX-License-Identifier: AGPL-3.0-or-later
//! The flux at the nodes, and from its difference to the flux in the
//! elements how well the mesh follows it (the way of Zienkiewicz and Zhu).
//! Design: `docs/design/heat.md`, "Quality".

use crate::element::{Element, MOST_NODES};
use crate::model::HeatBody;
use crate::quality::CriticalPlace;
use crate::vec3::{add, norm, sub, times, V3};
use kangal_field::Bary;

/// How many of the worst elements are named.
const NAMED: usize = 5;
/// A difference of temperatures below this part of them is rounding.
const EVEN: f64 = 1e-9;

/// The flux in an element with the values `t` at its nodes, its conductivity
/// being that at the temperatures `laws`.
fn flux_at(
    body: &HeatBody,
    element: &Element,
    t: &[f64; MOST_NODES],
    laws: &[f64; MOST_NODES],
    l: &Bary,
) -> Option<(V3, [f64; MOST_NODES], f64)> {
    let p = element.at(l)?;
    let (mut slope, mut warm) = ([0.0; 3], 0.0);
    for (a, t) in t.iter().enumerate().take(element.count()) {
        add(&mut slope, *t, p.gradient[a]);
        warm += p.n[a] * laws[a];
    }
    let q = times(
        &body.material.conductivity.tensor(warm, element.place(l)),
        slope,
    );
    Some((q.map(|v| -v), p.n, p.volume))
}

fn own<T: Copy + Default>(conn: &[u32], values: &[T]) -> [T; MOST_NODES] {
    let mut out = [T::default(); MOST_NODES];
    for (o, n) in out.iter_mut().zip(conn) {
        *o = values[*n as usize];
    }
    out
}

/// The flux at the nodes of `body`: the mean of its elements there, larger
/// ones counting more.
pub(crate) fn node_flux(body: &HeatBody, t: &[f64]) -> Vec<V3> {
    node_flux_with(body, t, t)
}

/// The same of values `t` that are not the temperatures `laws`.
pub(crate) fn node_flux_with(body: &HeatBody, t: &[f64], laws: &[f64]) -> Vec<V3> {
    let mesh = &body.mesh;
    let mut sum = vec![[0.0; 3]; mesh.nodes.len()];
    let mut weight = vec![0.0; mesh.nodes.len()];
    for e in 0..mesh.element_count() {
        let (element, conn) = (Element::of(mesh, e), mesh.element(e));
        let (warm, laws) = (own(conn, t), own(conn, laws));
        for (a, n) in conn.iter().enumerate() {
            let l = element.node_at(a);
            if let Some((q, _, volume)) = flux_at(body, &element, &warm, &laws, &l) {
                add(&mut sum[*n as usize], volume, q);
                weight[*n as usize] += volume;
            }
        }
    }
    for (q, w) in sum.iter_mut().zip(weight) {
        if w > 0.0 {
            *q = q.map(|v| v / w);
        }
    }
    sum
}

/// The estimated error of the flux of several bodies.
#[derive(Default)]
pub(crate) struct FluxError {
    /// The squares of the error and of the solution in the energy norm.
    error: f64,
    whole: f64,
    /// The least square that is more than rounding.
    rounding: f64,
    largest: f64,
    /// The worst elements with their squares, the worst first.
    worst: Vec<(f64, CriticalPlace)>,
}

impl FluxError {
    /// Adds body `b`, its flux at the nodes being `smooth`.
    pub fn add(&mut self, b: usize, body: &HeatBody, t: &[f64], smooth: &[V3]) {
        self.add_with(b, body, t, t, smooth);
    }

    /// The same with the conductivity at the temperatures `laws`.
    pub fn add_with(&mut self, b: usize, body: &HeatBody, t: &[f64], laws: &[f64], smooth: &[V3]) {
        let mesh = &body.mesh;
        self.largest = smooth
            .iter()
            .map(|q| norm(*q))
            .fold(self.largest, kangal_field::larger);
        for e in 0..mesh.element_count() {
            let (shape, conn) = (Element::of(mesh, e), mesh.element(e));
            let (warm, near) = (own(conn, t), own(conn, smooth));
            let laws = own(conn, laws);
            let (mut square, mut volume) = (0.0, 0.0);
            for (l, w) in shape.product_rule() {
                let Some((q, n, unit)) = flux_at(body, &shape, &warm, &laws, l) else {
                    continue;
                };
                let mut better = [0.0; 3];
                (near.iter().zip(n)).for_each(|(q, n)| add(&mut better, n, *q));
                let k = mean_conductivity(body, laws[0]);
                let of = |v: V3| w * unit * norm(v) * norm(v) / k;
                square += of(sub(better, q));
                self.whole += of(q);
                volume += w * unit;
            }
            let even = EVEN * warm[0].abs() / volume.cbrt();
            self.rounding += volume * mean_conductivity(body, laws[0]) * even * even;
            self.error += square;
            self.note(square, || CriticalPlace {
                body: b,
                element: e,
                at: shape.middle(),
                off: (square * mean_conductivity(body, laws[0]) / volume).sqrt(),
            });
        }
    }

    /// Names an element among the worst, once, at its worst moment.
    fn note(&mut self, square: f64, place: impl FnOnce() -> CriticalPlace) {
        let after = self.worst.partition_point(|w| w.0 >= square);
        if after >= NAMED {
            return;
        }
        let place = place();
        let same = |p: &CriticalPlace| (p.body, p.element) == (place.body, place.element);
        match self.worst.iter().position(|w| same(&w.1)) {
            Some(k) if k < after => return,
            Some(k) => drop(self.worst.remove(k)),
            None => {}
        }
        self.worst.insert(after, (square, place));
        self.worst.truncate(NAMED);
    }

    /// The error as a part of the flux, and the worst elements.
    pub fn result(self) -> (f64, Vec<CriticalPlace>) {
        if self.whole <= self.rounding {
            return (0.0, Vec::new());
        }
        let part = (self.error / (self.whole + self.error)).sqrt();
        let largest = self.largest;
        let named = self.worst.into_iter().map(|(_, mut p)| {
            p.off /= largest;
            p
        });
        (part, named.collect())
    }
}

fn mean_conductivity(body: &HeatBody, t: f64) -> f64 {
    // The same in the mean wherever the directions point.
    let k = body.material.conductivity.tensor(t, body.mesh.nodes[0]);
    (k[0][0] + k[1][1] + k[2][2]) / 3.0
}
