// SPDX-License-Identifier: AGPL-3.0-or-later
//! The meshes of all designs brought there from the one of the design the bench was made
//! for (docs/design/mesh-follow.md, "Designs"): they then differ by their shape and not by
//! their meshes. Every design begins with that first mesh, so its numbers do not depend on
//! which ones were computed before it. A design that cannot be followed to is meshed
//! anew, and says why.

use super::{one_size, DesignBench};
use crate::analysis::{Analysis, DesignSize, ItemId, MeshPart, Study};
use crate::analysis_bodies::{is_structure, mesh_of_body, mesh_with_groups};
use crate::analysis_body_meshes::{BodyMeshes, Kept};
use crate::analysis_case::mesh_spec_of;
use crate::analysis_source::Source;
use crate::analysis_state::mesh_stamp;
use crate::build::Shape;
use crate::finer_mesh::make_finer;
use crate::naming::{SubName, SubRef};
use crate::progress;
use kangal_analysis::{AnalysisError, Meshed, SameShape, Watch};
use std::collections::BTreeMap;
use std::sync::Arc;

/// How the meshes of a design came about.
#[derive(Clone, Debug, PartialEq)]
pub enum MeshTold {
    /// They followed; the worst element keeps at least this part of the quality of the
    /// worst one of the first mesh.
    Followed(f64),
    /// One was made anew, for this reason.
    New(String),
}

/// What the meshes follow from.
pub(super) struct Following {
    /// The part of its quality a mesh has to keep.
    least: f64,
    source: Source,
    /// The meshes of that design, by their stamps.
    first: Kept,
    /// Those of the design under way.
    own: BTreeMap<String, Result<Arc<Meshed>, String>>,
    told: Option<MeshTold>,
}

/// A mesh a study needs.
struct Wanted<'a> {
    stamp: String,
    shape: &'a Shape,
    settings: MeshPart,
}

/// The meshes `study` needs, in the order of its bodies.
fn wanted<'a>(
    a: &'a Analysis,
    study: &Study,
    source: &'a Source,
) -> Result<Vec<Wanted<'a>>, AnalysisError> {
    if !is_structure(a) {
        let mesh = a.mesh_of(study);
        let shape = source.solid(mesh.body);
        let shape = shape.ok_or(AnalysisError::BadInput("the part"))?;
        return Ok(vec![Wanted {
            stamp: mesh_stamp(a, study, source),
            shape,
            settings: mesh_with_groups(a, mesh),
        }]);
    }
    let of = |p: crate::analysis_body_meshes::Planned<'a>| {
        let body = a.body(p.body)?;
        Some(Wanted {
            stamp: p.stamp,
            shape: p.shape,
            settings: mesh_of_body(a, study, body),
        })
    };
    let plan = crate::analysis_body_meshes::plan(a, study, source)?;
    Ok(plan.into_iter().filter_map(of).collect())
}

/// Which face and edge of `new` is which of `old`: those with the same names.
fn same_shape(old: &Shape, new: &Shape) -> Option<SameShape> {
    let counts = |s: &Shape| [s.solid.faces.len(), s.solid.edges.len()];
    let [faces, edges] = counts(old);
    if counts(new) != [faces, edges] {
        return None;
    }
    let (names, others) = (old.all_names(), new.all_names());
    let pairs = |count: usize, sub: fn(usize) -> SubRef| -> Option<Vec<usize>> {
        let there: BTreeMap<&SubName, usize> = (0..count).map(|i| (others.of(sub(i)), i)).collect();
        // Two with one name: only where they stand in the same order.
        if there.len() < count {
            let alike = (0..count).all(|i| names.of(sub(i)) == others.of(sub(i)));
            return alike.then(|| (0..count).collect());
        }
        (0..count)
            .map(|i| there.get(names.of(sub(i))).copied())
            .collect()
    };
    let faces = pairs(faces, SubRef::Face)?;
    let edges = pairs(edges, SubRef::Edge)?;
    SameShape::new(&old.solid, &new.solid, &faces, &edges)
}

