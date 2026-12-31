// SPDX-License-Identifier: AGPL-3.0-or-later
//! Burst Speed study (docs/design/burst.md): the speeds at which a turning body
//! yields and bursts, from a static case in which it turns. What it asks for
//! and gives is `kangal_model::analysis::BURST`.

mod outcome;
mod window;

pub(super) use window::WINDOW;

use crate::analysis::burst::WARMTH;
use crate::analysis::{Load, Study, CONSTANT, SOLUTION};
use crate::analysis_bodies::{face_among, is_structure, taking};
use crate::analysis_symbols::turning_line;
use crate::engines::fatigue::{part_of, pieces, stresses, Piece};
use crate::engines::temperatures::chosen;
use crate::engines::{Fed, Job, Outcome};
use glam::DVec3;
use kangal_analysis::AnalysisError;
use kangal_matdata::PropertyError;
use kangal_rotor::burst::{times_to, Section, Set, Turning};
use outcome::Found;

fn refuse(text: String) -> AnalysisError {
    AnalysisError::Condition(text)
}

/// How the body turns in the case that goes in.
struct Spin {
    /// 1/min.
    speed: f64,
    /// Across the axis twice, and along it.
    axes: [DVec3; 3],
    on: DVec3,
    /// The names of what else loads it.
    others: Vec<String>,
}

/// A body with what its material bears.
struct Judged {
    name: String,
    turning: Turning,
    /// The lowest speed at which a place of it yields, 1/min.
    yields: f64,
}

/// One value for each node.
#[derive(Default)]
struct Places {
    yield_speed: Vec<f64>,
    used: Vec<f64>,
    stress: Vec<[f64; 6]>,
}

/// A place that yields faster is as good as one that never does: so many
/// times the speed the body turns with.
const FASTEST: f64 = 10.0;
/// How near the innermost radius a place is of the bore, as a part of the way
/// out.
const BORE: f64 = 0.02;

impl Spin {
    fn of(job: &Job, study: &Study) -> Result<Spin, AnalysisError> {
        let turns = |l: &Load| matches!(l, Load::Rotation { speed, .. } if *speed != 0.0);
        let (own, others): (Vec<_>, Vec<_>) = study.loads.iter().partition(|l| turns(&l.what));
        let [own] = own.as_slice() else {
            return Err(refuse(format!(
                "{} must have one rotation, not {}",
                study.name,
                own.len()
            )));
        };
        let Load::Rotation {
            speed,
            point,
            direction,
            ..
        } = own.what
        else {
            return Err(AnalysisError::BadInput("the rotation"));
        };
        const NONE: AnalysisError = AnalysisError::BadInput("the solid");
        let supports = job.a.with_groups(&own.supports, &own.groups);
        let solid = if is_structure(job.a) {
            let on = taking(job.a, job.source);
            let first = supports.iter().find_map(|s| face_among(&on, s));
            on.get(first.map_or(0, |f| f.0)).ok_or(NONE)?.solid
        } else {
            let shown = job.a.mesh_of(study).body;
            job.source.solid(shown).ok_or(NONE)?
        };
        let (on, along) = turning_line(solid, &supports, point.into(), direction.into());
        let along = along.normalize_or_zero();
        if along == DVec3::ZERO {
            return Err(refuse(format!("{} turns about no line", own.name)));
        }
        let across = along.any_orthonormal_vector();
        Ok(Spin {
            speed: speed.abs(),
            axes: [across, along.cross(across), along],
            on,
            others: others.iter().map(|l| l.name.clone()).collect(),
        })
    }

    /// Seen from the axis.
    fn local(&self, p: DVec3) -> [f64; 3] {
        self.axes.map(|a| a.dot(p - self.on))
    }

    fn radius(&self, p: DVec3) -> f64 {
        let [x, y, _] = self.local(p);
        x.hypot(y)
    }
}

/// The section of one body, whose nodes are those of `piece`.
fn section(spin: &Spin, fed: &Fed, piece: &Piece) -> Result<Section, AnalysisError> {
    let skin = &fed.fields.skin;
    let nodes = &skin.nodes[piece.nodes.clone()];
    let nodes: Vec<[f64; 3]> = nodes.iter().map(|p| spin.local(*p)).collect();
    let own = |t: &&[u32; 3]| piece.nodes.contains(&(t[0] as usize));
    let first = piece.nodes.start as u32;
    let triangles = skin.triangles.iter().filter(own);
    let triangles: Vec<[u32; 3]> = triangles.map(|t| t.map(|i| i - first)).collect();
    Section::of(&nodes, &triangles).map_err(|e| refuse(format!("{}: {e}", piece.name)))
}

