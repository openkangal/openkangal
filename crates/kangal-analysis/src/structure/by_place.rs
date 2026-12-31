// SPDX-License-Identifier: AGPL-3.0-or-later
//! Bodies whose material follows the place: its axes turn with the shape, and
//! stiffness and expansion are those of the temperature there
//! (docs/design/directions.md).
//!
//! The warmth belongs to the body, not to the loads: wherever a static state
//! is computed the strain it takes goes in, and motions about that state leave
//! it out.

use super::check::refuse;
use super::holed::{holed, Holes};
use super::spread::PlaceValue;
use super::Structure;
use crate::compute::solve_error;
use crate::laid::LaidSolid;
use crate::supports::set as side_set;
use crate::{AnalysisError, Axes, MaterialAxes, Meshed};
use glam::{DMat3, DVec3};
use kangal_fe::adjoint::Round;
use kangal_fe::coupling::Model;
use kangal_fe::directions::{Coat, Inside, InsideError, Placed, Rod};
use kangal_field::Mesh;
use kangal_geom::brep::FaceId;
use std::fmt;
use std::sync::{Arc, Mutex};

/// Stress for a unit strain.
type Stiffness = [[f64; 6]; 6];

/// What a material is at one temperature, along its own axes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MaterialState {
    /// Stress for a unit strain, MPa, `11 22 33 23 13 12`.
    pub stiffness: [[f64; 6]; 6],
    /// The strain it takes without stress, along 1, 2 and 3.
    pub strain: [f64; 3],
}

impl MaterialState {
    /// Of a material alike in every direction that takes `strain` along each.
    pub fn alike(m: crate::Material, strain: f64) -> MaterialState {
        let own = kangal_fe::Material {
            e: m.young,
            nu: m.poisson,
        };
        MaterialState {
            stiffness: own.d_matrix(),
            strain: [strain; 3],
        }
    }
}

/// The state of a material at a temperature in K, or in words why it is not
/// known there.
pub type StateAt = Arc<dyn Fn(f64) -> Result<MaterialState, String> + Send + Sync>;

/// The temperatures at the nodes of a mesh of the body, K.
pub type WarmthAt = Arc<dyn Fn(&Meshed) -> Result<Vec<f64>, AnalysisError> + Send + Sync>;

/// How warm a body is.
#[derive(Clone)]
pub enum Warmth {
    /// K everywhere.
    Even(f64),
    AtNodes(WarmthAt),
}

/// The plies of a body on a mesh of it.
pub type PliesOn = Arc<dyn Fn(&Meshed) -> Result<LaidSolid, AnalysisError> + Send + Sync>;

/// A thin layer on faces of a body, the same in every direction.
#[derive(Clone, Debug, PartialEq)]
pub struct FaceCoat {
    pub faces: Vec<FaceId>,
    /// mm.
    pub thickness: f64,
    pub young: f64,
    pub poisson: f64,
}

/// Bars inside a body and coats on it, which move with it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Within {
    /// With their names.
    pub bars: Vec<(String, Rod)>,
    pub coats: Vec<FaceCoat>,
}

/// The strain along a bar: mm from its start, where, and the strain.
pub type AlongBar = Vec<(f64, DVec3, f64)>;

type LastLaid = Option<(Arc<Mesh>, Arc<LaidSolid>)>;
type Made = Option<(Arc<Mesh>, Arc<Placed>)>;

/// The strain along the axes that goes with `stress` along them.
fn strain_of(stiffness: &[[f64; 6]; 6], stress: [f64; 3]) -> [f64; 3] {
    let own = |i: usize| DVec3::new(stiffness[0][i], stiffness[1][i], stiffness[2][i]);
    let stiff = DMat3::from_cols(own(0), own(1), own(2));
    (stiff.inverse() * DVec3::from(stress)).to_array()
}

fn known(last: &Made, mesh: &Arc<Mesh>) -> Option<Arc<Placed>> {
    let own = last.as_ref().filter(|l| Arc::ptr_eq(&l.0, mesh));
    own.map(|l| l.1.clone())
}