impl Following {
    pub(super) fn new(least: f64, source: Source) -> Following {
        Following {
            least,
            source,
            first: Kept::new(),
            own: BTreeMap::new(),
            told: None,
        }
    }

    /// Another design begins.
    pub(super) fn begin(&mut self) {
        self.own.clear();
        self.told = None;
    }

    pub(super) fn told(&self) -> Option<&MeshTold> {
        self.told.as_ref()
    }

    fn tell(&mut self, next: MeshTold) {
        self.told = Some(match (self.told.take(), next) {
            (Some(MeshTold::New(why)), _) | (_, MeshTold::New(why)) => MeshTold::New(why),
            (Some(MeshTold::Followed(a)), MeshTold::Followed(b)) => MeshTold::Followed(a.min(b)),
            (None, next) => next,
        });
    }

    /// The meshes of the first design for study `id` of `first`, made where they are not
    /// there yet.
    fn make_first(&mut self, first: &Analysis, id: ItemId) -> Result<(), AnalysisError> {
        const GONE: AnalysisError = AnalysisError::BadInput("the part");
        let study = first.study(id).ok_or(GONE)?;
        let mut watch = Watch {
            stage: &mut |_| !progress::cancelled(),
            stopped: progress::cancelled,
        };
        if is_structure(first) {
            let mut meshes = BodyMeshes::new(first, &self.source, &self.first);
            meshes.make(first, study, None, &mut watch)?;
            // Those of studies on other meshes stay too.
            let kept = meshes.kept();
            self.first.extend(kept);
            return Ok(());
        }
        let stamp = mesh_stamp(first, study, &self.source);
        if !self.first.contains_key(&stamp) {
            let mesh = mesh_with_groups(first, first.mesh_of(study));
            let shape = self.source.solid(mesh.body).ok_or(GONE)?;
            let spec = mesh_spec_of(first, study, &mesh, shape, &self.source);
            let made = kangal_analysis::mesh(&shape.solid, &spec, &mut watch)?;
            self.first.insert(stamp, Arc::new(made));
        }
        Ok(())
    }

    /// Brings the meshes of study `id` of `a`, the design under way made to `source`,
    /// there from those of `first`.
    fn follow(
        &mut self,
        [first, a]: [&Analysis; 2],
        source: &Source,
        id: ItemId,
    ) -> Result<(), AnalysisError> {
        let Some(study) = a.study(id).filter(|s| s.needs_mesh()) else {
            return Ok(());
        };
        let new = wanted(a, study, source)?;
        if new.iter().all(|w| self.own.contains_key(&w.stamp)) {
            return Ok(());
        }
        self.make_first(first, id)?;
        // The numbers are gathered first: the meshes of the first design stay lent.
        let mut found: Vec<(String, Result<(Arc<Meshed>, f64), String>)> = Vec::new();
        {
            let study = first.study(id);
            let study = study.ok_or(AnalysisError::BadInput("the study"))?;
            let old = wanted(first, study, &self.source)?;
            for (k, w) in new.iter().enumerate() {
                if self.own.contains_key(&w.stamp) || found.iter().any(|f| f.0 == w.stamp) {
                    continue;
                }
                let own = old.get(k).filter(|_| old.len() == new.len());
                let made = match own {
                    Some(own) => self.brought(own, w),
                    None => Err(Unfollowed::Why("other bodies take part".into())),
                };
                let made = match made {
                    Ok(made) => Ok(made),
                    Err(Unfollowed::Stopped) => return Err(AnalysisError::Stopped),
                    Err(Unfollowed::Why(why)) => Err(why),
                };
                found.push((w.stamp.clone(), made));
            }
        }
        for (stamp, made) in found {
            let own = match made {
                Ok((mesh, kept)) => {
                    self.tell(MeshTold::Followed(kept));
                    Ok(mesh)
                }
                Err(why) => {
                    self.tell(MeshTold::New(why.clone()));
                    Err(why)
                }
            };
            self.own.insert(stamp, own);
        }
        Ok(())
    }

