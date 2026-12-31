// SPDX-License-Identifier: AGPL-3.0-or-later
//! The edits of a Control Points feature: how each moves the net, alone or
//! mirrored in a plane (docs/design/freeform-core.md §3).

use crate::body::{Detail, Failure};
use crate::build::Build;
use crate::doc::{Document, FeatureId, Reference};
use crate::freeform::{body_of_input, input, staged, ControlPoints, CpEdit, Input, Made, Reading};
use crate::freeform_moves::{apply_edit, Net};
use crate::wireframe::BodyOf;
use glam::{DVec2, DVec3};
use kangal_kernel::bspline::{BsplineCurve, BsplineSurface};

/// The Greville abscissae of a knot vector of degree `p` with `n` points:
/// where each control point acts most.
fn greville(knots: &[f64], p: usize, n: usize) -> Vec<f64> {
    (0..n)
        .map(|i| {
            if p == 0 {
                knots[i]
            } else {
                knots[i + 1..=i + p].iter().sum::<f64>() / p as f64
            }
        })
        .collect()
}

/// A unit vector square to `t` (the z axis when it can be).
fn square_to(t: DVec3) -> DVec3 {
    let n = t.cross(DVec3::Z);
    if n.length() > 1e-9 {
        n.normalize()
    } else {
        t.cross(DVec3::X).normalize_or_zero()
    }
}

/// The plane edits are mirrored in, and for every point of the net the one
/// opposite it.
#[derive(Clone, Debug)]
pub struct Mirror {
    normal: DVec3,
    opposite: Vec<usize>,
}

/// The mirror `r` makes for the net of `input`; refused when the net is not
/// symmetric about the plane.
pub fn mirror(
    doc: &Document,
    built: &Build,
    body_of: BodyOf,
    r: &Reference,
    input: &Input,
) -> Result<Mirror, Failure> {
    let plane = crate::wireframe::plane(doc, built, body_of, r)
        .map_err(|_| Failure::from("err_ff_symmetry_plane"))?;
    Mirror::about(&plane, input)
}

impl Mirror {
    /// The mirror in `plane`, when the net of `input` is symmetric about it.
    pub(crate) fn about(
        plane: &kangal_kernel::geom::Plane,
        input: &Input,
    ) -> Result<Mirror, Failure> {
        let normal = plane.normal();
        let (points, _) = input.net_lines();
        let image = |p: DVec3| p - normal * (2.0 * (p - plane.origin).dot(normal));
        let nearest = |q: DVec3| {
            let all = points.iter().enumerate().map(|(k, p)| (k, p.distance(q)));
            all.min_by(|a, b| a.1.total_cmp(&b.1))
        };
        let (lo, hi) =
            (points.iter()).fold((DVec3::MAX, DVec3::MIN), |(l, h), p| (l.min(*p), h.max(*p)));
        // A fitted net is symmetric within its deviation only.
        let slack = 0.01 * lo.distance(hi);
        let found: Option<Vec<usize>> = (points.iter())
            .map(|p| nearest(image(*p)).filter(|n| n.1 <= slack).map(|n| n.0))
            .collect();
        match found {
            Some(opposite) if opposite.iter().enumerate().all(|(k, &o)| opposite[o] == k) => {
                Ok(Mirror { normal, opposite })
            }
            _ => Err("err_ff_symmetry_net".into()),
        }
    }

    /// The point opposite point `k`.
    pub(crate) fn opposite(&self, k: usize) -> usize {
        self.opposite[k]
    }

    /// The moves of an edit and of its mirror image in one: each point goes
    /// its share of either, as far as the stronger of the two takes it, so
    /// that points both reach do not go twice as far and points on the
    /// plane stay on it.
    pub(crate) fn both(&self, moves: &[(DVec3, f64)]) -> Vec<(DVec3, f64)> {
        let turned = |v: DVec3| v - self.normal * (2.0 * v.dot(self.normal));
        (moves.iter().zip(&self.opposite))
            .map(|(&(own, w), &o)| {
                let (other, wo) = moves[o];
                let sum = w + wo;
                if sum <= 0.0 {
                    return (DVec3::ZERO, 0.0);
                }
                ((own * w + turned(other) * wo) / sum, w.max(wo))
            })
            .collect()
    }
}

