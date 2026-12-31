// SPDX-License-Identifier: AGPL-3.0-or-later
//! The validity checkers: [`check_solid`] (docs/design/kernel.md §8), and
//! for open bodies [`check_sheet`], [`check_wire`] and [`check_point`]
//! (docs/design/open-bodies.md); [`check_body`] picks by the body's kind.
//!
//! Every kernel operation returns a solid that passes it, or an error. Checks
//! run in stages; a stage only runs when the previous ones found nothing, so a
//! broken reference does not cascade into hundreds of geometric reports:
//!
//! 1. **References and numbers:** indices in range, no NaN / infinity, valid
//!    curve and surface definitions, no empty loops, shells or lumps.
//! 2. **Topology:** edge parameter ranges; every edge used exactly twice with
//!    opposite senses; seam flags; loops are closed chains; every face in one
//!    shell, every shell in one lump, shells connected, edges inside one
//!    shell; no unused vertex; manifold vertices (one fan of faces);
//!    Euler–Poincaré per shell (`V − E + F − (L − F) = 2 − 2·genus`).
//! 3. **Geometry of the topology:** vertices on their edges' curves, no
//!    zero-length edges, edges on the surfaces of their faces (sampled), no
//!    edge passing through a pole in its interior.
//! 4. **Parameter plane:** every loop closes in its face's parameter plane;
//!    outer loops counter-clockwise and holes clockwise relative to the face
//!    normal; holes inside the outer loop; loops do not cross; no zero-area
//!    face.
//! 5. **Orientation in space:** the signed volume of every outer shell is
//!    positive (normals point out of the material), of every void shell
//!    negative; voids lie inside their lump's outer shell (bounding boxes).
//!
//! A sheet runs stages 1 to 4 with the sheet rules of stage 2: an edge is used
//! once (a free edge, never a seam) or twice with opposite senses; a vertex's
//! faces form one fan, open (at the boundary) or closed; per shell
//! `χ + b` is even and at most 2 (`b` the number of boundary curves). It has
//! no stage 5: a sheet bounds no volume.

use crate::along::Along;
use crate::brep::{BodyKind, EdgeId, FaceId, ShellId, Solid, VertexId};
use crate::kept::Kept;
use crate::parallel::{map_if, worth_threads};
use crate::profile::contains;
use crate::recent::Digest;
use crate::tess::{face_key, face_triangles};
use crate::uv::{edge_samples, loop_uv, signed_area, UvError, UvPoint};
use crate::{tol, CIRCLE_SEGMENTS};
use glam::{DVec2, DVec3};

#[path = "check_words.rs"]
mod words;
pub use words::said;

/// Samples per edge when checking that it lies on its faces.
const EDGE_SAMPLES: usize = 16;

/// A place in a solid.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Entity {
    Solid,
    Vertex(VertexId),
    Edge(EdgeId),
    Face(FaceId),
    Loop {
        face: FaceId,
        lp: usize,
    },
    CoEdge {
        face: FaceId,
        lp: usize,
        index: usize,
    },
    Shell(ShellId),
    Lump(usize),
}

