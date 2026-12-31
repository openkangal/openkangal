// SPDX-License-Identifier: AGPL-3.0-or-later
//! Picks that no longer find their face, edge or corner (docs/design/naming.md,
//! "Lost picks, mended"): which they are, where each lay, what it could be now,
//! and putting new ones in the place of all of them at once. Nothing is mended
//! without being asked.

use crate::body::{resolve_named, Body, Failure, Named};
use crate::build::{locate, Build};
use crate::doc::{Document, FeatureId};
use crate::links::LinkVisitor;
use crate::matching::{between, elements, faces_of, matched, only_like, ordered, Match, Verdict};
use crate::naming::{FaceName, Meet, Seen, SubName, SubRef};
use crate::picked::seen_now;
use crate::tree_ops::named;
use std::sync::Arc;

/// A pick that finds nothing, with all that was found out about it.
#[derive(Clone, Debug)]
pub struct LostPick {
    pub name: SubName,
    /// The features that refer to it.
    pub users: Vec<FeatureId>,
    /// What it was when it was picked, when its name says so.
    pub seen: Option<Seen>,
    pub verdict: Verdict,
    /// What it could be now, the likeliest first; the first is proposed when
    /// the verdict says so.
    pub near: Vec<SubName>,
}

impl LostPick {
    /// What takes its place unless somebody says otherwise.
    pub fn proposed(&self) -> Option<&SubName> {
        let sure = matches!(self.verdict, Verdict::Same | Verdict::Propose);
        self.near.first().filter(|_| sure)
    }
}

/// The faces, edges and corners a feature names.
#[derive(Default)]
struct Names(Vec<SubName>);

impl Names {
    fn add(&mut self, name: SubName) {
        if !self.0.contains(&name) {
            self.0.push(name);
        }
    }
}

impl LinkVisitor for Names {
    fn feature(&mut self, _: &mut FeatureId) {}

    fn face(&mut self, face: &mut FaceName) {
        self.add(SubName::Face(*face));
    }

    fn edge(&mut self, edge: &mut Meet) {
        self.add(SubName::Edge(edge.clone()));
    }

    fn vertex(&mut self, vertex: &mut Meet) {
        self.add(SubName::Vertex(vertex.clone()));
    }
}

fn makers(name: &SubName) -> Vec<FeatureId> {
    crate::doc::Reference::Sub(name.clone()).features()
}

/// A body of the part: which, and how it was.
type State = (FeatureId, Arc<Body>);

/// The bodies feature `id` may look its picks up in, its own first.
fn read_by(doc: &Document, build: &Build, id: FeatureId) -> Vec<State> {
    let own = doc.body_of(id);
    let mut all: Vec<State> = match build.sketch_inputs.iter().find(|s| s.0 == id) {
        Some((_, states)) => (states.iter())
            .filter_map(|s| Some((s.0, s.1.clone()?)))
            .collect(),
        None => (build.input(doc, Some(id)).into_iter())
            .map(|b| (own.unwrap_or(id), b))
            .collect(),
    };
    // Its own body holds later features by now; the others are read as they
    // are.
    let named = doc.feature(id).map(|f| f.kind.depends_on());
    for maker in named.unwrap_or_default() {
        let home = build.home(maker);
        if Some(home) == own || all.iter().any(|s| s.0 == home) {
            continue;
        }
        all.extend(build.body(home).map(|b| (home, b)));
    }
    all
}

impl Build {
    /// Keeps, for every feature that this update did not make as it should be,
    /// the bodies it was made on when that last went well: `old` is the update
    /// before this one, of the same document.
    pub fn remember_good(&mut self, doc: &Document, old: &Build) {
        let mut good = Vec::new();
        for f in &doc.state.features {
            let broken = |b: &Build| b.error(f.id).is_some() || b.not_updated.contains(&f.id);
            if !broken(&*self) {
                continue;
            }
            let on = match broken(old) {
                false => read_by(doc, old, f.id),
                true => {
                    let kept = old.last_good.iter().find(|g| g.0 == f.id);
                    kept.map(|g| g.1.clone()).unwrap_or_default()
                }
            };
            if !on.is_empty() {
                good.push((f.id, on));
            }
        }
        self.last_good = good;
    }
}

fn finds(doc: &Document, build: &Build, id: FeatureId, name: &SubName, on: &[State]) -> bool {
    let holds = |b: &State| match name {
        // An edge that was cut is found as its pieces.
        SubName::Edge(meet) => b.1.resolve_edge_pieces(meet).is_ok(),
        _ => b.1.resolve(name).is_ok(),
    };
    on.iter().any(holds) || locate(doc, build, None, Some(id), name).is_ok()
}

