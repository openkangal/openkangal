// SPDX-License-Identifier: AGPL-3.0-or-later
//! The plies of a layup on its surface as it is now, and their solid.

use super::out_of::{filled, Source};
use super::seam::{self, Seamed};
use super::start::start;
use super::{cell_net, cut, zero, Layup};
use crate::body::{number_pieces, Body, Detail, Failure};
use crate::build::Build;
use crate::doc::{Document, FeatureId, Reference};
use crate::naming::{FaceName, Role};
use crate::sketch::ElementId;
use crate::surface_sweep::BodyOf;
use glam::DVec3;
use kangal_composite::{Layer, PlyMaterial};
use kangal_kernel::wireframe::Piece;
use kangal_layup::area::Area;
use kangal_layup::net::Drape;
use kangal_layup::rosette::Rosette;
use kangal_layup::skin::Skin;
use kangal_layup::without::side_by_side;
use kangal_layup::zones::{Ends, LaidPly, Over, RunOut};
use kangal_layup::{field, lap, moved, sample, solid, Allowance, Cloth, LayupError, Rule};
use std::sync::Arc;

/// How near the points of a contour follow its curves, mm.
pub(super) const CLOSE: f64 = 0.01;

/// A layup with its geometry.
#[derive(Clone, Debug)]
pub struct Laid {
    /// The surface it lies on.
    pub sheet: Arc<Body>,
    pub skin: Skin,
    pub rosette: Rosette,
    pub materials: Vec<PlyMaterial>,
    pub names: Vec<String>,
    pub plies: Vec<LaidPly>,
    /// What each ply is cut into; one piece where there is no cut.
    pub pieces: Vec<Vec<Area>>,
    /// What is cut beyond the plies. Their solid and their stiffness are
    /// without it.
    pub allowance: Allowance,
    /// The solid the plies fill.
    pub source: Option<Source>,
    /// What ends at each border of two zones.
    pub ends: Vec<Ends>,
    /// The fields kept free.
    pub kept: Vec<Area>,
    /// The plies that end in one of them all the same: the ply, the field and
    /// the length there, mm.
    pub in_field: Vec<(usize, usize, f64)>,
    /// The plies that are wider than their roll.
    pub seamed: Vec<Seamed>,
    /// Between the edges of a core and the surface, degrees; 0: upright.
    pub slant: f64,
}

/// Joints are spread over so many places at most.
const MOST_PLACES: usize = 50;

/// So many overlaps on each other are worth a warning.
const HEAP: usize = 3;

impl Laid {
    /// Places where three overlaps or more lie on each other.
    pub fn heaps(&self) -> Vec<DVec3> {
        let plies = self.plies.iter().zip(&self.pieces);
        let plies: Vec<_> = plies.map(|(p, own)| (&p.area, &own[..])).collect();
        lap::heaps(&self.skin, &plies, self.allowance.joint, HEAP, CLOSE)
    }

    /// The plies that lie on themselves at a place, and by how many layers
    /// more.
    pub fn doubled(&self, at: DVec3) -> Result<Vec<(usize, usize)>, LayupError> {
        let spot = self.skin.on(at)?;
        let extra = |n: usize| {
            let there = self.plies[n].area.contains(spot.point, spot.normal);
            let own = lap::doubled(&self.pieces[n], &spot, self.allowance.joint);
            (there && own > 0).then_some((n, own))
        };
        Ok((0..self.plies.len()).filter_map(extra).collect())
    }

    /// As the functions of the layup take it. `cloths`: one for each ply,
    /// or none.
    pub fn with<'a>(&'a self, cloths: &'a [Cloth]) -> sample::Laid<'a> {
        sample::Laid {
            skin: &self.skin,
            plies: &self.plies,
            materials: &self.materials,
            rosette: &self.rosette,
            cloths,
            thicker_by_shear: true,
            slant: self.slant,
        }
    }

    /// Ply `n` as a cloth in its own direction, laid from `seed`; a ply that
    /// does not reach there, or a piece of it, from a place in its middle.
    pub fn drape(&self, n: usize, seed: DVec3, mesh: f64) -> Result<Cloth, LayupError> {
        self.lay_pieces(
            self.pieces[n].clone(),
            self.plies[n].layer.angle,
            seed,
            mesh,
        )
    }

    pub(super) fn lay_pieces(
        &self,
        pieces: Vec<Area>,
        angle: f64,
        seed: DVec3,
        mesh: f64,
    ) -> Result<Cloth, LayupError> {
        let given = self.skin.on(seed)?;
        // On a cut between two pieces it is the middle of neither.
        let near = |p: &&Area| {
            let edge = p.nearest(given.point, given.normal);
            edge.is_some_and(|n| n.inside || n.distance <= mesh)
        };
        let on_cut = pieces.iter().filter(near).count() > 1;
        Cloth::lay(&self.skin, pieces, |piece| {
            let spot = match !on_cut && piece.contains(given.point, given.normal) {
                true => given,
                false => self.skin.at(start(&self.skin, piece), None),
            };
            Ok(Drape {
                seed: spot.point,
                along: self.rosette.direction(&spot, angle)?,
                mesh,
            })
        })
    }
}