/// What is wrong, and where.
#[derive(Clone, Debug, PartialEq)]
pub enum Defect {
    /// No face or no lump (a solid), no face (a sheet), no edge (a wire),
    /// no vertex (a point body).
    Empty,
    /// The checker of one kind of body was given another kind.
    Kind {
        expected: BodyKind,
        found: BodyKind,
    },
    NotFinite(Entity),
    /// An index out of range, or an empty list where one is required.
    BadReference {
        at: Entity,
        what: &'static str,
    },
    /// A curve or surface definition that is not usable.
    BadGeometry {
        at: Entity,
        what: &'static str,
    },
    /// `t0 ≥ t1`, more than a period, or closedness of the range and of the
    /// vertices disagree.
    BadRange {
        edge: EdgeId,
    },
    /// The edge is not used exactly once in each direction (a solid; in a
    /// sheet, a free edge used once is fine too). Two uses in the same
    /// direction in a sheet mean its faces are not consistently oriented.
    EdgeUse {
        edge: EdgeId,
        forward: usize,
        reversed: usize,
    },
    /// `seam` is set but the two uses are in different faces, or the reverse,
    /// or a free edge or a wire edge is a seam.
    SeamFlag {
        edge: EdgeId,
    },
    /// Co-edge `index` does not end where the next one starts.
    OpenLoop {
        face: FaceId,
        lp: usize,
        index: usize,
    },
    /// The faces around the vertex form more than one fan (open or closed).
    NonManifoldVertex {
        vertex: VertexId,
    },
    UnusedVertex {
        vertex: VertexId,
    },
    /// The face is in `count` shells instead of one.
    FaceShells {
        face: FaceId,
        count: usize,
    },
    /// The shell is in `count` lumps instead of one.
    ShellLumps {
        shell: ShellId,
        count: usize,
    },
    ShellDisconnected {
        shell: ShellId,
    },
    /// The edge's two uses are in faces of different shells.
    EdgeAcrossShells {
        edge: EdgeId,
    },
    /// `V − E + F − (L − F)` of the shell is odd or larger than 2 (a solid);
    /// in a sheet, `χ + b` is odd or larger than 2.
    Euler {
        shell: ShellId,
        chi: i64,
    },
    VertexOffCurve {
        edge: EdgeId,
        vertex: VertexId,
        distance: f64,
    },
    DegenerateEdge {
        edge: EdgeId,
        length: f64,
    },
    EdgeOffSurface {
        edge: EdgeId,
        face: FaceId,
        distance: f64,
    },
    /// The edge passes through a pole of the face's surface between its ends.
    EdgeThroughPole {
        edge: EdgeId,
        face: FaceId,
    },
    /// The loop cannot be mapped to a closed polygon in the parameter plane.
    LoopParameters {
        face: FaceId,
        lp: usize,
        error: UvError,
    },
    /// An outer loop that is not counter-clockwise, or a hole that is not
    /// clockwise, relative to the face's outward normal.
    LoopOrientation {
        face: FaceId,
        lp: usize,
    },
    InnerLoopOutside {
        face: FaceId,
        lp: usize,
    },
    LoopsCross {
        face: FaceId,
    },
    ZeroAreaFace {
        face: FaceId,
    },
    /// An outer shell with a volume that is not positive, or a void shell
    /// with one that is not negative.
    ShellOrientation {
        shell: ShellId,
        volume: f64,
    },
    VoidOutside {
        shell: ShellId,
    },
    /// [`check_solid_deep`]: two faces of one shell meet away from their
    /// shared edges (the shell intersects itself), or overlap on one surface.
    FacesCross {
        a: FaceId,
        b: FaceId,
    },
    /// [`check_solid_deep`]: two shells touch or cross (lumps touching, a
    /// void touching its outer shell).
    ShellsTouch {
        a: ShellId,
        b: ShellId,
    },
    /// [`check_solid_deep`]: lump `a` or `b` lies inside the other.
    LumpsOverlap {
        a: usize,
        b: usize,
    },
}

/// Checks that `solid` is a valid closed, manifold, consistently oriented
/// boundary representation. Returns every defect found in the first stage
/// that found any.
/// A sheet, wire or point body is refused with [`Defect::Kind`].
pub fn check_solid(solid: &Solid) -> Result<(), Vec<Defect>> {
    kind_is(solid, BodyKind::Solid)?;
    let mut key = Digest::new();
    key.solid(solid);
    let key = key.key();
    if GOOD_SOLIDS.get(key).is_some() {
        return Ok(());
    }
    run(
        solid,
        &[
            references,
            solid_topology,
            geometry,
            parameters,
            orientation,
        ],
    )?;
    GOOD_SOLIDS.put(key, (), 1);
    Ok(())
}

/// Solids that passed [`check_solid`]: the result of one operation is the
/// input of the next.
static GOOD_SOLIDS: Kept<()> = Kept::new(1 << 12);

/// Checks that `sheet` is a valid sheet body (docs/design/open-bodies.md):
/// shells of faces without lumps, every edge used by one face (a free edge)
/// or by two with opposite senses, manifold vertices (one fan, open or
/// closed), loops and geometry as for a solid; no volume rule, so a closed
/// sheet (the skin of a box) passes as well as an open one.
pub fn check_sheet(sheet: &Solid) -> Result<(), Vec<Defect>> {
    kind_is(sheet, BodyKind::Sheet)?;
    run(sheet, &[references, sheet_topology, geometry, parameters])
}

/// Checks that `wire` is a valid wire body: edges without faces (connected
/// or not, a vertex may join any number of edges), valid curves and
/// parameter ranges, no seam flags, vertices on their curves, no zero-length
/// edge, no unused vertex.
pub fn check_wire(wire: &Solid) -> Result<(), Vec<Defect>> {
    kind_is(wire, BodyKind::Wire)?;
    run(wire, &[references, wire_topology, geometry])
}

