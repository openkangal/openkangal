// SPDX-License-Identifier: AGPL-3.0-or-later
//! The solid of a body and the names of its faces, combined with the tools of
//! pads and pockets by the kernel booleans (docs/design/features.md).
//!
//! Names follow the boolean `History` (docs/design/booleans.md §12): a face
//! keeps the name of the input face it lies on (A's for merged faces, which
//! is the earlier feature), whether or not it was flipped or cut; the pieces
//! of one input face are told apart by `FaceName::piece`, numbered in a
//! geometric order ([`number_pieces`]). Edges and vertices are named by the
//! faces around them (naming.md), so they follow the face names.

mod all_names;

pub use all_names::AllNames;

use crate::doc::{Document, FeatureId};
use crate::i18n::{tr, Lang};
use crate::naming::{FaceName, Meet, Role, Seen, SubName, SubRef};
use crate::picked;
use glam::DVec3;
use kangal_kernel::boolean::{self, BooleanError, Operand, Operation};
use kangal_kernel::brep::{Solid, Surface};
use kangal_kernel::transform::Transform;

/// A solid with the name of every face, in order.
#[derive(Clone, Debug, PartialEq)]
pub struct Body {
    pub solid: Solid,
    pub faces: Vec<FaceName>,
    /// The names of faces that a boolean merged into a face of `solid` (a pad's
    /// front face coplanar with the base's front face): the face, and a name it
    /// also answers to. The face itself keeps the name of the earliest of them
    /// (`faces`); a reference to one of the others still resolves to it
    /// (docs/design/naming.md, "Merged faces"). Not stored: every update makes
    /// it again.
    pub merged: Vec<(usize, FaceName)>,
    /// Names of what lies on no face: the edges of a wire body
    /// (`SubRef::Edge`) and the vertices of a point body
    /// (`SubRef::Vertex`), each given by the feature that made it as a
    /// face is (docs/design/open-bodies.md, "Names in the core"). Edges and
    /// vertices are then named by the curves and points around them as
    /// they are by faces. Empty for solids and sheets. Not stored.
    pub lone: Vec<(SubRef, FaceName)>,
}

/// Why a feature failed: an i18n key, and details (the faces involved)
/// when there are any. Nothing in it is in words yet: the detail is made of
/// [`Word`]s that [`Failure::text`] writes out in the language asked for
/// (the session's), so a failure kept in the build or in a dialog is shown
/// in the language of the moment.
#[derive(Clone, Debug, PartialEq)]
pub struct Failure {
    pub key: &'static str,
    pub detail: Option<Detail>,
}

impl From<&'static str> for Failure {
    fn from(key: &'static str) -> Self {
        Failure { key, detail: None }
    }
}

/// Is `key` a warning, not a failure? A feature that was made and keeps its
/// result, with a note on what was left out or no longer applies (stale edits,
/// a deferred option), records the note under a `warn_` key: the tree and
/// Update Diagnosis show it as a warning, it never stops the update and never
/// opens the window by itself.
pub fn is_warning_key(key: &str) -> bool {
    key.starts_with("warn_")
}

impl Failure {
    /// Is this a warning (a `warn_` key, [`is_warning_key`])?
    pub fn is_warning(&self) -> bool {
        is_warning_key(self.key)
    }

    /// The message and its detail in `lang`: `The chamfer does not fit
    /// (Pad.1\EndCap.1; Pad.1\Side.2)`.
    pub fn text(&self, lang: Lang) -> String {
        let mut text = tr(lang, self.key).to_owned();
        // A detail of unnamed faces only (a probe's) says nothing: no "()".
        if let Some(detail) = self.detail.as_ref().map(|d| d.text(lang)) {
            if !detail.is_empty() {
                text += &format!(" ({detail})");
            }
        }
        text
    }
}

/// The references of a feature's list (a fillet's edges, a draft's faces,
/// a shell's removed faces) that did not resolve. As with an update
/// error for an edge not found, one lost reference does not drop the
/// others: the feature is made with those that resolve, and is reported
/// with a note naming the lost ones ([`Lost::note`]); only when every
/// reference is lost does it fail ([`Lost::failure`]; naming.md, "Lost
/// references").
#[derive(Clone, Debug, Default)]
pub struct Lost {
    key: Option<&'static str>,
    words: Vec<Detail>,
}

impl Lost {
    /// Reference `detail` (in words) did not resolve, for the reason `key`.
    pub fn add(&mut self, key: &'static str, detail: Detail) {
        self.key.get_or_insert(key);
        self.words.push(detail);
    }

    pub fn is_empty(&self) -> bool {
        self.words.is_empty()
    }

    /// The failure when nothing resolved: the first reason, every lost
    /// reference named.
    pub fn failure(self) -> Failure {
        Failure {
            key: self.key.unwrap_or("err_ref_missing"),
            detail: Some(Detail::join(self.words, "; ")),
        }
    }

    /// The note of a feature made without the lost references (`None`
    /// when none was lost).
    pub fn note(self) -> Option<Failure> {
        (!self.words.is_empty()).then(|| Failure {
            key: "err_ref_left_out",
            detail: Some(Detail::join(self.words, "; ")),
        })
    }
}