/// K at every node of the spinning case.
fn kelvins(job: &Job, spin: &Fed) -> Result<Vec<f64>, AnalysisError> {
    let nodes = &spin.fields.skin.nodes;
    let Some(fed) = job.fed.iter().find(|f| f.input.what == WARMTH) else {
        return Ok(vec![job.kelvin(); nodes.len()]);
    };
    if fed.fields.skin.nodes != *nodes {
        let name = job.a.study(fed.input.from).map_or("", |s| s.name.as_str());
        return Err(refuse(format!(
            "{name} was computed on another mesh than the turning case: give both the same mesh, without refining it"
        )));
    }
    chosen(fed)
}

/// What the material of `piece` says of its nodes: the body, and the values
/// by place behind those of the bodies before.
fn judge(
    spin: &Spin,
    fed: &Fed,
    piece: &Piece,
    stays: Option<&[[f64; 6]]>,
    kelvins: &[f64],
    places: &mut Places,
) -> Result<Judged, AnalysisError> {
    const GONE: AnalysisError = AnalysisError::BadInput("the stresses of the turning case");
    let missing = |e: PropertyError| refuse(format!("{}: {e}", piece.name));
    let step = fed.fields.steps.first().ok_or(GONE)?;
    let own = part_of(&step.stress, &piece.nodes)?;
    let warm = kelvins.get(piece.nodes.clone()).ok_or(GONE)?;
    let data = piece.material.full_data();
    let mut yields = f64::INFINITY;
    for (i, (stress, kelvin)) in own.iter().zip(warm).enumerate() {
        let limit = data.yield_strength_at(*kelvin).map_err(missing)?;
        let still = stays.map_or([0.0; 6], |s| s[i]);
        // Stresses of turning go with the square of the speed.
        let speed = spin.speed * times_to(limit, &still, stress).sqrt();
        yields = yields.min(speed);
        let all: [f64; 6] = std::array::from_fn(|k| still[k] + stress[k]);
        places.yield_speed.push(speed.min(FASTEST * spin.speed));
        places.used.push(kangal_post::von_mises(&all) / limit);
        places.stress.push(all);
    }
    let hottest = warm.iter().copied().fold(0.0, kangal_field::larger);
    Ok(Judged {
        name: piece.name.clone(),
        turning: Turning {
            section: section(spin, fed, piece)?,
            density: piece.material.density,
            tensile: data.tensile_strength_at(hottest).map_err(missing)?,
        },
        yields,
    })
}

/// The lowest yield speed next to the innermost radius of what goes round.
fn bore(spin: &Spin, fed: &Fed, pieces: &[Piece], bodies: &[Judged], places: &Places) -> f64 {
    let all = pieces.iter().zip(bodies);
    let rings = all.filter(|(_, b)| b.turning.section.ring > 0.0);
    let inner = rings.min_by(|a, b| {
        let of = |j: &Judged| j.turning.section.radii[0];
        of(a.1).total_cmp(&of(b.1))
    });
    let Some((piece, body)) = inner else {
        return f64::INFINITY;
    };
    let [first, last] = body.turning.section.radii;
    let within = first + BORE * (last - first);
    let nodes = &fed.fields.skin.nodes;
    let near = piece
        .nodes
        .clone()
        .filter(|i| spin.radius(nodes[*i]) <= within);
    near.map(|i| places.yield_speed[i])
        .fold(f64::INFINITY, f64::min)
}

fn compute(job: &Job) -> Outcome {
    const GONE: AnalysisError = AnalysisError::BadInput("the turning case");
    let asked = job.study.kind.form().ok_or(GONE)?.settings;
    let fed = job.fed.iter().find(|f| f.input.what == SOLUTION);
    let fed = fed.ok_or(GONE)?;
    let from = job.a.study(fed.input.from).ok_or(GONE)?;
    let spin = Spin::of(job, from)?;
    let stays = stresses(job, CONSTANT, fed)?;
    let kelvins = kelvins(job, fed)?;
    let pieces = pieces(job, fed)?;
    let mut places = Places::default();
    let mut bodies = Vec::new();
    for p in &pieces {
        let own = stays.map(|s| part_of(s, &p.nodes)).transpose()?;
        bodies.push(judge(&spin, fed, p, own, &kelvins, &mut places)?);
    }
    let set = Set {
        bodies: bodies.iter().map(|b| b.turning).collect(),
        carried: (asked.get("carried"), asked.get("radius")),
        factor: asked.get("factor"),
    };
    if bodies.iter().all(|b| b.turning.section.ring == 0.0) {
        return Err(refuse(
            "nothing goes all the way round the axis: the rule for bursting is one for rings and discs, and a sector cut out of one is not enough".into(),
        ));
    }
    let metal = |p: &Piece| p.material.full_data().family == kangal_matdata::Family::Metal;
    let bore = bore(&spin, fed, &pieces, &bodies, &places);
    Found {
        job,
        fed,
        spin,
        over: asked.get("overspeed") / 100.0,
        metals: pieces.iter().all(metal),
        stays,
        bodies,
        set,
        bore,
        places,
    }
    .computed()
}