/// Checks that `point` is a valid point body: one or more finite vertices
/// and nothing else.
pub fn check_point(point: &Solid) -> Result<(), Vec<Defect>> {
    kind_is(point, BodyKind::Point)?;
    run(point, &[references])
}

/// The checker of the body's own kind ([`Solid::kind`]); an empty body is
/// [`Defect::Empty`].
pub fn check_body(body: &Solid) -> Result<(), Vec<Defect>> {
    match body.kind() {
        None => Err(vec![Defect::Empty]),
        Some(BodyKind::Solid) => check_solid(body),
        Some(BodyKind::Sheet) => check_sheet(body),
        Some(BodyKind::Wire) => check_wire(body),
        Some(BodyKind::Point) => check_point(body),
    }
}

fn kind_is(s: &Solid, expected: BodyKind) -> Result<(), Vec<Defect>> {
    match s.kind() {
        None => Err(vec![Defect::Empty]),
        Some(found) if found != expected => Err(vec![Defect::Kind { expected, found }]),
        Some(_) => Ok(()),
    }
}

fn run(s: &Solid, stages: &[fn(&Solid, &mut Vec<Defect>)]) -> Result<(), Vec<Defect>> {
    let mut defects = Vec::new();
    for stage in stages {
        stage(s, &mut defects);
        if !defects.is_empty() {
            return Err(defects);
        }
    }
    Ok(())
}

/// [`check_solid`] plus the checks that need intersections (kernel.md §8,
/// docs/design/booleans.md §9): faces of one shell crossing each other away
/// from their shared edges, shells touching or crossing (lumps, voids and
/// their outer shell), lumps inside each other, voids outside their outer
/// shell. Much more expensive than `check_solid` (every pair of faces is
/// intersected); meant for tests and debugging.
pub fn check_solid_deep(solid: &Solid) -> Result<(), Vec<Defect>> {
    check_solid(solid)?;
    let d = crate::boolean::deep::deep_defects(solid);
    if d.is_empty() {
        Ok(())
    } else {
        Err(d)
    }
}

/// [`check_solid_deep`] of a solid made from a valid one by changing only
/// the faces marked in `touched` (their surfaces, or edges or vertices of
/// their loops): only face pairs with a touched face are intersected, since
/// two untouched faces meet as they did before. Lumps and voids are checked
/// as in `check_solid_deep`.
pub fn check_solid_deep_near(solid: &Solid, touched: &[bool]) -> Result<(), Vec<Defect>> {
    check_solid(solid)?;
    let d = crate::boolean::deep::deep_defects_near(solid, Some(touched));
    if d.is_empty() {
        Ok(())
    } else {
        Err(d)
    }
}

/// [`check_solid_deep_near`] of a solid or a sheet.
pub fn check_body_deep_near(body: &Solid, touched: &[bool]) -> Result<(), Vec<Defect>> {
    check_body(body)?;
    let d = crate::boolean::deep::deep_defects_near(body, Some(touched));
    if d.is_empty() {
        Ok(())
    } else {
        Err(d)
    }
}

fn references(s: &Solid, d: &mut Vec<Defect>) {
    // What a body of its kind must hold beyond what makes the kind.
    let empty = match s.kind() {
        Some(BodyKind::Solid) => s.faces.is_empty(),
        Some(BodyKind::Sheet) => s.faces.is_empty() || s.shells.is_empty(),
        Some(_) => false,
        None => true,
    };
    if empty {
        d.push(Defect::Empty);
        return;
    }
    for (v, p) in s.vertices.iter().enumerate() {
        if !p.is_finite() {
            d.push(Defect::NotFinite(Entity::Vertex(v)));
        }
    }
    for (i, e) in s.edges.iter().enumerate() {
        let at = Entity::Edge(i);
        if e.start >= s.vertices.len() || e.end >= s.vertices.len() {
            d.push(Defect::BadReference {
                at,
                what: "edge vertex",
            });
        }
        if !e.t0.is_finite() || !e.t1.is_finite() || !e.gap.is_finite() {
            d.push(Defect::NotFinite(at));
        }
        if let Err(what) = e.curve.validate() {
            d.push(Defect::BadGeometry { at, what });
        }
    }
    for (f, face) in s.faces.iter().enumerate() {
        if let Err(what) = face.surface.validate() {
            d.push(Defect::BadGeometry {
                at: Entity::Face(f),
                what,
            });
        }
        if face.loops.is_empty() {
            d.push(Defect::BadReference {
                at: Entity::Face(f),
                what: "face without loops",
            });
        }
        for (lp, l) in face.loops.iter().enumerate() {
            if l.is_empty() {
                d.push(Defect::BadReference {
                    at: Entity::Loop { face: f, lp },
                    what: "empty loop",
                });
            }
            for (index, ce) in l.iter().enumerate() {
                if ce.edge >= s.edges.len() {
                    d.push(Defect::BadReference {
                        at: Entity::CoEdge { face: f, lp, index },
                        what: "co-edge edge",
                    });
                }
            }
        }
    }
    for (i, shell) in s.shells.iter().enumerate() {
        if shell.faces.is_empty() || shell.faces.iter().any(|&f| f >= s.faces.len()) {
            d.push(Defect::BadReference {
                at: Entity::Shell(i),
                what: "shell faces",
            });
        }
    }
    for (i, lump) in s.lumps.iter().enumerate() {
        if lump.shells.is_empty() || lump.shells.iter().any(|&sh| sh >= s.shells.len()) {
            d.push(Defect::BadReference {
                at: Entity::Lump(i),
                what: "lump shells",
            });
        }
    }
}