/// One part of a failure's detail, written out when shown.
#[derive(Clone, Debug, PartialEq)]
pub enum Word {
    /// A face: the feature that made it with its name (user data, not
    /// translated), its role, element and piece.
    Face {
        id: FeatureId,
        feature: String,
        role: Role,
        element: u32,
        piece: u32,
        /// A face of a pattern's copy: the copy's number and the feature
        /// (with its name) that made the original face.
        instance: Option<(u32, FeatureId, String)>,
    },
    /// A feature, by its name (user data).
    Feature { id: FeatureId, name: String },
    /// A sketch element: `element 3`.
    Element(u32),
    /// The kernel's own reason (`cone surface`), shown as it is: the kernel
    /// has no i18n, its reasons are developer English.
    Raw(String),
    /// What separates two words: ` / ` (the faces of an edge), `; ` (two
    /// faces or edges), `: ` (before a reason).
    Sep(&'static str),
    /// Why a formula that drives the feature fails (parameters.md), written
    /// out in the language of the moment.
    Formula(crate::params::expr::FormulaError),
    /// A message by its i18n key, written out in the language of the
    /// moment (the reason inside another one: why a pattern left out a copy
    /// of a dress-up).
    Key(&'static str),
}

/// The detail of a failure: words written one after the other.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Detail(pub Vec<Word>);

impl Detail {
    pub fn raw(text: impl Into<String>) -> Detail {
        Detail(vec![Word::Raw(text.into())])
    }

    /// The groups one after the other, `sep` between two. An empty group (a face
    /// of a solid without names, such as the probe of Up to next) is left out
    /// with its separator ("(; EdgeFillet.2\Fillet.1)").
    pub fn join(groups: impl IntoIterator<Item = Detail>, sep: &'static str) -> Detail {
        let mut words = Vec::new();
        for group in groups.into_iter().filter(|g| !g.0.is_empty()) {
            if !words.is_empty() {
                words.push(Word::Sep(sep));
            }
            words.extend(group.0);
        }
        Detail(words)
    }

    /// This detail, then `: ` and the kernel's reason.
    pub fn because(mut self, reason: &str) -> Detail {
        self.0.push(Word::Sep(": "));
        self.0.push(Word::Raw(reason.to_owned()));
        self
    }

    /// This detail, then `: ` and a reason by its text key (a detail of
    /// nothing gives the reason alone).
    pub fn because_key(mut self, key: &'static str) -> Detail {
        if !self.0.is_empty() {
            self.0.push(Word::Sep(": "));
        }
        self.0.push(Word::Key(key));
        self
    }

    /// The detail in words, in `lang`.
    pub fn text(&self, lang: Lang) -> String {
        let mut text = String::new();
        for word in &self.0 {
            match word {
                Word::Face {
                    feature,
                    role,
                    element,
                    piece,
                    instance,
                    ..
                } => {
                    let instance = instance
                        .as_ref()
                        .map(|(number, _, of)| (*number, of.as_str()));
                    text += &face_label(lang, feature, *role, *element, *piece, instance);
                }
                Word::Element(id) => text += &format!("{} {id}", tr(lang, "face_element")),
                Word::Feature { name, .. } => text += name,
                Word::Raw(raw) => text += raw,
                Word::Sep(sep) => text += sep,
                Word::Formula(e) => text += &e.text(lang),
                Word::Key(key) => text += tr(lang, key),
            }
        }
        text
    }
}

/// The i18n key of a face role as shown to the user (`Side`, `StartCap`).
/// The stable names of the roles (file format, MCP) are in `naming::Role`.
pub fn role_key(role: Role) -> &'static str {
    match role {
        Role::StartCap => "role_start_cap",
        Role::EndCap => "role_end_cap",
        Role::Side => "role_side",
        Role::Chamfer => "role_chamfer",
        Role::Corner => "role_corner",
        Role::Fillet => "role_fillet",
        Role::FilletCorner => "role_fillet_corner",
        Role::OtherSide => "role_other_side",
        Role::Extracted => "role_extracted",
        Role::Imported => "role_imported",
        Role::Bend => "role_bend",
        Role::Facet => "role_facet",
    }
}

/// A face by its name, as a face box shows it and as messages give it:
/// `Shaft.1\Side.4`, `Pad.1\Side.2[1]` for a piece of a split face, with
/// `(instance 3 of Pad.1)` for a face of a pattern's copy and `(inner wall
/// of Pad.1)` for the inner wall a shell made from a face of `Pad.1`
///  (instance 1, [`crate::shell::inner_name`]). The same face is
/// `Face(Shaft.1:Side.4)` over MCP.
pub fn face_label(
    lang: Lang,
    feature: &str,
    role: Role,
    element: u32,
    piece: u32,
    instance: Option<(u32, &str)>,
) -> String {
    let piece = if piece > 0 {
        format!("[{piece}]")
    } else {
        String::new()
    };
    let instance = instance.map_or_else(String::new, |(number, of)| {
        let words = if number == 1 {
            tr(lang, "face_inner_wall").replacen("{}", of, 1)
        } else {
            tr(lang, "face_instance")
                .replacen("{}", &number.to_string(), 1)
                .replacen("{}", of, 1)
        };
        format!(" ({words})")
    });
    format!(
        "{feature}\\{}.{element}{piece}{instance}",
        tr(lang, role_key(role))
    )
}

/// The reason of a boolean failure in the user's words: the text key of a short
/// phrase, without the kernel's face and edge numbers (`face 25 of A` means
/// nothing to the user; the caller names the faces or edges involved) and
/// without its inner wording ("inconsistent classification"), which goes to the
/// diagnostics log with the refusal (diagnostics.md).
pub fn boolean_reason(e: &BooleanError) -> &'static str {
    match e {
        BooleanError::EdgeFace { .. } | BooleanError::FaceFace { .. } => "w_bool_undecided",
        BooleanError::Unsupported { .. } => "w_bool_unsupported",
        BooleanError::Imprint { .. } | BooleanError::Classification { .. } => "w_bool_missed",
        BooleanError::Touching { .. } => "w_bool_touch",
        BooleanError::InvalidInput { .. } => "w_bool_input",
        BooleanError::Assembly { .. } | BooleanError::InvalidResult(_) => "w_bool_result",
        // Variants the kernel may add later still give a reason.
        #[allow(unreachable_patterns)]
        _ => "w_bool_result",
    }
}

impl Detail {
    /// The detail with the feature names of `doc` as they are now: a
    /// failure kept in the update cache was written with the names of its
    /// time, and a rename does not run the feature again (features.md §15).
    pub fn with_names(mut self, doc: &Document) -> Detail {
        let name = |id: FeatureId, old: &mut String| {
            if let Some(f) = doc.feature(id) {
                if f.name != *old {
                    *old = f.name.clone();
                }
            }
        };
        for word in &mut self.0 {
            match word {
                Word::Face {
                    id,
                    feature,
                    instance,
                    ..
                } => {
                    name(*id, feature);
                    if let Some((_, of, of_name)) = instance {
                        name(*of, of_name);
                    }
                }
                Word::Feature { id, name: n } => name(*id, n),
                _ => {}
            }
        }
        self
    }
}

impl Body {
    /// A body whose faces merged nothing (a tool, a first feature).
    pub fn new(solid: Solid, faces: Vec<FaceName>) -> Body {
        Body {
            solid,
            faces,
            merged: Vec::new(),
            lone: Vec::new(),
        }
    }

    /// A wire or point body whose edges or vertices carry `lone` names
    /// ([`Body::lone`]).
    pub fn with_lone(solid: Solid, lone: Vec<(SubRef, FaceName)>) -> Body {
        Body {
            solid,
            faces: Vec::new(),
            merged: Vec::new(),
            lone,
        }
    }