/// A lost pick, and where it is looked for.
struct Search {
    pick: LostPick,
    /// The body it lay on when it was last found, and which element it was.
    was: Option<(Arc<Body>, SubRef)>,
    now: Option<Arc<Body>>,
}

fn kind_of(name: &SubName) -> SubRef {
    match name {
        SubName::Face(_) => SubRef::Face(0),
        SubName::Edge(_) => SubRef::Edge(0),
        SubName::Vertex(_) => SubRef::Vertex(0),
    }
}

/// The element `name` stood for on the bodies `on`.
fn found_before(on: &[State], name: &SubName) -> Option<(FeatureId, Arc<Body>, SubRef)> {
    let on_body = |s: &State| {
        let by_looks = || only_like(&s.1.named(), name.seen()?, kind_of(name));
        let sub = s.1.resolve(name).ok().or_else(by_looks)?;
        Some((s.0, s.1.clone(), sub))
    };
    on.iter().find_map(on_body)
}

/// The picks that find nothing, of the features that the last update could not
/// make, or made with something left out, or did not reach. `sure`: how clear a
/// proposal must be ([`crate::matching::SURE`]).
pub fn lost_picks(doc: &Document, build: &Build, sure: f64) -> Vec<LostPick> {
    let mut lost: Vec<Search> = Vec::new();
    for f in &doc.state.features {
        let waits = build.not_updated.contains(&f.id);
        if !waits && build.error(f.id).is_none() {
            continue;
        }
        let mut names = Names::default();
        f.kind.clone().visit_links(&mut names);
        if names.0.is_empty() {
            continue;
        }
        let on = read_by(doc, build, f.id);
        for name in names.0 {
            if let Some(known) = lost.iter_mut().find(|l| l.pick.name == name) {
                known.pick.users.push(f.id);
                continue;
            }
            // What is not made yet is not lost.
            let made = |m: &FeatureId| !build.not_updated.contains(m) && !build.failed(*m);
            if !makers(&name).iter().all(made) || finds(doc, build, f.id, &name, &on) {
                continue;
            }
            let good = build.last_good.iter().find(|g| g.0 == f.id);
            let before = good.and_then(|g| found_before(&g.1, &name));
            // The same body as it is now; else that of what made it.
            let homes: Vec<FeatureId> = match &before {
                Some(b) => vec![b.0],
                None => makers(&name).iter().map(|&m| build.home(m)).collect(),
            };
            let here = on.iter().find(|s| homes.contains(&s.0)).or(on.first());
            let was = before.map(|b| (b.1, b.2));
            let looked = was.as_ref().and_then(|(b, sub)| seen_now(&b.named(), *sub));
            lost.push(Search {
                pick: LostPick {
                    seen: looked.or(name.seen().copied()),
                    name,
                    users: vec![f.id],
                    verdict: Verdict::Gone,
                    near: Vec::new(),
                },
                was,
                now: here.map(|s| s.1.clone()),
            });
        }
    }
    // Two versions of a body are compared once, for all that lay on it.
    let mut compared: Vec<(Arc<Body>, Arc<Body>, Vec<Match>)> = Vec::new();
    for search in &mut lost {
        let Some(now) = search.now.clone() else {
            continue;
        };
        let matches = search.was.as_ref().and_then(|(was, _)| {
            let same = |c: &&(Arc<Body>, Arc<Body>, Vec<Match>)| {
                Arc::ptr_eq(&c.0, was) && Arc::ptr_eq(&c.1, &now)
            };
            if let Some(known) = compared.iter().find(same) {
                return Some(known.2.clone());
            }
            let (old, new) = (faces_of(&was.named())?, faces_of(&now.named())?);
            let made = matched(&old, &new, sure);
            compared.push((was.clone(), now.clone(), made.clone()));
            Some(made)
        });
        propose(search, &now.named(), matches.as_deref(), sure);
    }
    let mut picks: Vec<LostPick> = lost.into_iter().map(|s| s.pick).collect();
    // No two are given the same new one without a question.
    let given: Vec<Option<SubName>> = picks.iter().map(|p| p.proposed().cloned()).collect();
    for pick in &mut picks {
        let own = pick.proposed().cloned();
        if own.is_some() && given.iter().filter(|g| **g == own).count() > 1 {
            pick.verdict = Verdict::Ask;
        }
    }
    picks
}