/// Every co-edge use: (face, loop, index in loop).
fn uses(s: &Solid) -> Vec<Vec<(FaceId, usize, usize, bool)>> {
    let mut uses = vec![Vec::new(); s.edges.len()];
    for (f, face) in s.faces.iter().enumerate() {
        for (lp, l) in face.loops.iter().enumerate() {
            for (k, ce) in l.iter().enumerate() {
                uses[ce.edge].push((f, lp, k, ce.reversed));
            }
        }
    }
    uses
}

fn find(parent: &mut [usize], mut x: usize) -> usize {
    while parent[x] != x {
        parent[x] = parent[parent[x]];
        x = parent[x];
    }
    x
}

/// The rules of stage 2 that differ between solids and sheets.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Rules {
    Solid,
    Sheet,
}

fn solid_topology(s: &Solid, d: &mut Vec<Defect>) {
    topology(s, Rules::Solid, d);
}

fn sheet_topology(s: &Solid, d: &mut Vec<Defect>) {
    topology(s, Rules::Sheet, d);
}

/// A wire: ranges, no seams, every vertex on an edge.
fn wire_topology(s: &Solid, d: &mut Vec<Defect>) {
    ranges(s, d);
    let mut used = vec![false; s.vertices.len()];
    for (i, e) in s.edges.iter().enumerate() {
        if e.seam {
            d.push(Defect::SeamFlag { edge: i });
        }
        used[e.start] = true;
        used[e.end] = true;
    }
    for (v, &u) in used.iter().enumerate() {
        if !u {
            d.push(Defect::UnusedVertex { vertex: v });
        }
    }
}

/// Parameter ranges of the edges.
fn ranges(s: &Solid, d: &mut Vec<Defect>) {
    for (i, e) in s.edges.iter().enumerate() {
        let span = e.t1 - e.t0;
        let ok = span > tol::PARAM
            && match e.curve.period() {
                Some(p) => {
                    let full = (span - p).abs() <= tol::PARAM;
                    span <= p + tol::PARAM && full == e.is_closed()
                }
                // An open intersection curve exists only on its range.
                None => {
                    !e.is_closed()
                        && e.curve.domain().is_none_or(|[lo, hi]| {
                            e.t0 >= lo - tol::PARAM && e.t1 <= hi + tol::PARAM
                        })
                }
            };
        if !ok {
            d.push(Defect::BadRange { edge: i });
        }
    }
}