    /// The face called `name`: exactly one, or an i18n key saying why not
    /// (see [`resolve_named`] for pieces of split faces).
    pub fn resolve_face(&self, name: &FaceName) -> Result<usize, &'static str> {
        self.resolve_face_near(name, None)
    }

    /// [`Body::resolve_face`], choosing among the pieces of a split face by
    /// where the reference is expected ([`Near`]).
    pub fn resolve_face_near(
        &self,
        name: &FaceName,
        near: Option<Near>,
    ) -> Result<usize, &'static str> {
        match self.resolve_near(&SubName::Face(*name), near)? {
            SubRef::Face(f) => Ok(f),
            _ => unreachable!("a face name resolves to a face"),
        }
    }

    /// The face, edge or vertex called `name` (named as `build::Shape`
    /// names them): exactly one, or an i18n key saying why not.
    pub fn resolve(&self, name: &SubName) -> Result<SubRef, &'static str> {
        self.resolve_near(name, None)
    }

    /// [`Body::resolve`] with where the reference is expected ([`Near`]).
    pub fn resolve_near(&self, name: &SubName, near: Option<Near>) -> Result<SubRef, &'static str> {
        resolve_named(&self.named(), name, near)
    }

    /// The edges a dress-up's edge reference stands for: the edge, or all
    /// its pieces when a cut split it ([`resolve_edge_pieces`]).
    pub fn resolve_edge_pieces(&self, name: &Meet) -> Result<Vec<usize>, &'static str> {
        resolve_edge_pieces(&self.named(), name)
    }

    /// The body's names, for [`resolve_named`] and [`Named::name_of`].
    pub fn named(&self) -> Named<'_> {
        Named {
            solid: &self.solid,
            faces: &self.faces,
            merged: &self.merged,
            lone: &self.lone,
            moved: None,
        }
    }

    /// The name of edge `e`, numbered when other edges lie between the
    /// same faces.
    pub fn edge_name(&self, e: usize) -> SubName {
        self.named().name_of(SubRef::Edge(e))
    }

    /// The name of vertex `v`, numbered as [`Body::edge_name`].
    pub fn vertex_name(&self, v: usize) -> SubName {
        self.named().name_of(SubRef::Vertex(v))
    }
}

/// How two names are compared.
#[derive(Clone, Copy, PartialEq, Eq)]
enum By {
    /// With their numbers.
    Number,
    /// Without the numbers of pieces.
    Whole,
    /// Without any number ([`FaceName::is_kin`]).
    Kin,
}

impl By {
    /// How the elements a name may stand for are found: one that says what
    /// it was needs no number.
    fn of(seen: &Option<Seen>) -> By {
        match seen {
            Some(_) => By::Kin,
            None => By::Whole,
        }
    }
}

/// A solid with its face names, as names are resolved and given: a
/// [`Body`]'s or a displayed `build::Shape`'s.
#[derive(Clone, Copy)]
pub struct Named<'a> {
    pub solid: &'a Solid,
    pub faces: &'a [FaceName],
    /// Names faces also answer to ([`Body::merged`]).
    pub merged: &'a [(usize, FaceName)],
    /// Names of edges and vertices on no face ([`Body::lone`]).
    pub lone: &'a [(SubRef, FaceName)],
    /// Where the solid was moved to from its place in the part, in a
    /// product.
    pub moved: Option<&'a Transform>,
}

impl Named<'_> {
    /// The name that carrier `i` of an edge or vertex has: face `i`, or for
    /// `i` past the faces, the lone curve or point `i - faces.len()`.
    fn carrier(&self, i: usize) -> FaceName {
        match i.checked_sub(self.faces.len()) {
            Some(j) => self.lone[j].1,
            None => self.faces[i],
        }
    }

    /// For every edge, the faces it lies on (each use once: a seam edge
    /// lists its face twice), in one pass over the faces; an edge on no
    /// face lies on its lone name (a carrier past the faces).
    fn edge_faces(&self) -> Vec<Vec<usize>> {
        let mut out = vec![Vec::new(); self.solid.edges.len()];
        for (f, face) in self.solid.faces.iter().enumerate() {
            for ce in face.loops.iter().flatten() {
                out[ce.edge].push(f);
            }
        }
        for (j, (sub, _)) in self.lone.iter().enumerate() {
            if let SubRef::Edge(e) = *sub {
                if e < out.len() {
                    out[e].push(self.faces.len() + j);
                }
            }
        }
        out
    }

    /// For every vertex, the faces that touch it, each once; for a wire
    /// or point body, the lone curves and points there.
    fn vertex_faces(&self) -> Vec<Vec<usize>> {
        let mut out: Vec<Vec<usize>> = vec![Vec::new(); self.solid.vertices.len()];
        for (f, face) in self.solid.faces.iter().enumerate() {
            for ce in face.loops.iter().flatten() {
                let edge = &self.solid.edges[ce.edge];
                for v in [edge.start, edge.end] {
                    if !out[v].contains(&f) {
                        out[v].push(f);
                    }
                }
            }
        }
        for (j, (sub, _)) in self.lone.iter().enumerate() {
            let at = self.faces.len() + j;
            let vertices = match *sub {
                SubRef::Edge(e) => match self.solid.edges.get(e) {
                    Some(edge) => vec![edge.start, edge.end],
                    None => Vec::new(),
                },
                SubRef::Vertex(v) => vec![v],
                SubRef::Face(_) => Vec::new(),
            };
            for v in vertices {
                if v < out.len() && !out[v].contains(&at) {
                    out[v].push(at);
                }
            }
        }
        out
    }

    /// The faces around every edge (`edges`) or vertex, as sorted face ids.
    fn around_all(&self, edges: bool) -> Vec<Vec<usize>> {
        let mut all = if edges {
            self.edge_faces()
        } else {
            self.vertex_faces()
        };
        for faces in &mut all {
            faces.sort_unstable();
        }
        all
    }

    /// Where an edge or vertex is, for numbering several between the same
    /// faces: an edge's middle, a vertex's position.
    fn spot(&self, sub: SubRef) -> DVec3 {
        match sub {
            SubRef::Edge(e) => {
                let edge = &self.solid.edges[e];
                edge.eval(0.5 * (edge.t0 + edge.t1))
            }
            SubRef::Vertex(v) => self.solid.vertices[v],
            SubRef::Face(f) => face_center(self.solid, f),
        }
    }

    /// The name of a face, edge or vertex. An edge (vertex) gets `k` 1, 2,
    /// ... when other edges (vertices) lie between the same faces, in the
    /// geometric order of [`geometric_order`] ([`Meet`]).
    pub fn name_of(&self, sub: SubRef) -> SubName {
        let (edges, i) = match sub {
            SubRef::Face(f) => return SubName::Face(self.picked_face(f)),
            SubRef::Edge(e) => (true, e),
            SubRef::Vertex(v) => (false, v),
        };
        let all = self.around_all(edges);
        let faces = self.around_related(&all[i], &all[i]);
        let twins: Vec<usize> = (0..all.len()).filter(|&j| all[j] == all[i]).collect();
        let make = |j: usize| match edges {
            true => SubRef::Edge(j),
            false => SubRef::Vertex(j),
        };
        let k = if twins.len() > 1 {
            let spots: Vec<DVec3> = twins.iter().map(|&j| self.spot(make(j))).collect();
            let order = geometric_order(&spots);
            let at = twins.iter().position(|&j| j == i).expect("among its twins");
            1 + order.iter().position(|&o| o == at).expect("ordered") as u32
        } else {
            0
        };
        let mut meet = Meet::nth(faces, k);
        let kin = (0..all.len()).filter(|&j| self.pairs(&all[j], &meet.faces, false, By::Kin));
        let kin: Vec<SubRef> = kin.map(make).collect();
        // Where it lay is told when it is lost (`lost_picks`); it is found by
        // it only when a number tells it apart ([`Meet::seen_by_number`]).
        meet.seen = picked::describe(self, sub, &kin, 0);
        if let (SubRef::Vertex(_), [_], Some(seen)) = (sub, &kin[..], &mut meet.seen) {
            seen.size = self.room_of_corner(i);
        }
        if edges {
            SubName::Edge(meet.with_ends(self.ends_of(i, &all[i])))
        } else {
            SubName::Vertex(meet)
        }
    }

    /// How far corner `v` lies from the nearest other one, to a nanometre.
    fn room_of_corner(&self, v: usize) -> f64 {
        let at = self.solid.vertices[v];
        let others = self.solid.vertices.iter().enumerate();
        let far = others.filter(|(w, _)| *w != v).map(|(_, p)| p.distance(at));
        let far = far.filter(|d| d.is_finite()).min_by(f64::total_cmp);
        (far.unwrap_or(0.0) * 1e6).round() / 1e6
    }

    /// The name of face `f`, with what it is now ([`FaceName::seen`]).
    fn picked_face(&self, f: usize) -> FaceName {
        let name = self.faces[f];
        let kin = (0..self.faces.len()).filter(|&g| self.faces[g].is_kin(&name));
        let kin: Vec<SubRef> = kin.map(SubRef::Face).collect();
        let made = self.of_one_make(&name).len() as u32;
        let seen = picked::describe(self, SubRef::Face(f), &kin, made);
        FaceName { seen, ..name }
    }

    /// The faces made as `name` was ([`FaceName::is_of_one_make`]).
    pub(crate) fn of_one_make(&self, name: &FaceName) -> Vec<SubRef> {
        let made = (0..self.faces.len()).filter(|&f| self.faces[f].is_of_one_make(name));
        made.map(SubRef::Face).collect()
    }

    /// Does face `f` answer to `name` (its own name, or one merged into
    /// it when `aliases`)?
    fn answers(&self, f: usize, name: &FaceName, aliases: bool, by: By) -> bool {
        let same = |a: &FaceName| match by {
            By::Number => a == name,
            By::Whole => a.whole() == name.whole(),
            By::Kin => a.is_kin(name),
        };
        same(&self.carrier(f)) || (aliases && self.merged.iter().any(|(g, a)| *g == f && same(a)))
    }

    /// Can the faces `here` (ids) be paired one to one with `names`, each
    /// face answering to its name?
    fn pairs(&self, here: &[usize], names: &[FaceName], aliases: bool, by: By) -> bool {
        here.len() == names.len() && self.covers(here, names, aliases, by)
    }

    /// Can every name of `names` be given a face of its own among `here`
    /// (faces left over allowed)?
    fn covers(&self, here: &[usize], names: &[FaceName], aliases: bool, by: By) -> bool {
        fn go(
            n: &Named,
            here: &[usize],
            names: &[FaceName],
            used: &mut Vec<bool>,
            aliases: bool,
            by: By,
        ) -> bool {
            let Some((first, rest)) = names.split_first() else {
                return true;
            };
            for (i, &f) in here.iter().enumerate() {
                if !used[i] && n.answers(f, first, aliases, by) {
                    used[i] = true;
                    if go(n, here, rest, used, aliases, by) {
                        return true;
                    }
                    used[i] = false;
                }
            }
            false
        }
        names.len() <= here.len()
            && go(self, here, names, &mut vec![false; here.len()], aliases, by)
    }
}