/// Looks for a lost pick on `now`. `matches`: what became of the faces of the
/// body it lay on.
fn propose(search: &mut Search, now: &Named, matches: Option<&[Match]>, sure: f64) {
    let pick = &mut search.pick;
    let Some(seen) = pick.seen else {
        return;
    };
    let kind = kind_of(&pick.name);
    let (verdict, near) = match (&search.was, matches, &pick.name) {
        (Some((_, SubRef::Face(f))), Some(all), SubName::Face(_)) => {
            let m = &all[*f];
            let near = ordered(m).into_iter().map(SubRef::Face).collect();
            (m.verdict, near)
        }
        (Some((was, sub)), Some(all), _) => {
            let faces = elements(&was.solid, kind).into_iter().find(|e| e.0 == *sub);
            let faces = faces.map(|e| e.1).unwrap_or_default();
            let faces: Vec<Option<usize>> = faces.iter().map(|&f| all[f].to).collect();
            between(now, &seen, kind, &faces, sure)
        }
        // Only its name is left: those of its faces that are still there.
        (_, _, SubName::Edge(meet) | SubName::Vertex(meet)) => {
            let there = |f: &FaceName| match resolve_named(now, &SubName::Face(*f), None) {
                Ok(SubRef::Face(f)) => Some(f),
                _ => None,
            };
            let faces: Vec<Option<usize>> = meet.faces.iter().map(there).collect();
            between(now, &seen, kind, &faces, sure)
        }
        (_, _, SubName::Face(_)) => between(now, &seen, kind, &[], sure),
    };
    pick.verdict = verdict;
    pick.near = near.into_iter().map(|sub| now.name_of(sub)).collect();
}

/// Puts new names in the place of old ones, all in one go: a new one that is
/// also an old one is not taken for it.
struct Mend<'a>(&'a [(SubName, SubName)]);

impl Mend<'_> {
    fn new_for(&self, old: &SubName) -> Option<&SubName> {
        self.0.iter().find(|p| p.0 == *old).map(|p| &p.1)
    }
}

impl LinkVisitor for Mend<'_> {
    fn feature(&mut self, _: &mut FeatureId) {}

    fn face(&mut self, face: &mut FaceName) {
        if let Some(SubName::Face(new)) = self.new_for(&SubName::Face(*face)) {
            *face = *new;
        }
    }

    fn edge(&mut self, edge: &mut Meet) {
        match self.new_for(&SubName::Edge(edge.clone())) {
            Some(SubName::Edge(new)) => *edge = new.clone(),
            _ => edge.each_face(&mut |face| self.face(face)),
        }
    }

    fn vertex(&mut self, vertex: &mut Meet) {
        match self.new_for(&SubName::Vertex(vertex.clone())) {
            Some(SubName::Vertex(new)) => *vertex = new.clone(),
            _ => vertex.each_face(&mut |face| self.face(face)),
        }
    }
}

impl Document {
    /// Gives every feature that names the first of a pair the second instead.
    /// Says which changed. Nothing changes when it is refused.
    pub fn mend_picks(&mut self, pairs: &[(SubName, SubName)]) -> Result<Vec<FeatureId>, Failure> {
        for (k, (old, new)) in pairs.iter().enumerate() {
            if std::mem::discriminant(old) != std::mem::discriminant(new) {
                return Err("err_mend_kind".into());
            }
            if pairs[..k].iter().any(|p| p.0 == *old) {
                return Err("err_mend_twice".into());
            }
        }
        let mut trial = self.without_history();
        let mut changed = Vec::new();
        for f in &mut trial.state.features {
            let before = f.kind.clone();
            f.kind.visit_links(&mut Mend(pairs));
            if f.kind != before {
                changed.push(f.id);
            }
        }
        // A pick on what a feature itself makes, or on what comes from it.
        for &id in &changed {
            let own = |m: FeatureId| m == id || trial.is_downstream(m, id);
            let kind = trial.feature(id).map(|f| f.kind.clone());
            if kind.is_some_and(|k| k.depends_on().into_iter().any(own)) {
                return Err(named(self, "err_mend_later", id));
            }
        }
        if changed.is_empty() {
            return Err("err_mend_nothing".into());
        }
        if !trial.update_order().1.is_empty() {
            return Err("err_replace_cycle".into());
        }
        if trial.check().is_err() {
            return Err("err_replace_body".into());
        }
        self.state = trial.state;
        Ok(changed)
    }
}