/// The material of a body by the place.
#[derive(Clone)]
pub struct ByPlace {
    pub axes: MaterialAxes,
    state: StateAt,
    warmth: Warmth,
    strained: bool,
    /// How many times as stiff it is at a place.
    stiffer: Option<PlaceValue>,
    /// The stress along the axes, MPa, it has before anything loads it.
    locked: [f64; 3],
    /// What is missing inside of it.
    holes: Option<Arc<Holes>>,
    /// In place of `state` along `axes`.
    plies: Option<PliesOn>,
    within: Arc<Within>,
    last_laid: Arc<Mutex<LastLaid>>,
    /// Several steps of a study ask for the same mesh.
    last: Arc<Mutex<Made>>,
}

impl fmt::Debug for ByPlace {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut out = f.debug_struct("ByPlace");
        out.field("axes", &self.axes);
        out.field("strained", &self.strained);
        out.finish_non_exhaustive()
    }
}

impl ByPlace {
    pub fn new(axes: MaterialAxes, state: StateAt, warmth: Warmth) -> ByPlace {
        ByPlace {
            axes,
            state,
            warmth,
            strained: true,
            stiffer: None,
            locked: [0.0; 3],
            holes: None,
            plies: None,
            within: Arc::default(),
            last_laid: Arc::default(),
            last: Arc::default(),
        }
    }

    /// The same material, so many times as stiff at each place.
    #[must_use]
    pub fn stiffer(self, by: PlaceValue) -> ByPlace {
        ByPlace {
            stiffer: Some(by),
            last: Arc::default(),
            ..self
        }
    }

    /// The same material with `stress`, MPa along its axes, in it before
    /// anything loads it. Alone it is not in balance: the body moves until it
    /// is.
    #[must_use]
    pub fn locked(self, stress: [f64; 3]) -> ByPlace {
        ByPlace {
            locked: stress,
            last: Arc::default(),
            ..self
        }
    }

    /// The same material with small holes in it, which make it softer where they
    /// are.
    #[must_use]
    pub fn holed(self, holes: Arc<Holes>) -> ByPlace {
        ByPlace {
            holes: Some(holes),
            last: Arc::default(),
            ..self
        }
    }

    /// What its holes make of `meshed`, in words; `None`: it has none.
    pub fn holes_told(&self, meshed: &Meshed) -> Result<Option<String>, AnalysisError> {
        let told = |h: &Arc<Holes>| h.told(&meshed.mesh);
        self.holes.as_ref().map(told).transpose()
    }

    /// How many times as stiff it is at `p`.
    fn times(&self, p: DVec3) -> Result<f64, AnalysisError> {
        let Some(of) = &self.stiffer else {
            return Ok(1.0);
        };
        let times = of.at(p)?;
        match times > 0.0 {
            true => Ok(times),
            false => Err(refuse(format!(
                "its stiffness is {times} times the usual one at {:.4} {:.4} {:.4} mm: it has to be \
                 above 0",
                p.x, p.y, p.z
            ))),
        }
    }

    /// A body of plies, at `kelvin` everywhere.
    pub fn of_plies(plies: PliesOn, kelvin: f64) -> ByPlace {
        let unknown = |_: f64| Err("a body of plies has no state as a whole".to_owned());
        ByPlace {
            plies: Some(plies),
            ..ByPlace::new(
                MaterialAxes::default(),
                Arc::new(unknown),
                Warmth::Even(kelvin),
            )
        }
    }

    /// The same body with bars inside and coats on it.
    #[must_use]
    pub fn with(&self, within: Within) -> ByPlace {
        ByPlace {
            within: Arc::new(within),
            last: Arc::default(),
            ..self.clone()
        }
    }

    pub fn within(&self) -> &Within {
        &self.within
    }

    pub fn has_plies(&self) -> bool {
        self.plies.is_some()
    }