/// Where a reference is expected to lie: for a candidate face, edge or
/// vertex of `solid`, points in space that the right candidate contains or
/// lies nearest to (a sketch's own geometry on the candidate's plane, the
/// last position of a projected element). Used only to choose among the
/// pieces of a split face, or among edges and vertices whose faces differ
/// only in piece numbers (docs/design/naming.md, "Pieces of split faces").
pub type Near<'a> = &'a dyn Fn(&Solid, SubRef) -> Vec<DVec3>;

impl Named<'_> {
    /// The name carrier `f` gives an edge or vertex that also lies on the
    /// carriers `kin`: its own name, unless a boolean merged it with a face of
    /// the same feature (and pattern instance) as one of `kin` and its own name
    /// is of none of them; then that merged face's name. The top edge of a fin
    /// whose side merged with the coplanar side of the base is named by the
    /// fin's side, not the base's: it keeps its name when the fin moves away
    /// from the base's side (a pattern's count changes) and the faces part
    /// again (naming.md, "Faces merged into others").
    fn related_name(&self, f: usize, kin: &[usize]) -> FaceName {
        let own = self.carrier(f);
        if f >= self.faces.len() {
            return own;
        }
        let related = |a: &FaceName| {
            kin.iter().filter(|&&g| g != f).any(|&g| {
                let b = self.carrier(g);
                b.feature == a.feature && b.instance == a.instance
            })
        };
        if related(&own) {
            return own;
        }
        let mut merged: Vec<FaceName> = self
            .merged
            .iter()
            .filter(|(g, _)| *g == f)
            .map(|(_, n)| *n)
            .collect();
        merged.sort();
        merged.into_iter().find(related).unwrap_or(own)
    }

    /// The faces (or lone curves and points) `ids` an edge or vertex lies
    /// on, by name ([`Named::related_name`] among `kin`), sorted.
    fn around_related(&self, ids: &[usize], kin: &[usize]) -> Vec<FaceName> {
        let mut names: Vec<FaceName> = ids.iter().map(|&f| self.related_name(f, kin)).collect();
        names.sort();
        names
    }

    /// The ends of edge `e` lying on the faces `faces` (ids): at each of
    /// its vertices, the names of the other faces there ([`Meet::ends`]).
    /// Empty for a closed edge or one with a vertex where no other face
    /// meets it.
    fn ends_of(&self, e: usize, faces: &[usize]) -> Vec<Vec<FaceName>> {
        self.ends_among(e, faces, &self.vertex_faces())
    }

    /// [`Named::ends_of`] with the faces at every vertex
    /// ([`Named::vertex_faces`]), found once for many edges.
    fn ends_among(&self, e: usize, faces: &[usize], at: &[Vec<usize>]) -> Vec<Vec<FaceName>> {
        let edge = &self.solid.edges[e];
        if edge.start == edge.end {
            return Vec::new();
        }
        let mut ends = Vec::with_capacity(2);
        for v in [edge.start, edge.end] {
            let others: Vec<usize> = at[v]
                .iter()
                .copied()
                .filter(|f| !faces.contains(f))
                .collect();
            if others.is_empty() {
                return Vec::new();
            }
            let kin: Vec<usize> = faces.iter().chain(&others).copied().collect();
            ends.push(self.around_related(&others, &kin));
        }
        ends.sort();
        ends
    }

    /// Do the faces `at` around a vertex end an edge on the faces `faces`
    /// where the faces `end` meet it ([`Meet::ends`])? Piece numbers and
    /// merged names allowed.
    fn ends_at(&self, at: &[usize], faces: &[usize], end: &[FaceName]) -> bool {
        let others: Vec<usize> = at.iter().copied().filter(|f| !faces.contains(f)).collect();
        self.covers(&others, end, true, By::Whole)
    }
}