fn topology(s: &Solid, rules: Rules, d: &mut Vec<Defect>) {
    ranges(s, d);

    // Edge uses and seams.
    let uses = uses(s);
    let mut manifold_edges = true;
    for (e, u) in uses.iter().enumerate() {
        let reversed = u.iter().filter(|x| x.3).count();
        let forward = u.len() - reversed;
        let free = rules == Rules::Sheet && u.len() == 1;
        if free {
            if s.edges[e].seam {
                d.push(Defect::SeamFlag { edge: e });
            }
        } else if (forward, reversed) != (1, 1) {
            manifold_edges = false;
            d.push(Defect::EdgeUse {
                edge: e,
                forward,
                reversed,
            });
        } else if (u[0].0 == u[1].0) != s.edges[e].seam {
            d.push(Defect::SeamFlag { edge: e });
        }
    }

    // Loops are closed chains.
    let mut closed_loops = true;
    for (f, face) in s.faces.iter().enumerate() {
        for (lp, l) in face.loops.iter().enumerate() {
            for k in 0..l.len() {
                if s.coedge_end(l[k]) != s.coedge_start(l[(k + 1) % l.len()]) {
                    closed_loops = false;
                    d.push(Defect::OpenLoop {
                        face: f,
                        lp,
                        index: k,
                    });
                }
            }
        }
    }

    // Shells and lumps.
    let mut shell_of = vec![Vec::new(); s.faces.len()];
    for (i, shell) in s.shells.iter().enumerate() {
        for &f in &shell.faces {
            shell_of[f].push(i);
        }
    }
    for (f, sh) in shell_of.iter().enumerate() {
        if sh.len() != 1 {
            d.push(Defect::FaceShells {
                face: f,
                count: sh.len(),
            });
        }
    }
    if rules == Rules::Solid {
        let mut lumps_of = vec![0; s.shells.len()];
        for lump in &s.lumps {
            for &sh in &lump.shells {
                lumps_of[sh] += 1;
            }
        }
        for (sh, &count) in lumps_of.iter().enumerate() {
            if count != 1 {
                d.push(Defect::ShellLumps { shell: sh, count });
            }
        }
    }
    let mut parent: Vec<usize> = (0..s.faces.len()).collect();
    for (e, u) in uses.iter().enumerate() {
        let shells: Vec<usize> = u.iter().flat_map(|x| shell_of[x.0].clone()).collect();
        if shells.windows(2).any(|w| w[0] != w[1]) {
            d.push(Defect::EdgeAcrossShells { edge: e });
        }
        for w in u.windows(2) {
            let (a, b) = (find(&mut parent, w[0].0), find(&mut parent, w[1].0));
            parent[a] = b;
        }
    }
    for (i, shell) in s.shells.iter().enumerate() {
        let root = find(&mut parent, shell.faces[0]);
        if shell.faces.iter().any(|&f| find(&mut parent, f) != root) {
            d.push(Defect::ShellDisconnected { shell: i });
        }
    }

    // Vertices.
    let mut used = vec![false; s.vertices.len()];
    for (e, u) in uses.iter().enumerate() {
        if !u.is_empty() {
            used[s.edges[e].start] = true;
            used[s.edges[e].end] = true;
        }
    }
    for (v, &u) in used.iter().enumerate() {
        if !u {
            d.push(Defect::UnusedVertex { vertex: v });
        }
    }
    if manifold_edges && closed_loops {
        manifold_vertices(s, &uses, d);
    }

    for sh in 0..s.shells.len() {
        let chi = s.shell_euler(sh);
        // A closed orientable surface has χ = 2 − 2g; an open one loses one
        // per boundary curve, χ = 2 − 2g − b.
        let b = match rules {
            Rules::Solid => 0,
            Rules::Sheet if manifold_edges && closed_loops => boundary_curves(s, sh, &uses),
            Rules::Sheet => continue,
        };
        if chi + b > 2 || (chi + b) % 2 != 0 {
            d.push(Defect::Euler { shell: sh, chi });
        }
    }
}

/// The number of boundary curves of a sheet's shell: connected pieces of its
/// free edges (each a closed chain once the vertices are manifold).
fn boundary_curves(s: &Solid, sh: ShellId, uses: &[Vec<(FaceId, usize, usize, bool)>]) -> i64 {
    let mut free: Vec<EdgeId> = s.shells[sh]
        .faces
        .iter()
        .flat_map(|&f| s.faces[f].loops.iter().flatten())
        .map(|ce| ce.edge)
        .filter(|&e| uses[e].len() == 1)
        .collect();
    free.sort_unstable();
    free.dedup();
    let mut parent: Vec<usize> = (0..s.vertices.len()).collect();
    let mut ends = Vec::new();
    for &e in &free {
        let (a, b) = (s.edges[e].start, s.edges[e].end);
        ends.push(a);
        let (ra, rb) = (find(&mut parent, a), find(&mut parent, b));
        parent[ra] = rb;
    }
    let mut roots: Vec<usize> = ends.into_iter().map(|v| find(&mut parent, v)).collect();
    roots.sort_unstable();
    roots.dedup();
    roots.len() as i64
}