    /// Its plies on `meshed`; `None`: it is not made of any.
    pub fn plies(&self, meshed: &Meshed) -> Result<Option<Arc<LaidSolid>>, AnalysisError> {
        let Some(plies) = &self.plies else {
            return Ok(None);
        };
        let same = |l: &LastLaid| {
            l.as_ref()
                .filter(|l| Arc::ptr_eq(&l.0, &meshed.mesh))
                .cloned()
        };
        if let Some((_, found)) = self.last_laid.lock().ok().and_then(|l| same(&l)) {
            return Ok(Some(found));
        }
        let made = Arc::new(plies(meshed)?);
        if let Ok(mut last) = self.last_laid.lock() {
            *last = Some((meshed.mesh.clone(), made.clone()));
        }
        Ok(Some(made))
    }

    /// The strain along each bar under the displacements `u` of `meshed`, three per
    /// node.
    pub fn along_bars(&self, meshed: &Meshed, u: &[f64]) -> Result<Vec<AlongBar>, AnalysisError> {
        if u.len() != 3 * meshed.nodes() {
            return Err(AnalysisError::BadInput("the displacements of a body"));
        }
        let placed = self.on(meshed)?;
        let Some(inside) = placed.inside() else {
            return Ok(Vec::new());
        };
        let of = |n: usize| -> AlongBar {
            let own = inside.strains(n, u).into_iter();
            own.map(|(s, at, e)| (s, at.into(), e)).collect()
        };
        Ok((0..self.within.bars.len()).map(of).collect())
    }

    /// The same material, whose warmth strains nothing.
    #[must_use]
    pub fn unstrained(&self) -> ByPlace {
        ByPlace {
            strained: false,
            last: Arc::default(),
            ..self.clone()
        }
    }

    /// K at each node of `meshed`.
    pub fn kelvin(&self, meshed: &Meshed) -> Result<Vec<f64>, AnalysisError> {
        let nodes = meshed.mesh.nodes.len();
        let own = match &self.warmth {
            Warmth::Even(kelvin) => vec![*kelvin; nodes],
            Warmth::AtNodes(at) => at(meshed)?,
        };
        match own.len() == nodes && own.iter().all(|t| t.is_finite()) {
            true => Ok(own),
            false => Err(AnalysisError::BadInput("the temperatures of a body")),
        }
    }

    /// It as an adjoint follows it, on `mesh`; only of one temperature.
    pub(crate) fn followed(&self, mesh: &Mesh) -> Result<Laid, AnalysisError> {
        let Warmth::Even(kelvin) = self.warmth else {
            return Err(refuse(OF_PLACES.into()));
        };
        if self.stiffer.is_some() || self.locked != [0.0; 3] {
            return Err(refuse(
                "it has a stiffness by the place or a stress of its own: how a result changes with \
                 the shape is computed for one stiffness only"
                    .into(),
            ));
        }
        let own = self.state(kelvin)?;
        let grows = self.strained && own.strain != [0.0; 3];
        let Axes::Around { point, direction } = self.axes.base() else {
            let elastic = self.axes.stiffness_at(&own.stiffness, DVec3::ZERO);
            let free = match grows {
                true => self.axes.strain_at(own.strain, DVec3::ZERO),
                false => [0.0; 6],
            };
            let held = elastic.map(|row| row.iter().zip(free).map(|(d, e)| d * e).sum());
            return of_one_volume(elastic, held, None);
        };
        if grows {
            return Err(refuse(
                "axes round a line turn the warmth of a body with the shape too: that is not \
                 computed yet"
                    .into(),
            ));
        }
        let Some(block) = mesh.blocks.first() else {
            return Err(AnalysisError::BadInput("the mesh"));
        };
        let of = |e: usize| {
            let corners = block.element(e)[..4].iter();
            let middle: DVec3 = corners.map(|n| DVec3::from(mesh.nodes[*n as usize])).sum();
            self.axes.stiffness_at(&own.stiffness, middle / 4.0)
        };
        let round = Round {
            stiffness: (0..block.len()).map(of).collect(),
            point: point.to_array(),
            direction: direction.normalize_or_zero().to_array(),
        };
        of_one_volume(own.stiffness, [0.0; 6], Some(round))
    }

    fn state(&self, kelvin: f64) -> Result<MaterialState, AnalysisError> {
        (self.state)(kelvin).map_err(AnalysisError::Condition)
    }