/// How far the points of `near` lie from a candidate: the sum of their
/// distances. `None` when there are no points or one cannot be measured.
fn distance_to(solid: &Solid, sub: SubRef, points: &[DVec3]) -> Option<f64> {
    use kangal_kernel::measure::{closest, Target};
    if points.is_empty() {
        return None;
    }
    let target = match sub {
        SubRef::Face(face) => Target::Face { solid, face },
        SubRef::Edge(e) => {
            let edge = &solid.edges[e];
            Target::Curve {
                curve: edge.curve.clone(),
                range: [edge.t0, edge.t1],
            }
        }
        SubRef::Vertex(v) => Target::Point(solid.vertices[v]),
    };
    let mut sum = 0.0;
    for p in points {
        sum += closest(&Target::Point(*p), &target)?.distance;
    }
    Some(sum)
}

/// One candidate of a name: the element, whether it carries the name with
/// its piece numbers, and its number among the elements between the same
/// faces (`Meet::k`, 0 for a face or a single one).
#[derive(Clone, Copy)]
struct Candidate {
    sub: SubRef,
    exact: bool,
    k: u32,
}

/// The face, edge or vertex of `named` called `name`: exactly one, or an
/// i18n key saying why not.
///
/// Piece numbers are a geometric order, not an identity: they change when
/// the face is split in more or fewer pieces (a pattern's instance count
/// changes, the feature that split it is deactivated). So a name is matched
/// first without its piece numbers:
///
/// - one candidate: that one, whatever its piece numbers (a face that is no
///   longer split resolves to the whole face);
/// - several: the one `near` says the reference lies on (the candidate that
///   contains, or lies nearest to, its points), the exactly named one on a
///   tie; without `near`, the exactly named one, and among several exactly
///   named edges or vertices (between the same faces) the one numbered as
///   the name's `k`.
///
/// A name that says what the element was when it was picked
/// ([`FaceName::seen`], [`Meet::seen`]) is found by that, and by its number
/// only while that still means the same ([`crate::picked`]).
///
/// Only when no element carries the name does a face that a boolean merged it
/// into answer for it ([`Body::merged`]), by the same rules.
pub fn resolve_named(
    named: &Named,
    name: &SubName,
    near: Option<Near>,
) -> Result<SubRef, &'static str> {
    match resolve_in(named, name, near, false) {
        Err("err_ref_missing") if !named.merged.is_empty() => resolve_in(named, name, near, true),
        other => other,
    }
}

/// [`resolve_named`] with or without the names merged faces answer to.
fn resolve_in(
    named: &Named,
    name: &SubName,
    near: Option<Near>,
    aliases: bool,
) -> Result<SubRef, &'static str> {
    let (candidates, k) = match name {
        SubName::Face(face) => (
            (0..named.faces.len())
                .filter(|&f| named.answers(f, face, aliases, By::of(&face.seen)))
                .map(|f| Candidate {
                    sub: SubRef::Face(f),
                    exact: named.answers(f, face, aliases, By::Number),
                    k: 0,
                })
                .collect::<Vec<_>>(),
            0,
        ),
        SubName::Edge(meet) | SubName::Vertex(meet) => {
            let edges = matches!(name, SubName::Edge(_));
            let by_number = meet.seen_by_number();
            let all = named.around_all(edges);
            let make = |i: usize| {
                if edges {
                    SubRef::Edge(i)
                } else {
                    SubRef::Vertex(i)
                }
            };
            let found: Vec<usize> = (0..all.len())
                .filter(|&i| named.pairs(&all[i], &meet.faces, aliases, By::of(&by_number)))
                .collect();
            // Of several edges, the only one that stops where the name's
            // ends say ([`Meet::ends`]).
            if edges && found.len() > 1 && !meet.is_only_numbered() {
                if let [one] = named.whole_edges(&found, &all, meet)[..] {
                    return Ok(SubRef::Edge(one));
                }
            }
            // Number the candidates between the same faces as names do.
            let mut candidates = Vec::with_capacity(found.len());
            for &i in &found {
                let exact = named.pairs(&all[i], &meet.faces, aliases, By::Number);
                let own = |j: &usize| exact && all[*j] == all[i];
                let twins: Vec<usize> = (0..all.len()).filter(own).collect();
                let k = if twins.len() > 1 {
                    let spots: Vec<DVec3> = twins.iter().map(|&j| named.spot(make(j))).collect();
                    let order = geometric_order(&spots);
                    let at = twins.iter().position(|&j| j == i).expect("among its twins");
                    1 + order.iter().position(|&o| o == at).expect("ordered") as u32
                } else {
                    0
                };
                candidates.push(Candidate {
                    sub: make(i),
                    exact,
                    k,
                });
            }
            (candidates, meet.k)
        }
    };
    let by_place = |seen: &Seen| {
        let all: Vec<SubRef> = candidates.iter().map(|c| c.sub).collect();
        let mut exact = candidates.iter().filter(|c| c.exact && c.k == k);
        let numbered = match (exact.next(), exact.next()) {
            (Some(c), None) => Some(c.sub),
            _ => None,
        };
        picked::follow(named, seen, &all, numbered, name.is_only_numbered())
    };
    let was_whole = match (name, &candidates[..]) {
        (SubName::Face(face), [first, ..]) if face.was_whole() => {
            if let Some(sub) = picked::renumbered(named, face, first.sub) {
                return Ok(sub);
            }
            true
        }
        _ => false,
    };
    let seen = match name {
        SubName::Face(face) => face.seen,
        SubName::Edge(meet) | SubName::Vertex(meet) => meet.seen_by_number(),
    };
    match seen
        .as_ref()
        .filter(|_| !candidates.is_empty())
        .map(by_place)
    {
        // Where the reference lies now says more than where it lay, and than
        // which of the pieces of a whole face comes first.
        Some(found) if near.is_none() || (found.is_ok() && !was_whole) => found,
        _ => choose(named.solid, &candidates, k, near),
    }
}