/// Around a manifold vertex the faces form a single fan: walking from corner
/// to corner (leave along a co-edge, come back along its mate) visits every
/// corner at the vertex. In a sheet a free edge has no mate: the walk stops
/// there, and the fan is open (it starts at the corner no walk reaches).
fn manifold_vertices(s: &Solid, uses: &[Vec<(FaceId, usize, usize, bool)>], d: &mut Vec<Defect>) {
    // Number every co-edge; the corner after co-edge `c` is (c, next(c)).
    let mut n = 0;
    let mut base = Vec::new();
    for face in &s.faces {
        let mut b = Vec::new();
        for l in &face.loops {
            b.push(n);
            n += l.len();
        }
        base.push(b);
    }
    let index = |f: usize, lp: usize, k: usize| base[f][lp] + k;
    let mut next = vec![0; n];
    let mut mate = vec![None; n];
    let mut vertex = vec![0; n];
    for (f, face) in s.faces.iter().enumerate() {
        for (lp, l) in face.loops.iter().enumerate() {
            for k in 0..l.len() {
                let c = index(f, lp, k);
                next[c] = index(f, lp, (k + 1) % l.len());
                vertex[c] = s.coedge_end(l[k]);
                let u = &uses[l[k].edge];
                mate[c] = u
                    .iter()
                    .find(|x| (x.0, x.1, x.2) != (f, lp, k))
                    .map(|o| index(o.0, o.1, o.2));
            }
        }
    }
    // Corner c = arrival along co-edge c. The next corner around the vertex is
    // the arrival along the mate of the co-edge that leaves from c; the map is
    // one to one, so the corners at a vertex fall into paths (open fans, from
    // a corner without predecessor to a free edge) and cycles (closed fans).
    let step = |c: usize| mate[next[c]];
    let mut reached = vec![false; n];
    for c in 0..n {
        if let Some(k) = step(c) {
            reached[k] = true;
        }
    }
    let mut seen = vec![false; n];
    let mut fans = vec![0usize; s.vertices.len()];
    let starts = (0..n).filter(|&c| !reached[c]).chain(0..n);
    for c in starts {
        if seen[c] {
            continue;
        }
        fans[vertex[c]] += 1;
        let mut k = Some(c);
        while let Some(x) = k.filter(|&x| !seen[x]) {
            seen[x] = true;
            k = step(x);
        }
    }
    for (v, &count) in fans.iter().enumerate() {
        if count > 1 {
            d.push(Defect::NonManifoldVertex { vertex: v });
        }
    }
}

fn geometry(s: &Solid, d: &mut Vec<Defect>) {
    let uses = uses(s);
    // Every comparison below fails on NaN: a value that is not a number is a
    // defect (`NotFinite`), never a pass.
    let found = map_if(worth_threads(s), s.edges.len(), |i| {
        edge_geometry(s, &uses, i)
    });
    d.extend(found.into_iter().flatten());
}

fn edge_geometry(s: &Solid, uses: &[Vec<(FaceId, usize, usize, bool)>], i: EdgeId) -> Vec<Defect> {
    crate::interrupt::stop_here();
    let e = &s.edges[i];
    let mut faces: Vec<FaceId> = uses[i].iter().map(|u| u.0).collect();
    faces.dedup();
    let mut key = Digest::new();
    key.placed_edge(&s.vertices, e);
    for &f in &faces {
        key.surface(&s.faces[f].surface);
    }
    let key = key.key();
    if GOOD_EDGES.get(key).is_some() {
        return Vec::new();
    }
    let d = edge_defects(s, &faces, i);
    if d.is_empty() {
        GOOD_EDGES.put(key, (), 1);
    }
    d
}

/// Edges that passed [`edge_defects`], by themselves and the surfaces of
/// their faces.
static GOOD_EDGES: Kept<()> = Kept::new(1 << 17);