    /// The material of each element of `meshed`: of the axes and the
    /// temperature in its middle.
    pub(super) fn on(&self, meshed: &Meshed) -> Result<Arc<Placed>, AnalysisError> {
        if let Some(found) = self.last.lock().ok().and_then(|l| known(&l, &meshed.mesh)) {
            return Ok(found);
        }
        let made = Arc::new(self.made(meshed)?);
        if let Ok(mut last) = self.last.lock() {
            *last = Some((meshed.mesh.clone(), made.clone()));
        }
        Ok(made)
    }

    fn made(&self, meshed: &Meshed) -> Result<Placed, AnalysisError> {
        if self.has_plies() && (self.stiffer.is_some() || self.locked != [0.0; 3]) {
            return Err(refuse(
                "a body of plies is not known with a stiffness by place or with a stress before \
                 the loads"
                    .to_owned(),
            ));
        }
        let (placed, stiffness) = match self.plies(meshed)? {
            Some(plies) => self.of_layers(meshed, &plies)?,
            None => self.along_axes(meshed)?,
        };
        if *self.within == Within::default() {
            return Ok(placed);
        }
        let mesh = &*meshed.mesh;
        let of_faces = |c: &FaceCoat| {
            let sides = c
                .faces
                .iter()
                .filter_map(|f| mesh.side_sets.get(&side_set(*f)));
            Coat {
                faces: sides.flatten().copied().collect(),
                thickness: c.thickness,
                young: c.young,
                poisson: c.poisson,
            }
        };
        let coats: Vec<Coat> = self.within.coats.iter().map(of_faces).collect();
        let bars: Vec<Rod> = self.within.bars.iter().map(|b| b.1.clone()).collect();
        let inside = Inside::new(mesh, &|e| stiffness[e], &bars, &coats);
        let inside = inside.map_err(|e| match e {
            InsideError::Outside { rod, at } => AnalysisError::Condition(format!(
                "{} leaves the body at ({:.2}, {:.2}, {:.2}) mm: end it inside",
                self.within.bars[rod].0, at[0], at[1], at[2]
            )),
            InsideError::Fe(e) => solve_error(e),
        })?;
        Ok(placed.with_inside(Arc::new(inside)))
    }

    /// Of its plies, with the stiffness of each element.
    fn of_layers(
        &self,
        meshed: &Meshed,
        plies: &LaidSolid,
    ) -> Result<(Placed, Vec<Stiffness>), AnalysisError> {
        let stiffness = plies.stiffness();
        let placed = Placed::new(&meshed.mesh, &stiffness, None).map_err(solve_error)?;
        let free = plies.free();
        let placed = match self.strained && free.iter().flatten().any(|e| *e != 0.0) {
            true => placed.with_jumps(free).map_err(solve_error)?,
            false => placed,
        };
        Ok((placed, stiffness))
    }

    /// Of its material along its axes.
    fn along_axes(&self, meshed: &Meshed) -> Result<(Placed, Vec<Stiffness>), AnalysisError> {
        let mesh = &*meshed.mesh;
        let kelvin = self.kelvin(meshed)?;
        // One temperature has one state, however many places it is at.
        let even = match &self.warmth {
            Warmth::Even(kelvin) => Some(self.state(*kelvin)?),
            Warmth::AtNodes(_) => None,
        };
        let state = |kelvin: f64| even.map_or_else(|| self.state(kelvin), Ok);
        if mesh.element_count() == 0 {
            return Err(AnalysisError::BadInput("the mesh"));
        }
        if self.holes.is_some() && self.locked != [0.0; 3] {
            return Err(refuse(
                "a stress before the loads is not known of a body with holes: leave one of them out"
                    .to_owned(),
            ));
        }
        let shares = self.holes.as_ref().map(|h| h.shares(mesh)).transpose()?;
        let mut stiffness = Vec::with_capacity(mesh.element_count());
        for (e, (_, ty, conn)) in mesh.elements().enumerate() {
            let count = ty.corner_count();
            let nodes = conn[..count].iter().map(|n| *n as usize);
            let warm = nodes.clone().map(|n| kelvin[n]).sum::<f64>() / count as f64;
            let middle = nodes.map(|n| DVec3::from(mesh.nodes[n])).sum::<DVec3>() / count as f64;
            let mut own = state(warm)?;
            if let Some(shares) = &shares {
                own.stiffness = holed(&own.stiffness, shares.of[e]).ok_or_else(|| {
                    refuse(
                        "what holes leave of its stiffness is known only of a material alike in \
                         every direction"
                            .to_owned(),
                    )
                })?;
            }
            let times = self.times(middle)?;
            let stiff = own.stiffness.map(|row| row.map(|v| times * v));
            stiffness.push(self.axes.stiffness_at(&stiff, middle));
        }
        let mut free = Vec::with_capacity(if self.strained { kelvin.len() } else { 0 });
        if self.strained {
            for (t, p) in kelvin.iter().zip(&mesh.nodes) {
                let (own, p) = (state(*t)?, DVec3::from(*p));
                let mut strain = own.strain;
                if self.locked != [0.0; 3] {
                    let times = self.times(p)?;
                    let back = strain_of(&own.stiffness, self.locked);
                    (strain.iter_mut().zip(back)).for_each(|(e, b)| *e -= b / times);
                }
                free.push(self.axes.strain_at(strain, p));
            }
        }
        let strained = free.iter().flatten().any(|e| *e != 0.0);
        let placed = Placed::new(mesh, &stiffness, strained.then_some(&free[..]));
        Ok((placed.map_err(solve_error)?, stiffness))
    }
}