/// The edges of `named` an edge reference of a dress-up stands for: the
/// edge called `name`, or, when a later cut split it, all its pieces
/// (a fillet or chamfer takes every piece of an edge that was split).
///
/// The pieces are found by the name's ends ([`Meet::ends`]): the edges between
/// the named faces (piece numbers and merged names allowed) that lie on one
/// line or circle between a vertex where the faces of one end meet it and a
/// vertex where those of the other end do. An edge that still stops at both
/// ends is the edge itself, whatever its pieces are numbered now (a fin's top
/// edge notched by a hole that moved under it is filleted on both sides of the
/// notch). A name without ends, or one whose ends are not found, resolves as
/// [`resolve_named`] does.
pub fn resolve_edge_pieces(named: &Named, name: &Meet) -> Result<Vec<usize>, &'static str> {
    let edge = |sub: SubRef| match sub {
        SubRef::Edge(e) => e,
        _ => unreachable!("an edge name resolves to an edge"),
    };
    let single = || resolve_named(named, &SubName::Edge(name.clone()), None).map(|s| vec![edge(s)]);
    if name.ends.len() != 2 || name.is_only_numbered() {
        return single();
    }
    let all = named.around_all(true);
    let by_number = name.seen_by_number();
    for aliases in [false, true] {
        let found: Vec<usize> = (0..all.len())
            .filter(|&i| named.pairs(&all[i], &name.faces, aliases, By::of(&by_number)))
            .collect();
        if found.is_empty() {
            continue;
        }
        if let [one] = named.whole_edges(&found, &all, name)[..] {
            return Ok(vec![one]);
        }
        if let Some(span) = named.span(&found, &all, name) {
            return Ok(span);
        }
        break;
    }
    single()
}

impl Named<'_> {
    /// The vertices of edge `e` where faces `end` meet it.
    fn ends_where(
        &self,
        at: &[Vec<usize>],
        e: usize,
        faces: &[usize],
        end: &[FaceName],
    ) -> Vec<usize> {
        let edge = &self.solid.edges[e];
        let mut out = Vec::new();
        for v in [edge.start, edge.end] {
            if !out.contains(&v) && self.ends_at(&at[v], faces, end) {
                out.push(v);
            }
        }
        out
    }

    /// Of the edges `found` (with the faces `all` around every edge), those
    /// that stop at both ends of `name`, one end at each vertex.
    fn whole_edges(&self, found: &[usize], all: &[Vec<usize>], name: &Meet) -> Vec<usize> {
        let [first, second] = &name.ends[..] else {
            return Vec::new();
        };
        let at = self.vertex_faces();
        found
            .iter()
            .copied()
            .filter(|&e| {
                let edge = &self.solid.edges[e];
                let (a, b) = (edge.start, edge.end);
                let m = |v: usize, end: &[FaceName]| self.ends_at(&at[v], &all[e], end);
                a != b && ((m(a, first) && m(b, second)) || (m(a, second) && m(b, first)))
            })
            .collect()
    }

    /// The pieces of an edge called `name` that a cut split: the edges of
    /// `found` on one line or circle between a vertex at one of the
    /// name's ends and a vertex at the other (see [`resolve_edge_pieces`]).
    /// `None` unless exactly one such run is found.
    fn span(&self, found: &[usize], all: &[Vec<usize>], name: &Meet) -> Option<Vec<usize>> {
        let [first, second] = &name.ends[..] else {
            return None;
        };
        let at = self.vertex_faces();
        let mut runs: Vec<Vec<usize>> = Vec::new();
        for &a in found {
            for va in self.ends_where(&at, a, &all[a], first) {
                let Some(along) = Along::new(self.solid, a, va) else {
                    continue;
                };
                for &b in found {
                    for vb in self.ends_where(&at, b, &all[b], second) {
                        if vb == va {
                            continue;
                        }
                        let p = self.solid.vertices[vb];
                        let Some(stop) = along.at(p) else {
                            continue;
                        };
                        let mut run: Vec<usize> = found
                            .iter()
                            .copied()
                            .filter(|&c| {
                                let edge = &self.solid.edges[c];
                                let ends = [
                                    self.solid.vertices[edge.start],
                                    self.solid.vertices[edge.end],
                                ];
                                ends.iter().all(|&q| along.at(q).is_some())
                                    && along
                                        .at(self.spot(SubRef::Edge(c)))
                                        .is_some_and(|s| s > along.slack && s < stop - along.slack)
                            })
                            .collect();
                        run.sort_unstable();
                        if run.contains(&a) && run.contains(&b) && !runs.contains(&run) {
                            runs.push(run);
                        }
                    }
                }
            }
        }
        match runs.len() {
            1 => runs.pop(),
            _ => None,
        }
    }
}

/// The angle of `p` around circle `c`, from its `x` axis.
fn angle_on(c: &kangal_kernel::curve::Circle, p: DVec3) -> f64 {
    let d = p - c.center;
    d.dot(c.y).atan2(d.dot(c.x))
}

/// Where points lie along the line or circle of an edge, measured from one
/// of its vertices into the edge: a distance along a line, an angle around
/// a circle. Other curves are not followed.
struct Along {
    curve: kangal_kernel::curve::Curve,
    from: DVec3,
    sense: f64,
    /// How far off the curve a point may be, and how close to an end a
    /// piece's middle (a length, or an angle on a circle).
    tol: f64,
    slack: f64,
}

impl Along {
    /// Along edge `e` of `solid` from its vertex `v`.
    fn new(solid: &Solid, e: usize, v: usize) -> Option<Along> {
        use kangal_kernel::curve::Curve;
        let edge = &solid.edges[e];
        let from = solid.vertices[v];
        let toward = edge.eval(0.5 * (edge.t0 + edge.t1));
        let tol = 10.0 * kangal_kernel::tol::LINEAR * (1.0 + from.length());
        let mut along = Along {
            curve: edge.curve.clone(),
            from,
            sense: 1.0,
            tol,
            slack: tol,
        };
        match &edge.curve {
            Curve::Line(l) => {
                along.sense = if (toward - from).dot(l.dir) >= 0.0 {
                    1.0
                } else {
                    -1.0
                };
            }
            Curve::Circle(c) => {
                let turn =
                    (angle_on(c, toward) - angle_on(c, from)).rem_euclid(std::f64::consts::TAU);
                along.sense = if turn <= std::f64::consts::PI {
                    1.0
                } else {
                    -1.0
                };
                along.slack = tol / c.radius.max(tol);
            }
            _ => return None,
        }
        Some(along)
    }

    /// How far along `p` lies, or `None` when it is off the curve.
    fn at(&self, p: DVec3) -> Option<f64> {
        use kangal_kernel::curve::Curve;
        match &self.curve {
            Curve::Line(l) => {
                let u = l.dir.normalize_or_zero();
                let d = p - self.from;
                let s = d.dot(u);
                ((d - u * s).length() <= self.tol).then_some(self.sense * s)
            }
            Curve::Circle(c) => {
                let d = p - c.center;
                let n = c.normal().normalize_or_zero();
                let off = d.dot(n).abs() + ((d - n * d.dot(n)).length() - c.radius).abs();
                (off <= self.tol).then(|| {
                    (self.sense * (angle_on(c, p) - angle_on(c, self.from)))
                        .rem_euclid(std::f64::consts::TAU)
                })
            }
            _ => None,
        }
    }
}