/// Whether edge `i` ends at its vertices and lies on the surfaces of its
/// `faces`, away from their poles.
fn edge_defects(s: &Solid, faces: &[FaceId], i: EdgeId) -> Vec<Defect> {
    let mut d = Vec::new();
    let e = &s.edges[i];
    let mut finite = true;
    let reach = e.reach();
    for (t, v) in [(e.t0, e.start), (e.t1, e.end)] {
        let distance = e.eval(t).distance(s.vertices[v]);
        if !distance.is_finite() {
            finite = false;
        } else if distance > reach {
            d.push(Defect::VertexOffCurve {
                edge: i,
                vertex: v,
                distance,
            });
        }
    }
    let pts: Vec<DVec3> = (0..=EDGE_SAMPLES)
        .map(|k| e.eval(e.t0 + (e.t1 - e.t0) * k as f64 / EDGE_SAMPLES as f64))
        .collect();
    if !pts.iter().all(|p| p.is_finite()) {
        d.push(Defect::NotFinite(Entity::Edge(i)));
        return d;
    }
    let length: f64 = pts.windows(2).map(|w| w[0].distance(w[1])).sum();
    // The points are finite, so is the length.
    if length <= reach {
        d.push(Defect::DegenerateEdge { edge: i, length });
    }
    for &f in faces {
        let surface = &s.faces[f].surface;
        let mut run = Along::within(surface, reach);
        // The largest distance; NaN wins (`f64::max` would drop it).
        let distance = pts.iter().map(|&p| run.distance(p)).fold(0.0, |m: f64, x| {
            if m.is_nan() || x.is_nan() {
                f64::NAN
            } else {
                m.max(x)
            }
        });
        if !distance.is_finite() {
            finite = false;
        } else if distance > reach {
            d.push(Defect::EdgeOffSurface {
                edge: i,
                face: f,
                distance,
            });
        }
        for pole in surface.poles() {
            let t = e.curve.project_in(pole.point, e.t0, e.t1);
            let q = e.eval(t);
            if !q.is_finite() {
                finite = false;
            } else if q.distance(pole.point) <= tol::LINEAR
                && q.distance(s.vertices[e.start]) > tol::LINEAR
                && q.distance(s.vertices[e.end]) > tol::LINEAR
            {
                d.push(Defect::EdgeThroughPole { edge: i, face: f });
            }
        }
    }
    if !finite {
        d.push(Defect::NotFinite(Entity::Edge(i)));
    }

    d
}

fn orient(a: DVec2, b: DVec2, c: DVec2) -> f64 {
    (b - a).perp_dot(c - a)
}

/// Do the segments cross at a single interior point of both?
fn cross_properly(a: DVec2, b: DVec2, c: DVec2, e: DVec2) -> bool {
    let eps = 1e-12 * (b - a).length() * (e - c).length();
    let (o1, o2) = (orient(a, b, c), orient(a, b, e));
    let (o3, o4) = (orient(c, e, a), orient(c, e, b));
    let strict = |x: f64, y: f64| (x > eps && y < -eps) || (x < -eps && y > eps);
    strict(o1, o2) && strict(o3, o4)
}

/// Whether two of the segments (finite end points) cross properly
/// ([`cross_properly`]). Sweep and prune: the segments sorted by their
/// lowest u, each is tested only against those whose u range starts within
/// its own and whose v range overlaps it, which the crossing needs. About
/// S log S for the short segments of sampled loops, instead of S² / 2.
fn any_crossing(segs: &[(DVec2, DVec2)]) -> bool {
    let boxes: Vec<(DVec2, DVec2)> = segs.iter().map(|&(a, b)| (a.min(b), a.max(b))).collect();
    let mut order: Vec<usize> = (0..segs.len()).collect();
    order.sort_by(|&i, &j| boxes[i].0.x.total_cmp(&boxes[j].0.x));
    for (k, &i) in order.iter().enumerate() {
        let (lo, hi) = boxes[i];
        for &j in &order[k + 1..] {
            let (lo_j, hi_j) = boxes[j];
            if lo_j.x > hi.x {
                break;
            }
            if lo_j.y > hi.y || hi_j.y < lo.y {
                continue;
            }
            let (a, b) = (segs[i], segs[j]);
            if cross_properly(a.0, a.1, b.0, b.1) {
                return true;
            }
        }
    }
    false
}

fn parameters(s: &Solid, d: &mut Vec<Defect>) {
    let samples = edge_samples(s, CIRCLE_SEGMENTS);
    let found = map_if(worth_threads(s), s.faces.len(), |f| {
        face_parameters(s, &samples, f)
    });
    d.extend(found.into_iter().flatten());
}

fn face_parameters(s: &Solid, samples: &[Vec<DVec3>], f: FaceId) -> Vec<Defect> {
    crate::interrupt::stop_here();
    let key = face_key(s, &s.faces[f], samples, CIRCLE_SEGMENTS);
    if GOOD_FACES.get(key).is_some() {
        return Vec::new();
    }
    let d = face_defects(s, samples, f);
    if d.is_empty() {
        GOOD_FACES.put(key, (), 1);
    }
    d
}

/// Faces that passed [`face_defects`].
static GOOD_FACES: Kept<()> = Kept::new(1 << 17);