/// `input` with `edits` applied in order, each with its image in `mirror`.
/// `None` when an edit is out of the net.
pub fn apply_edits(
    input: &Input,
    edits: &[CpEdit],
    mirror: Option<&Mirror>,
) -> Option<Result<Input, Failure>> {
    let [n, m] = input.net();
    if edits.iter().any(|e| !e.within([n, m])) {
        return None;
    }
    Some(match input {
        Input::Curve(c) => {
            let mut pts = c.points().to_vec();
            let g = greville(c.knots(), c.degree(), pts.len());
            for e in edits {
                let cur = BsplineCurve::new(
                    c.degree(),
                    c.knots().to_vec(),
                    pts.clone(),
                    c.weights().map(<[f64]>::to_vec),
                );
                let Ok(cur) = cur else {
                    return Some(Err("err_ff_failed".into()));
                };
                let normal = |i: usize, _j: usize| {
                    let [_, d1, d2] = cur.ders(g[i]);
                    let k = d2 - d1 * (d2.dot(d1) / d1.length_squared().max(1e-300));
                    if k.length() > 1e-12 * d1.length_squared().max(1e-300) {
                        k.normalize()
                    } else {
                        square_to(d1)
                    }
                };
                let net = Net {
                    count: [pts.len(), 1],
                    places: [&g, &[0.0]],
                    normal: &normal,
                };
                if let Err(e) = apply_edit(&mut pts, &net, e, mirror) {
                    return Some(Err(e));
                }
            }
            BsplineCurve::new(
                c.degree(),
                c.knots().to_vec(),
                pts,
                c.weights().map(<[f64]>::to_vec),
            )
            .map(Input::Curve)
            .map_err(|_| "err_ff_failed".into())
        }
        Input::Surface(s, trimmed) => {
            let mut pts = s.points().to_vec();
            let [p, q] = s.degree();
            let gu = greville(s.knots(0), p, n as usize);
            let gv = greville(s.knots(1), q, m as usize);
            let make = |pts: Vec<DVec3>| {
                BsplineSurface::new(
                    s.degree(),
                    [s.knots(0).to_vec(), s.knots(1).to_vec()],
                    s.count(),
                    pts,
                    s.weights().map(<[f64]>::to_vec),
                )
            };
            for e in edits {
                let Ok(cur) = make(pts.clone()) else {
                    return Some(Err("err_ff_failed".into()));
                };
                let normal = |i: usize, j: usize| cur.normal(DVec2::new(gu[i], gv[j]));
                let net = Net {
                    count: s.count(),
                    places: [&gu, &gv],
                    normal: &normal,
                };
                if let Err(e) = apply_edit(&mut pts, &net, e, mirror) {
                    return Some(Err(e));
                }
            }
            make(pts)
                .map(|s| Input::Surface(s, *trimmed))
                .map_err(|_| "err_ff_failed".into())
        }
    })
}