/// What the surface cannot take, in the words of the layup.
pub(super) fn failed(e: LayupError) -> Failure {
    Failure {
        key: "err_layup",
        detail: Some(Detail::raw(e.to_string())),
    }
}

/// The zones side by side, as the plies are made from them. One of which
/// nothing is left is refused by its name: its laminate would be missing from
/// the part without a word.
fn apart(skin: &Skin, zones: &[Area], def: &Layup) -> Result<Vec<Area>, Failure> {
    let close = RunOut::default().close;
    let left = side_by_side(skin, zones, close).map_err(failed)?;
    let named = left.into_iter().zip(&def.zones);
    named
        .map(|(own, z)| {
            own.ok_or_else(|| Failure {
                key: "err_layup_zone_covered",
                detail: Some(Detail::raw(z.name.clone())),
            })
        })
        .collect()
}

/// The surface, the direction and the plies of `def`. Without a solid: it
/// works for plies that have none.
pub fn resolve(
    doc: &Document,
    built: &Build,
    def: &Layup,
    feature: FeatureId,
    body_of: BodyOf,
) -> Result<Laid, Failure> {
    if let Some(m) = &def.mirrored {
        return super::mirrored::laid(doc, built, m, body_of);
    }
    let surface = def.surface.as_ref().ok_or("err_layup_no_surface")?;
    let sheet = crate::cutting::element(doc, built, surface, body_of)?;
    if def.direction.is_none() {
        return Err("err_layup_no_direction".into());
    }
    if def.plies.is_empty() && def.zones.is_empty() && def.out_of.is_none() {
        return Err("err_layup_no_plies".into());
    }
    if !(def.slope >= 0.0 && def.slope.is_finite()) {
        return Err("err_layup_slope".into());
    }
    let sound = |v: f64| v.is_finite() && v >= 0.0;
    if !(sound(def.border) && def.joint.is_finite() && sound(def.stagger)) {
        return Err("err_layup_allowance".into());
    }
    let seams = def.seams.unwrap_or_default();
    if !(sound(def.keep_margin)
        && sound(seams.apart)
        && sound(seams.least)
        && sound(seams.per_seam))
    {
        return Err("err_layup_distances".into());
    }

    if !(sound(def.slant) && def.slant <= 80.0) {
        return Err("err_layup_slant".into());
    }
    if !(2..=MOST_PLACES).contains(&def.places) {
        return Err("err_layup_places".into());
    }
    let skin = Skin::new(&sheet.solid, def.flip).map_err(failed)?;
    let curves = |r: &Reference, none: &'static str| -> Result<Vec<Piece>, Failure> {
        let mut geo = crate::wireframe::Geo::default();
        crate::wireframe::gather(doc, built, body_of, r, &mut geo)?;
        if geo.curves.is_empty() {
            return Err(none.into());
        }
        Ok(geo.curves)
    };
    let followed = |r: &Reference| curves(r, "err_layup_follow");
    let rosette = zero::rosette((doc, built, body_of), def, feature, followed)?;
    let area = |contour: &Option<Reference>, rule: &Option<String>| -> Result<Area, Failure> {
        if let Some(text) = rule {
            if contour.is_some() {
                return Err("err_layup_rule_and_contour".into());
            }
            let rule = Rule::read(text).map_err(|e| Failure {
                key: "err_layup_rule",
                detail: Some(Detail::raw(e.to_string())),
            })?;
            return Area::by_rule(&skin, &rule, CLOSE).map_err(failed);
        }
        let Some(r) = contour else {
            return Area::whole(&skin, CLOSE).map_err(failed);
        };
        let around = curves(r, "err_layup_contour")?;
        Area::within(&skin, &around, CLOSE).map_err(failed)
    };
    let known = |material: usize| {
        let missing = Failure::from("err_layup_material");
        def.materials.get(material).map(|_| ()).ok_or(missing)
    };
    let (mut names, mut plies, mut ends) = (Vec::new(), Vec::new(), Vec::new());
    let mut from_solid = None;
    if let Some(o) = &def.out_of {
        let (made, source) = filled(def, o, &sheet, &skin, body_of)?;
        plies = made.plies.clone();
        names = (1..=plies.len()).map(|n| format!("Ply.{n}")).collect();
        from_solid = Some((made, source));
    } else if def.zones.is_empty() {
        for p in &def.plies {
            known(p.material)?;
            names.push(p.name.clone());
            let back = |e: LayupError| Failure {
                key: "err_layup",
                detail: Some(Detail::raw(format!("{}: {e}", p.name))),
            };
            let own = moved::cut_back(&skin, &area(&p.contour, &p.rule)?, p.back, CLOSE);
            plies.push(LaidPly {
                layer: Layer::new(p.material, p.angle),
                area: own.map_err(back)?,
            });
        }
    } else {
        let order = def.zone_plies().map_err(|e| failed(e.into()))?;
        for p in &order {
            known(p.layer.material)?;
            if p.zones.iter().any(|z| *z >= def.zones.len()) {
                return Err("err_layup_zone".into());
            }
        }
        let cells = match def.zones.iter().any(|z| z.cell.is_some()) {
            true => cell_net::cells(&skin, &def.net, &curves)?,
            false => Vec::new(),
        };
        let zones = def.zones.iter().map(|z| match z.cell {
            Some(at) => {
                let own = cells.iter().find(|c| c.at == at);
                own.map(|c| c.area.clone())
                    .ok_or_else(|| cell_net::gone(&z.name))
            }
            None => area(&z.contour, &z.rule),
        });
        let zones: Vec<Area> = zones.collect::<Result<_, Failure>>()?;
        let zones = apart(&skin, &zones, def)?;
        let strips: Vec<(usize, f64)> = (def.zones.iter().enumerate())
            .filter_map(|(n, z)| Some((n, z.strip?)))
            .collect();
        let over = Over {
            areas: &zones.iter().collect::<Vec<_>>(),
            plies: &order,
            materials: &def.materials,
            rule: &|a, b| def.border(a, b).rule(),
            strips: &strips,
        };
        (plies, ends) = over.lay(&skin).map_err(failed)?;
        names = match def.table.is_empty() {
            true => (1..=plies.len()).map(|n| format!("Ply.{n}")).collect(),
            false => def.table.iter().map(|r| r.name.clone()).collect(),
        };
    }
    let kept = match &def.keep_free {
        Some(r) => {
            let around = curves(r, "err_layup_keep")?;
            field::fields(&skin, &around, CLOSE).map_err(failed)?
        }
        None => Vec::new(),
    };
    // A closed surface has no edge along which a ply could end as a matter of
    // course.
    let whole = match kept.is_empty() {
        true => Area::default(),
        false => Area::whole(&skin, CLOSE).unwrap_or_default(),
    };
    let mut in_field = Vec::new();
    for (n, ply) in plies.iter().enumerate() {
        for (k, free) in kept.iter().enumerate() {
            let margin = def.keep_margin;
            let long = field::ends_in(&skin, &whole, &ply.area, free, margin, CLOSE);
            if long > CLOSE {
                in_field.push((n, k, long));
            }
        }
    }
    let mut out = Laid {
        sheet,
        skin,
        rosette,
        materials: def.materials.clone(),
        names,
        pieces: match &from_solid {
            Some((made, _)) => made.pieces.clone(),
            None => plies.iter().map(|p| vec![p.area.clone()]).collect(),
        },
        plies,
        allowance: Allowance {
            border: def.border,
            joint: def.joint,
        },
        source: from_solid.map(|f| f.1),
        ends,
        kept,
        in_field,
        seamed: Vec::new(),
        slant: def.slant,
    };
    if def.zones.is_empty() && def.out_of.is_none() {
        for (n, p) in def.plies.iter().enumerate() {
            let along = match &p.cut {
                Some(r) => curves(r, "err_layup_cut")?,
                None => Vec::new(),
            };
            let before = def.plies[..n].iter().map(|p| &p.cut_angles[..]);
            let straight = cut::staggered(&p.cut_angles, before, def.stagger, def.places);
            let own = cut::pieces(&out, n, &along, &straight).map_err(failed)?;
            out.pieces[n] = own;
        }
    }
    if let Some(rules) = &def.seams {
        seam::divide(&mut out, rules, def.keep_margin).map_err(failed)?;
    }
    Ok(out)
}

/// The solid of the plies of layup `me`, or the core between them, which is added
/// to the body.
pub fn tool(laid: &Laid, me: FeatureId) -> Result<Body, Failure> {
    let core = laid.source.as_ref().and_then(|s| s.core(&laid.skin));
    let made = core.unwrap_or_else(|| solid::solid(&laid.with(&[])));
    let made = made.map_err(failed)?;
    // The faces on the surface, those over the plies and the edges of the
    // plies, each numbered by its place.
    let mut faces: Vec<FaceName> = (0..made.solid.faces.len())
        .map(|f| {
            let role = if made.top.contains(&f) {
                Role::EndCap
            } else if made.bottom.contains(&f) {
                Role::StartCap
            } else {
                Role::Side
            };
            FaceName::new(me, role, ElementId(1), 0)
        })
        .collect();
    number_pieces(&made.solid, &mut faces);
    Ok(Body::new(made.solid, faces))
}