/// A stiffness that is not the same all over a body.
const OF_PLACES: &str = "a stiffness that follows the temperature of the place changes with the \
                         shape too: that is not computed yet";

/// A material with axes as an adjoint follows it.
pub(crate) struct Laid {
    /// Stress for a unit strain, in the axes of the part.
    pub(crate) elastic: [[f64; 6]; 6],
    /// The stress that holds back its warmth.
    pub(crate) held: [f64; 6],
    /// When its axes go round a line.
    pub(crate) round: Option<Round>,
}

fn of_one_volume(
    elastic: [[f64; 6]; 6],
    held: [f64; 6],
    round: Option<Round>,
) -> Result<Laid, AnalysisError> {
    // Its elements would share their change of volume.
    if kangal_fe::keeps_volume(&elastic) {
        return Err(refuse(
            "a material with axes that hardly changes its volume is not followed yet".into(),
        ));
    }
    Ok(Laid {
        elastic,
        held,
        round,
    })
}

/// The material by the place of each body that has one, on its mesh.
pub(super) fn laws(
    structure: &Structure,
    meshed: &[&Meshed],
) -> Result<Vec<Option<Arc<Placed>>>, AnalysisError> {
    let of = |(body, mesh): (&super::Body, &&Meshed)| {
        let own = body.by_place.as_ref().map(|law| law.on(mesh)).transpose();
        own.map_err(|e| match e {
            AnalysisError::Condition(why) => {
                AnalysisError::Condition(format!("{}: {why}", body.name))
            }
            e => e,
        })
    };
    structure.bodies.iter().zip(meshed).map(of).collect()
}

/// Gives the bodies of `model` their materials by the place.
pub(super) fn place(model: &mut Model, laws: &[Option<Arc<Placed>>]) {
    for (body, law) in model.bodies.iter_mut().zip(laws) {
        body.problem.placed.clone_from(law);
    }
}

/// Has some body one?
pub(super) fn has_any(structure: &Structure) -> bool {
    structure.bodies.iter().any(|b| b.by_place.is_some())
}

/// Refuses materials by the place in a study that takes one law for all of a
/// body.
pub(super) fn refuse_any(structure: &Structure, what: &str) -> Result<(), AnalysisError> {
    match structure.bodies.iter().find(|b| b.by_place.is_some()) {
        Some(body) => Err(refuse(format!(
            "{}: {what} takes a material that is the same everywhere and in every direction",
            body.name
        ))),
        None => Ok(()),
    }
}

/// `structure` whose bodies are not strained by their warmth.
pub(super) fn unstrained<'a>(structure: &Structure<'a>) -> Structure<'a> {
    let mut out = structure.clone();
    for body in &mut out.bodies {
        body.by_place = body.by_place.as_ref().map(|law| Arc::new(law.unstrained()));
    }
    out
}