/// `input` as the half of a shape that ends on `plane`: the border nearest the
/// plane is laid onto it, and with `smooth` the row beside it square over it, so
/// that the half and its image meet without a kink and with one bend.
pub fn halve(
    input: Input,
    plane: &kangal_kernel::geom::Plane,
    smooth: bool,
) -> Result<Input, Failure> {
    let (h, o) = (plane.normal(), plane.origin);
    let off = |p: DVec3| (p - o).dot(h);
    let [n, m] = input.net().map(|c| c as usize);
    let (mut pts, _) = input.net_lines();
    let (lo, hi) = (pts.iter()).fold((DVec3::MAX, DVec3::MIN), |(l, g), p| (l.min(*p), g.max(*p)));
    // Each border as its points, with those of the row beside it.
    let mut borders: Vec<Vec<[usize; 2]>> = Vec::new();
    if n > 1 {
        borders.push((0..m).map(|j| [j, m + j]).collect());
        borders.push((0..m).map(|j| [(n - 1) * m + j, (n - 2) * m + j]).collect());
    }
    if m > 1 {
        borders.push((0..n).map(|i| [i * m, i * m + 1]).collect());
        borders.push((0..n).map(|i| [i * m + m - 1, i * m + m - 2]).collect());
    }
    let far = |b: &Vec<[usize; 2]>| b.iter().map(|k| off(pts[k[0]]).abs()).fold(0.0, f64::max);
    let near = borders.iter().min_by(|a, b| far(a).total_cmp(&far(b)));
    let Some(border) = near.filter(|b| far(b) <= 0.05 * lo.distance(hi)).cloned() else {
        return Err("err_ff_half_border".into());
    };
    let least = 1e-9 * lo.distance(hi);
    let mut side = 0.0;
    for [p, q] in border {
        let moved = h * off(pts[p]);
        pts[p] -= moved;
        if smooth {
            let out = off(pts[q]);
            // All of the row on one side, or the half folds over the plane.
            if out.abs() <= least || out * side < 0.0 {
                return Err("err_ff_half_fold".into());
            }
            side = out;
            pts[q] = pts[p] + h * out;
        }
    }
    let failed = || Failure::from("err_ff_failed");
    Ok(match input {
        Input::Curve(c) => {
            let weights = c.weights().map(<[f64]>::to_vec);
            let made = BsplineCurve::new(c.degree(), c.knots().to_vec(), pts, weights);
            Input::Curve(made.map_err(|_| failed())?)
        }
        Input::Surface(s, open) => {
            let knots = [s.knots(0).to_vec(), s.knots(1).to_vec()];
            let weights = s.weights().map(<[f64]>::to_vec);
            let made = BsplineSurface::new(s.degree(), knots, s.count(), pts, weights);
            Input::Surface(made.map_err(|_| failed())?, open)
        }
    })
}

/// What a Control Points feature makes, named for `feature`: its input with
/// the edits applied, or its input as it is (with a warning) when the
/// edits no longer fit the net.
pub fn control_points(
    doc: &Document,
    built: &Build,
    def: &ControlPoints,
    feature: FeatureId,
    body_of: BodyOf,
) -> Result<Made, Failure> {
    let r = def.element.as_ref().ok_or("err_ff_missing")?;
    let input = input(doc, built, body_of, r)?;
    if let Input::Surface(_, false) = input {
        return Err("err_ff_trimmed".into());
    }
    // Another net than the first edits were made on: nothing is guessed.
    let input = match staged(doc, built, body_of, def, &input)? {
        Some(finer) => finer,
        None => {
            let ([a, b], [n, m]) = (def.stages[0].net, input.net());
            return Ok(Made {
                body: body_of_input(feature, input)?,
                note: Some(Failure {
                    key: "warn_ff_cp_stale",
                    detail: Some(Detail::raw(format!("{a} × {b} > {n} × {m}"))),
                }),
                reading: Reading::default(),
            });
        }
    };
    let net = input.net();
    let edits: Vec<CpEdit> = def.edits.iter().filter(|e| e.moves()).cloned().collect();
    let stale = || Failure {
        key: "warn_ff_cp_stale",
        detail: Some(Detail::raw(format!(
            "{} × {} > {} × {}",
            def.net[0], def.net[1], net[0], net[1]
        ))),
    };
    let halved = |made: Input| match &def.half {
        Some(half) => {
            let plane = crate::wireframe::plane(doc, built, body_of, &half.plane)
                .map_err(|_| Failure::from("err_ff_symmetry_plane"))?;
            halve(made, &plane, half.smooth)
        }
        None => Ok(made),
    };
    if edits.is_empty() {
        return Ok(Made {
            body: body_of_input(feature, halved(input)?)?,
            note: None,
            reading: Reading::default(),
        });
    }
    if def.net != net {
        return Ok(Made {
            body: body_of_input(feature, input)?,
            note: Some(stale()),
            reading: Reading::default(),
        });
    }
    let mirror = (def.symmetry.as_ref())
        .map(|r| mirror(doc, built, body_of, r, &input))
        .transpose()?;
    match apply_edits(&input, &edits, mirror.as_ref()) {
        Some(made) => Ok(Made {
            body: body_of_input(feature, halved(made?)?)?,
            note: None,
            reading: Reading::default(),
        }),
        None => Ok(Made {
            body: body_of_input(feature, input)?,
            note: Some(stale()),
            reading: Reading::default(),
        }),
    }
}