    /// The mesh of `old` for `new`, with the part of its quality it keeps.
    fn brought(&self, old: &Wanted, new: &Wanted) -> Result<(Arc<Meshed>, f64), Unfollowed> {
        let why = |s: &str| Unfollowed::Why(s.to_owned());
        let mesh = self.first.get(&old.stamp);
        let mesh = mesh.ok_or_else(|| why("the first design has no mesh"))?;
        if old.stamp == new.stamp {
            return Ok((mesh.clone(), 1.0));
        }
        if old.settings != new.settings {
            return Err(why("its mesh has other settings"));
        }
        let same = same_shape(old.shape, new.shape);
        let same = same.ok_or_else(|| why("it has other faces than the first design"))?;
        let solids = [&old.shape.solid, &new.shape.solid];
        let made = mesh.followed(
            solids[0],
            solids[1],
            &same,
            self.least,
            &progress::cancelled,
        );
        match made {
            Ok(made) => Ok((Arc::new(made.meshed), made.kept)),
            Err(AnalysisError::Stopped) => Err(Unfollowed::Stopped),
            Err(AnalysisError::Condition(text)) => Err(Unfollowed::Why(text)),
            Err(other) => Err(Unfollowed::Why(other.to_string())),
        }
    }
}

enum Unfollowed {
    Stopped,
    Why(String),
}

/// The analysis the first meshes are made for: as every design has it, with nothing
/// changed.
fn first_of(a: &Analysis, sizes: &[DesignSize], is_finer: bool, source: &Source) -> Analysis {
    let mut out = a.clone();
    one_size::hold(&mut out, sizes);
    if is_finer {
        make_finer(&mut out, source);
    }
    out
}

impl DesignBench {
    /// The same bench whose designs get the mesh of the first one, moved to their shape, as
    /// long as its worst element keeps `least` of its quality; `None`: each is meshed anew.
    pub fn following(self, least: Option<f64>) -> DesignBench {
        let following = least.map(|least| Following::new(least, self.as_it_was.clone()));
        DesignBench { following, ..self }
    }

    /// How the meshes of the last design came about, when they were to follow.
    pub fn mesh_told(&self) -> Option<&MeshTold> {
        self.following.as_ref()?.told()
    }

    /// Puts the meshes `studies` need beside the analysis under way, so that the run finds
    /// them made. One that cannot follow is left to the run.
    pub(super) fn bring_meshes(&mut self, studies: &[ItemId]) {
        let Some(following) = &mut self.following else {
            return;
        };
        let cx = &mut self.own.cx;
        let (Some(a), Some(source)) = (cx.doc.analysis(), &cx.analysis.source) else {
            return;
        };
        let first = first_of(
            &self.analysis,
            &self.sizes,
            self.is_finer,
            &following.source,
        );
        for id in studies {
            // A study made for this design alone goes by the one it is a copy of.
            let known = first.study(*id).is_some();
            let id = if known {
                Some(*id)
            } else {
                like(&first, a, *id)
            };
            let Some(id) = id else { continue };
            match following.follow([&first, a], source, id) {
                Ok(()) => {}
                Err(AnalysisError::Stopped) => return,
                Err(why) => following.tell(MeshTold::New(why.to_string())),
            }
        }
        let made = following.own.iter();
        let made = made.filter_map(|(stamp, m)| Some((stamp.clone(), m.as_ref().ok()?.clone())));
        cx.analysis.body_meshes.extend(made);
    }
}

/// A study of `first` on the same mesh as study `id` of `a`.
fn like(first: &Analysis, a: &Analysis, id: ItemId) -> Option<ItemId> {
    let own = a.study(id)?;
    let same = |s: &&Study| s.mesh == own.mesh && s.kind.is_on_sector() == own.kind.is_on_sector();
    first.studies.iter().find(same).map(|s| s.id)
}