/// The loops of face `f` in the parameter plane: closed, on the right side,
/// inside each other and not crossing.
fn face_defects(s: &Solid, samples: &[Vec<DVec3>], f: FaceId) -> Vec<Defect> {
    let mut d = Vec::new();
    let face = &s.faces[f];

    let mut loops: Vec<Vec<UvPoint>> = Vec::new();
    for (lp, l) in face.loops.iter().enumerate() {
        match loop_uv(face, l, samples) {
            Ok(pts) => loops.push(pts),
            Err(error) => d.push(Defect::LoopParameters { face: f, lp, error }),
        }
    }
    if loops.len() != face.loops.len() {
        return d;
    }
    // A point that is not a number would pass every test below.
    let bad: Vec<usize> = (0..loops.len())
        .filter(|&lp| !loops[lp].iter().all(|q| q.uv.is_finite()))
        .collect();
    if !bad.is_empty() {
        for lp in bad {
            d.push(Defect::NotFinite(Entity::Loop { face: f, lp }));
        }
        return d;
    }
    crate::uv::align_holes(&face.surface, &mut loops);
    let sense = if face.reversed { -1.0 } else { 1.0 };
    let areas: Vec<f64> = loops.iter().map(|l| sense * signed_area(l)).collect();
    let mut oriented = true;
    for (lp, &a) in areas.iter().enumerate() {
        if (lp == 0) != (a > 0.0) {
            oriented = false;
            d.push(Defect::LoopOrientation { face: f, lp });
        }
    }
    let outer: Vec<DVec2> = loops[0].iter().map(|q| q.uv).collect();
    for (lp, l) in loops.iter().enumerate().skip(1) {
        let probe = (l[0].uv + l[1 % l.len()].uv) / 2.0;
        if !contains(&outer, probe) {
            d.push(Defect::InnerLoopOutside { face: f, lp });
        }
    }
    let segs: Vec<(DVec2, DVec2)> = loops
        .iter()
        .flat_map(|l| (0..l.len()).map(move |k| (l[k].uv, l[(k + 1) % l.len()].uv)))
        .collect();
    if any_crossing(&segs) {
        d.push(Defect::LoopsCross { face: f });
    }
    if oriented && areas.iter().sum::<f64>().abs() <= 1e-12 {
        d.push(Defect::ZeroAreaFace { face: f });
    }

    d
}

fn orientation(s: &Solid, d: &mut Vec<Defect>) {
    let samples = edge_samples(s, CIRCLE_SEGMENTS);
    let tris = face_triangles(s, &samples, CIRCLE_SEGMENTS);
    let shell_mesh = |sh: ShellId| -> Vec<[DVec3; 3]> {
        s.shells[sh]
            .faces
            .iter()
            .flat_map(|&f| tris[f].as_deref().unwrap_or_default().iter().copied())
            .collect()
    };
    let volume = |t: &[[DVec3; 3]]| {
        t.iter()
            .map(|t| t[0].dot(t[1].cross(t[2])) / 6.0)
            .sum::<f64>()
    };
    let bounds = |t: &[[DVec3; 3]]| {
        t.iter().flatten().fold(
            (DVec3::splat(f64::INFINITY), DVec3::splat(f64::NEG_INFINITY)),
            |(lo, hi), &p| (lo.min(p), hi.max(p)),
        )
    };
    // A shell whose mesh is not finite has no volume or bounds to test: NaN
    // would pass `v <= 0.0` and be dropped by `min` / `max`.
    let finite = |t: &[[DVec3; 3]]| t.iter().flatten().all(|p| p.is_finite());
    for lump in &s.lumps {
        let outer = shell_mesh(lump.shells[0]);
        if !finite(&outer) {
            d.push(Defect::NotFinite(Entity::Shell(lump.shells[0])));
            continue;
        }
        let v = volume(&outer);
        if !v.is_finite() {
            d.push(Defect::NotFinite(Entity::Shell(lump.shells[0])));
        } else if v <= 0.0 {
            d.push(Defect::ShellOrientation {
                shell: lump.shells[0],
                volume: v,
            });
        }
        let (lo, hi) = bounds(&outer);
        for &sh in &lump.shells[1..] {
            let void = shell_mesh(sh);
            if !finite(&void) {
                d.push(Defect::NotFinite(Entity::Shell(sh)));
                continue;
            }
            let v = volume(&void);
            if !v.is_finite() {
                d.push(Defect::NotFinite(Entity::Shell(sh)));
            } else if v >= 0.0 {
                d.push(Defect::ShellOrientation {
                    shell: sh,
                    volume: v,
                });
            }
            let (vlo, vhi) = bounds(&void);
            let slack = DVec3::splat(tol::LINEAR);
            if vlo.cmplt(lo - slack).any() || vhi.cmpgt(hi + slack).any() {
                d.push(Defect::VoidOutside { shell: sh });
            }
        }
    }
}

#[cfg(test)]
pub(crate) mod tests;
