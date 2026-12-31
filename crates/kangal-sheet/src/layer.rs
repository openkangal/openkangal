// SPDX-License-Identifier: AGPL-3.0-or-later
//! One point through the thickness: logarithmic strain, elastic and plastic
//! in plane stress. The strain is that of the undeformed sheet, so the
//! rolling direction turns with it by itself.

use crate::Metal;

type V3 = [f64; 3];

/// What a point remembers.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Memory {
    /// `[xx, yy, whole shear angle]`.
    pub flowed: V3,
    /// The even plastic strain gathered.
    pub plastic: f64,
}

pub struct Answer {
    /// Beside the half change of the metric: second Piola-Kirchhoff.
    pub pushed: V3,
    /// The logarithmic strain through the thickness.
    pub through: f64,
    /// `[xx, yy, whole angle]`, logarithmic.
    pub strain: V3,
    /// True stress in the rolled axes; the volume change is left out.
    pub stress: V3,
}

/// Roots, axes and logarithms of a metric `[11, 22, 12]`; `None` when it has
/// been crushed.
struct Principal {
    root: [f64; 2],
    cos: f64,
    sin: f64,
    log: [f64; 2],
}

impl Principal {
    fn of(c: V3) -> Option<Principal> {
        let (middle, half) = (0.5 * (c[0] + c[1]), 0.5 * (c[0] - c[1]));
        let r = half.hypot(c[2]);
        let root = [middle + r, middle - r];
        if !(root[1] > 1e-6 && root[0].is_finite()) {
            return None;
        }
        // Half the angle of (half, c12).
        let angle = 0.5 * c[2].atan2(half);
        let (sin, cos) = if r > 0.0 { angle.sin_cos() } else { (0.0, 1.0) };
        Some(Principal {
            root,
            cos,
            sin,
            log: root.map(|v| 0.5 * v.ln()),
        })
    }

    /// `[xx, yy, whole angle]`.
    fn strain(&self) -> V3 {
        let (c, s, l) = (self.cos, self.sin, self.log);
        [
            l[0] * c * c + l[1] * s * s,
            l[0] * s * s + l[1] * c * c,
            2.0 * (l[0] - l[1]) * c * s,
        ]
    }

    /// From the stress beside the logarithmic strain to the one beside half
    /// the metric.
    fn pushed(&self, t: V3) -> V3 {
        let (c, s) = (self.cos, self.sin);
        let own = [
            t[0] * c * c + t[1] * s * s + 2.0 * t[2] * c * s,
            t[0] * s * s + t[1] * c * c - 2.0 * t[2] * c * s,
            (t[1] - t[0]) * c * s + t[2] * (c * c - s * s),
        ];
        let [a, b] = self.root;
        let apart = a - b;
        let mixed = match apart > 1e-5 * (a + b) {
            true => 2.0 * (self.log[0] - self.log[1]) / apart,
            false => 2.0 / (a + b),
        };
        let p = [own[0] / a, own[1] / b, own[2] * mixed];
        [
            p[0] * c * c + p[1] * s * s - 2.0 * p[2] * c * s,
            p[0] * s * s + p[1] * c * c + 2.0 * p[2] * c * s,
            (p[0] - p[1]) * c * s + p[2] * (c * c - s * s),
        ]
    }
}

/// `[stress]` of an elastic strain.
fn elastic(d: V3, e: V3) -> V3 {
    [
        d[0] * e[0] + d[1] * e[1],
        d[1] * e[0] + d[0] * e[1],
        d[2] * e[2],
    ]
}

/// The answer to the metric `c`; the point remembers what flowed.
pub fn answer(metal: &Metal, c: V3, memory: &mut Memory) -> Option<Answer> {
    const ROUNDS: usize = 60;
    let own = Principal::of(c)?;
    let strain = own.strain();
    let d = metal.stiffness();
    let held: V3 = std::array::from_fn(|k| strain[k] - memory.flowed[k]);
    let mut stress = elastic(d, held);
    // Cutting planes (Simo and Ortiz 1985): only slopes of the first order
    // are needed, so any yield law goes.
    for _ in 0..ROUNDS {
        let (size, flow) = metal.yields.even_stress(&stress);
        let (limit, slope) = metal.stress(memory.plastic);
        let over = size - limit;
        if over <= 1e-7 * limit {
            break;
        }
        let back = elastic(d, flow);
        let stiff: f64 = (0..3).map(|k| flow[k] * back[k]).sum();
        let more = over / (stiff + slope);
        for k in 0..3 {
            stress[k] -= more * back[k];
            memory.flowed[k] += more * flow[k];
        }
        memory.plastic += more;
    }
    let left = [strain[0] - memory.flowed[0], strain[1] - memory.flowed[1]];
    let squeezed = metal.poisson / (1.0 - metal.poisson) * (left[0] + left[1]);
    Some(Answer {
        pushed: own.pushed(stress),
        through: -squeezed - memory.flowed[0] - memory.flowed[1],
        strain,
        stress,
    })
}

/// The larger and the smaller strain in the sheet of `[xx, yy, angle]`.
pub fn major_minor(e: V3) -> [f64; 2] {
    let (middle, half) = (0.5 * (e[0] + e[1]), 0.5 * (e[0] - e[1]));
    let r = half.hypot(0.5 * e[2]);
    [middle + r, middle - r]
}