/// One of `candidates` (see [`resolve_named`]); `k` is the name's number
/// among elements between the same faces (0: none given).
fn choose(
    solid: &Solid,
    candidates: &[Candidate],
    k: u32,
    near: Option<Near>,
) -> Result<SubRef, &'static str> {
    let named = |among: &[usize]| -> Result<SubRef, &'static str> {
        let exact: Vec<usize> = among
            .iter()
            .copied()
            .filter(|&i| candidates[i].exact)
            .collect();
        match exact[..] {
            [] => Err("err_ref_missing"),
            [one] => Ok(candidates[one].sub),
            _ if k > 0 => {
                let mut numbered = exact.iter().filter(|&&i| candidates[i].k == k);
                match (numbered.next(), numbered.next()) {
                    (Some(&i), None) => Ok(candidates[i].sub),
                    (None, _) => Err("err_ref_missing"),
                    _ => Err("err_ref_ambiguous"),
                }
            }
            _ => Err("err_ref_ambiguous"),
        }
    };
    match candidates.len() {
        0 => return Err("err_ref_missing"),
        1 => return Ok(candidates[0].sub),
        _ => {}
    }
    if let Some(near) = near {
        let scored: Option<Vec<f64>> = candidates
            .iter()
            .map(|c| distance_to(solid, c.sub, &near(solid, c.sub)))
            .collect();
        if let Some(scored) = scored {
            let best = scored.iter().copied().fold(f64::INFINITY, f64::min);
            let points = candidates
                .iter()
                .map(|c| near(solid, c.sub).len())
                .max()
                .unwrap_or(1);
            let slack = 10.0 * kangal_kernel::tol::LINEAR * points as f64;
            let tied: Vec<usize> = (0..candidates.len())
                .filter(|&i| scored[i] <= best + slack)
                .collect();
            return match tied[..] {
                [one] => Ok(candidates[one].sub),
                _ => named(&tied).map_err(|_| "err_ref_ambiguous"),
            };
        }
    }
    let all: Vec<usize> = (0..candidates.len()).collect();
    named(&all)
}

/// How far the solid reaches along the axes, from its faces and edges: the
/// box to read, show and reckon with.
pub fn extents(solid: &Solid) -> Option<(DVec3, DVec3)> {
    kangal_kernel::extents::extents(solid).map(|e| e.corners())
}

/// A box that surely holds the solid, for tools that have to pass through
/// it: no smaller than [`bounds`], and with what a free-form face bulges.
pub fn room(solid: &Solid) -> Option<(DVec3, DVec3)> {
    let (a, b) = (bounds(solid)?, extents(solid)?);
    Some((a.0.min(b.0), a.1.max(b.1)))
}

/// The box of the solid's vertices, of points along its edges and of its
/// whole spheres and tori: what the place of a pattern's object, a cage and
/// the axis of a deformation are reckoned from, so that a part of an older
/// file keeps its shape when it is updated. To read a size take [`extents`],
/// to pass through the solid [`room`].
pub fn bounds(solid: &Solid) -> Option<(DVec3, DVec3)> {
    let mut points: Vec<DVec3> = solid.vertices.clone();
    for e in &solid.edges {
        for k in 0..=16 {
            points.push(e.eval(e.t0 + (e.t1 - e.t0) * f64::from(k) / 16.0));
        }
    }
    for f in &solid.faces {
        let reach = match f.surface {
            Surface::Sphere(s) => Some((s.frame.origin, s.radius)),
            Surface::Torus(t) => Some((t.frame.origin, t.major + t.minor)),
            _ => None,
        };
        if let Some((c, r)) = reach {
            points.push(c - DVec3::splat(r));
            points.push(c + DVec3::splat(r));
        }
    }
    let first = *points.first()?;
    Some(
        points
            .iter()
            .fold((first, first), |(lo, hi), p| (lo.min(*p), hi.max(*p))),
    )
}

/// A point that stands for a face when ordering pieces: the mean of points
/// along its outer loop. Deterministic and exact enough to order pieces that
/// are apart (never used as a distance in the model). Not the middle of the
/// face: extra vertices from split edges pull it to their side; use
/// `kangal_kernel::measure::face_properties` for the centre of area. Changing
/// it would renumber the pieces of stored parts.
pub fn face_center(solid: &Solid, face: usize) -> DVec3 {
    let mut sum = DVec3::ZERO;
    let mut n = 0.0;
    for ce in solid.faces[face].loops.first().into_iter().flatten() {
        let e = &solid.edges[ce.edge];
        for k in 0..4 {
            sum += e.eval(e.t0 + (e.t1 - e.t0) * f64::from(k) / 4.0);
            n += 1.0;
        }
    }
    if n > 0.0 {
        sum / n
    } else {
        DVec3::ZERO
    }
}

/// The order of `spots` (indices into it) along the world axis on which
/// they spread the most, then the other axes: how the pieces of a split
/// face and the edges (vertices) between the same faces are numbered. The
/// order stays when dimensions change as long as the elements do not pass
/// each other (docs/design/features.md §3).
pub fn geometric_order(spots: &[DVec3]) -> Vec<usize> {
    let Some(&start) = spots.first() else {
        return Vec::new();
    };
    let (lo, hi) = spots
        .iter()
        .fold((start, start), |(l, h), c| (l.min(*c), h.max(*c)));
    let spread = hi - lo;
    let first = if spread.x >= spread.y && spread.x >= spread.z {
        0
    } else if spread.y >= spread.z {
        1
    } else {
        2
    };
    let axes = [first, (first + 1) % 3, (first + 2) % 3];
    let mut order: Vec<usize> = (0..spots.len()).collect();
    order.sort_by(|&a, &b| {
        axes.iter()
            .map(|&k| spots[a][k].total_cmp(&spots[b][k]))
            .find(|o| o.is_ne())
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    order
}

/// Numbers the pieces of every face name that several faces share, in the
/// [`geometric_order`] of their centres.
pub fn number_pieces(solid: &Solid, faces: &mut [FaceName]) {
    for f in faces.iter_mut() {
        *f = f.whole();
    }
    let mut groups: Vec<(FaceName, Vec<usize>)> = Vec::new();
    for (i, f) in faces.iter().enumerate() {
        match groups.iter_mut().find(|g| g.0 == *f) {
            Some(g) => g.1.push(i),
            None => groups.push((*f, vec![i])),
        }
    }
    for (_, members) in groups.into_iter().filter(|g| g.1.len() > 1) {
        let centers: Vec<DVec3> = members.iter().map(|&i| face_center(solid, i)).collect();
        for (piece, &k) in geometric_order(&centers).iter().enumerate() {
            faces[members[k]].piece = piece as u32;
        }
    }
}

/// The faces of a boolean's result named from its history: each face keeps
/// the name of the input face it comes from. A face into which the boolean
/// merged other input faces (on the same surface) also answers to their
/// names ([`Body::merged`]), as well as to those its inputs answered to.
pub fn from_history(solid: Solid, history: &boolean::History, a: &Body, b: &Body) -> Body {
    let of = |r: &boolean::FaceRef| match r.operand {
        Operand::A => (a, r.face),
        Operand::B => (b, r.face),
    };
    let mut faces: Vec<FaceName> = history
        .faces
        .iter()
        .map(|o| {
            let (body, f) = of(&o.source);
            body.faces[f]
        })
        .collect();
    number_pieces(&solid, &mut faces);
    let mut merged: Vec<(usize, FaceName)> = Vec::new();
    for (i, o) in history.faces.iter().enumerate() {
        let mut add = |name: FaceName| {
            if name.whole() != faces[i].whole() && !merged.contains(&(i, name)) {
                merged.push((i, name));
            }
        };
        for r in std::iter::once(&o.source).chain(&o.merged) {
            let (body, f) = of(r);
            if r != &o.source {
                add(body.faces[f]);
            }
            for (g, name) in &body.merged {
                if *g == f {
                    add(*name);
                }
            }
        }
    }
    Body {
        solid,
        faces,
        merged,
        lone: Vec::new(),
    }
}

/// `a op b` with names. `Ok(None)` when no material is left.
pub fn combine(doc: &Document, op: Operation, a: &Body, b: &Body) -> Result<Option<Body>, Failure> {
    Ok(crate::effect::combine(doc, op, a, b)?.map(|(body, _)| body))
}

/// A face for messages (`Pad.1\Side.2` once written out).
/// The feature's name is taken now; the words come when it is shown.
pub fn face_words(doc: &Document, name: &FaceName) -> Detail {
    let name_of = |id: FeatureId| {
        doc.feature(id)
            .map_or_else(|| format!("#{}", id.0), |f| f.name.clone())
    };
    Detail(vec![Word::Face {
        id: name.feature,
        feature: name_of(name.feature),
        role: name.role,
        element: name.element.0,
        piece: name.piece,
        instance: name.instance.map(|i| (i.number, i.of, name_of(i.of))),
    }])
}

/// Translates a boolean error into the message of a failed feature, naming
/// the faces it involves. `a` is the body, `b` the feature's tool.
pub fn failure(doc: &Document, e: &BooleanError, a: &Body, b: &Body) -> Failure {
    let words = |operand: Operand, face: usize| {
        let names = match operand {
            Operand::A => &a.faces,
            Operand::B => &b.faces,
        };
        names
            .get(face)
            .map_or_else(Detail::default, |n| face_words(doc, n))
    };
    let pair = |fa: usize, fb: usize| {
        Some(Detail::join(
            [words(Operand::A, fa), words(Operand::B, fb)],
            "; ",
        ))
    };
    let (key, detail) = match e {
        BooleanError::Unsupported { a, b, .. } => ("err_bool_unsupported", pair(*a, *b)),
        BooleanError::FaceFace { a, b, .. } => ("err_bool_undecided", pair(*a, *b)),
        BooleanError::EdgeFace { edge, face, .. } => {
            let solid = match edge.operand {
                Operand::A => &a.solid,
                Operand::B => &b.solid,
            };
            let edge_faces = solid
                .edge_faces(edge.edge)
                .into_iter()
                .map(|f| words(edge.operand, f));
            (
                "err_bool_undecided",
                Some(Detail::join(
                    [
                        Detail::join(edge_faces, " / "),
                        words(face.operand, face.face),
                    ],
                    "; ",
                )),
            )
        }
        BooleanError::Imprint { face, .. } | BooleanError::Classification { face, .. } => {
            ("err_bool_face", Some(words(face.operand, face.face)))
        }
        BooleanError::Touching { a, b } => ("err_bool_touch", pair(*a, *b)),
        BooleanError::InvalidInput { .. } => ("err_bool_input", None),
        BooleanError::Assembly { .. } | BooleanError::InvalidResult(_) => ("err_bool_result", None),
        // Variants the kernel may add later still give a message.
        #[allow(unreachable_patterns)]
        _ => ("err_bool_result", None),
    };
    // Faces without names (a probe's) leave nothing to show.
    let detail = detail.filter(|d| !d.0.is_empty());
    Failure { key, detail }
}

/// Does any face of `body` come from `feature`?
pub fn owns_faces(body: &Body, feature: FeatureId) -> bool {
    body.faces.iter().any(|f| f.feature == feature)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A free-form dome, 16 high between edges that lie flat: a tool that has
    /// to pass through it must know of what lies between them.
    #[test]
    fn the_room_of_a_dome_holds_its_top() {
        use kangal_kernel::bspline::BsplineSurface;
        let height = |n: usize| if n == 5 { 81.0 } else { 0.0 };
        let point = |n: usize| DVec3::new(10.0 * (n / 4) as f64, 10.0 * (n % 4) as f64, height(n));
        let knots = vec![0.0, 0.0, 0.0, 0.0, 1.0, 1.0, 1.0, 1.0];
        let points = (0..16).map(point).collect();
        let dome = BsplineSurface::new([3, 3], [knots.clone(), knots], [4, 4], points, None);
        let dome = Surface::Bspline(std::sync::Arc::new(dome.unwrap()));
        let dome = kangal_kernel::body::surface_patch(&dome, [0.0, 1.0], [0.0, 1.0]).unwrap();
        assert!(bounds(&dome).unwrap().1.z < 1e-9);
        for (lo, hi) in [room(&dome).unwrap(), extents(&dome).unwrap()] {
            assert!(lo.distance(DVec3::ZERO) < 1e-8, "{lo}");
            assert!(hi.distance(DVec3::new(30.0, 30.0, 16.0)) < 1e-8, "{hi}");
        }
    }

    /// A face without a name (of the Up to next probe) left an empty word and
    /// its separator: "(; EdgeFillet.2\Fillet.1)".
    #[test]
    fn a_join_leaves_out_empty_groups() {
        let joined = Detail::join(
            [Detail::default(), Detail::raw("b"), Detail::default()],
            "; ",
        );
        assert_eq!(joined.text(Lang::En), "b");
        let both = Detail::join(
            [Detail::raw("a"), Detail::default(), Detail::raw("b")],
            "; ",
        );
        assert_eq!(both.text(Lang::En), "a; b");
        assert!(Detail::join([Detail::default()], "; ").0.is_empty());
    }
}
