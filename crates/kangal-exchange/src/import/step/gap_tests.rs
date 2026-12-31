// SPDX-License-Identifier: AGPL-3.0-or-later
//! Files whose faces meet only to the accuracy they were written with: a
//! block under a wavy roof of two patches that run into each other smoothly,
//! the second a little above the first.

use super::*;
use kangal_kernel::brep::Solid;
use kangal_kernel::interrupt;
use kangal_kernel::surface::Surface;
use std::cell::RefCell;
use std::fmt::Write;
use std::sync::Arc;

/// Length of a patch, width of the block, control points of a patch.
const LONG: f64 = 40.0;
const WIDE: f64 = 30.0;
const NU: usize = 19;
const NV: usize = 13;

/// A block of the file.
#[derive(Clone, Copy)]
struct Block<'a> {
    name: &'a str,
    /// How far its second patch lies above the first.
    step: f64,
    /// How high the waves of its roof are; without any it is flat.
    wave: f64,
}

fn height(wave: f64, x: f64, y: f64) -> f64 {
    20.0 + wave * (x / 13.0).sin() * (y / 9.0).cos()
}

/// Knots of a clamped cubic with single inner knots, and where its control
/// points lie to make it run evenly over `[0, 1]`.
fn knots(n: usize) -> (Vec<f64>, Vec<f64>) {
    let inner = n - 3;
    let mut k = vec![0.0; 3];
    k.extend((0..=inner).map(|i| i as f64 / inner as f64));
    k.extend([1.0; 3]);
    let at = (0..n).map(|i| (k[i + 1] + k[i + 2] + k[i + 3]) / 3.0);
    (k.clone(), at.collect())
}

/// Writes entities one by one.
#[derive(Default)]
struct Pen {
    text: String,
    n: usize,
}

impl Pen {
    fn put(&mut self, what: String) -> usize {
        self.n += 1;
        writeln!(self.text, "#{}={what};", self.n).unwrap();
        self.n
    }

    fn point(&mut self, p: [f64; 3]) -> usize {
        self.put(format!(
            "CARTESIAN_POINT('',({:?},{:?},{:?}))",
            p[0], p[1], p[2]
        ))
    }

    fn direction(&mut self, d: [f64; 3]) -> usize {
        self.put(format!("DIRECTION('',({:?},{:?},{:?}))", d[0], d[1], d[2]))
    }

    fn refs(ids: &[usize]) -> String {
        let each: Vec<String> = ids.iter().map(|i| format!("#{i}")).collect();
        format!("({})", each.join(","))
    }

    fn vertex(&mut self, p: [f64; 3]) -> usize {
        let p = self.point(p);
        self.put(format!("VERTEX_POINT('',#{p})"))
    }

    fn line(&mut self, [a, b]: [[f64; 3]; 2], [va, vb]: [usize; 2]) -> usize {
        let p = self.point(a);
        let d = self.direction([b[0] - a[0], b[1] - a[1], b[2] - a[2]]);
        let v = self.put(format!("VECTOR('',#{d},1.)"));
        let l = self.put(format!("LINE('',#{p},#{v})"));
        self.put(format!("EDGE_CURVE('',#{va},#{vb},#{l},.T.)"))
    }

    fn spline(&mut self, points: &[usize], [va, vb]: [usize; 2]) -> usize {
        let (many, at) = distinct(points.len());
        let c = self.put(format!(
            "B_SPLINE_CURVE_WITH_KNOTS('',3,{},.UNSPECIFIED.,.F.,.F.,{many},{at},.UNSPECIFIED.)",
            Pen::refs(points)
        ));
        self.put(format!("EDGE_CURVE('',#{va},#{vb},#{c},.T.)"))
    }

    fn plane(&mut self, o: [f64; 3], z: [f64; 3], x: [f64; 3]) -> usize {
        let (o, z, x) = (self.point(o), self.direction(z), self.direction(x));
        let f = self.put(format!("AXIS2_PLACEMENT_3D('',#{o},#{z},#{x})"));
        self.put(format!("PLANE('',#{f})"))
    }

    /// A face with one loop: each edge and whether it runs along it.
    fn face(&mut self, surface: usize, edges: &[(usize, bool)]) -> usize {
        let uses: Vec<usize> = edges
            .iter()
            .map(|(e, along)| {
                let sense = if *along { ".T." } else { ".F." };
                self.put(format!("ORIENTED_EDGE('',*,*,#{e},{sense})"))
            })
            .collect();
        let l = self.put(format!("EDGE_LOOP('',{})", Pen::refs(&uses)));
        let b = self.put(format!("FACE_OUTER_BOUND('',#{l},.T.)"));
        self.put(format!("ADVANCED_FACE('',(#{b}),#{surface},.T.)"))
    }
}

/// The multiplicities and the knots of [`knots`] as the file has them.
fn distinct(n: usize) -> (String, String) {
    let inner = n - 3;
    let many: Vec<String> = (0..=inner)
        .map(|i| (if i % inner == 0 { "4" } else { "1" }).to_owned())
        .collect();
    let at: Vec<String> = (0..=inner)
        .map(|i| format!("{:?}", i as f64 / inner as f64))
        .collect();
    (
        format!("({})", many.join(",")),
        format!("({})", at.join(",")),
    )
}

/// The block at `y0`.
fn block(pen: &mut Pen, Block { name, step, wave }: Block, y0: f64) -> usize {
    let (us, vs) = (knots(NU).1, knots(NV).1);
    // The control points of a patch, those along u outside.
    let mut patch = |x0: f64, up: f64| -> (usize, Vec<Vec<usize>>, Vec<Vec<[f64; 3]>>) {
        let at: Vec<Vec<[f64; 3]>> = us
            .iter()
            .map(|u| {
                let place = |v: &f64| {
                    let (x, y) = (x0 + LONG * u, WIDE * v);
                    [x, y0 + y, height(wave, x, y) + up]
                };
                vs.iter().map(place).collect()
            })
            .collect();
        let ids: Vec<Vec<usize>> = (at.iter())
            .map(|r| r.iter().map(|p| pen.point(*p)).collect())
            .collect();
        let rows: Vec<String> = ids.iter().map(|r| Pen::refs(r)).collect();
        let ((mu, ku), (mv, kv)) = (distinct(NU), distinct(NV));
        let s = pen.put(format!(
            "B_SPLINE_SURFACE_WITH_KNOTS('',3,3,({}),.UNSPECIFIED.,.F.,.F.,.F.,{mu},{mv},{ku},{kv},.UNSPECIFIED.)",
            rows.join(",")
        ));
        (s, ids, at)
    };
    let (s1, i1, p1) = patch(0.0, 0.0);
    let (s2, i2, p2) = patch(LONG, step);
    let (nu, nv) = (NU - 1, NV - 1);
    // Corners: the roof's along the front (y0) and the back, then the floor's.
    let roof = [&p1[0], &p1[nu], &p2[nu]].map(|r| [r[0], r[nv]]);
    let v = roof.map(|r| r.map(|p| pen.vertex(p)));
    let floor = [0, 2].map(|k| roof[k].map(|p| [p[0], p[1], 0.0]));
    let w = floor.map(|r| r.map(|p| pen.vertex(p)));
    let along = |ids: &[Vec<usize>], j: usize| ids.iter().map(|r| r[j]).collect::<Vec<_>>();
    let front = [
        pen.spline(&along(&i1, 0), [v[0][0], v[1][0]]),
        pen.spline(&along(&i2, 0), [v[1][0], v[2][0]]),
    ];
    let back = [
        pen.spline(&along(&i1, nv), [v[0][1], v[1][1]]),
        pen.spline(&along(&i2, nv), [v[1][1], v[2][1]]),
    ];
    let left = pen.spline(&i1[0], v[0]);
    let ridge = pen.spline(&i1[nu], v[1]);
    let right = pen.spline(&i2[nu], v[2]);
    let post = |pen: &mut Pen, k: usize, j: usize| {
        pen.line([floor[k][j], roof[2 * k][j]], [w[k][j], v[2 * k][j]])
    };
    let posts = [0, 1].map(|k| [0, 1].map(|j| post(pen, k, j)));
    let sill = [0, 1].map(|j| pen.line([floor[0][j], floor[1][j]], [w[0][j], w[1][j]]));
    let ends = [0, 1].map(|k| pen.line(floor[k], w[k]));
    let mut faces = vec![
        pen.face(
            s1,
            &[
                (front[0], true),
                (ridge, true),
                (back[0], false),
                (left, false),
            ],
        ),
        pen.face(
            s2,
            &[
                (front[1], true),
                (right, true),
                (back[1], false),
                (ridge, false),
            ],
        ),
    ];
    let (o, y1) = ([0.0, y0, 0.0], [0.0, y0 + WIDE, 0.0]);
    let (x, y, z) = ([1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]);
    let less = |d: [f64; 3]| d.map(|c: f64| -c);
    let sides = [
        (
            o,
            less(y),
            vec![
                (sill[0], true),
                (posts[1][0], true),
                (front[1], false),
                (front[0], false),
                (posts[0][0], false),
            ],
        ),
        (
            y1,
            y,
            vec![
                (posts[0][1], true),
                (back[0], true),
                (back[1], true),
                (posts[1][1], false),
                (sill[1], false),
            ],
        ),
        (
            o,
            less(x),
            vec![
                (posts[0][0], true),
                (left, true),
                (posts[0][1], false),
                (ends[0], false),
            ],
        ),
        (
            [2.0 * LONG, y0, 0.0],
            x,
            vec![
                (ends[1], true),
                (posts[1][1], true),
                (right, false),
                (posts[1][0], false),
            ],
        ),
        (
            o,
            less(z),
            vec![
                (ends[0], true),
                (sill[1], true),
                (ends[1], false),
                (sill[0], false),
            ],
        ),
    ];
    for (at, normal, edges) in sides {
        let across = if normal[2] == 0.0 { z } else { x };
        let s = pen.plane(at, normal, across);
        faces.push(pen.face(s, &edges));
    }
    let shell = pen.put(format!("CLOSED_SHELL('',{})", Pen::refs(&faces)));
    pen.put(format!("MANIFOLD_SOLID_BREP('{name}',#{shell})"))
}

/// A file of blocks beside each other: the name and the step of each.
pub(crate) fn file(blocks: &[(&str, f64)]) -> Vec<u8> {
    let wave = 3.0;
    let blocks: Vec<Block> = (blocks.iter())
        .map(|&(name, step)| Block { name, step, wave })
        .collect();
    file_stating(Some(1e-2), &blocks)
}

/// The same, stating `accuracy`.
fn file_stating(accuracy: Option<f64>, blocks: &[Block]) -> Vec<u8> {
    let mut pen = Pen::default();
    let solids: Vec<usize> = (blocks.iter().enumerate())
        .map(|(k, b)| block(&mut pen, *b, 50.0 * k as f64))
        .collect();
    finished(pen, accuracy, &solids)
}

/// The file with everything `pen` wrote.
fn finished(mut pen: Pen, accuracy: Option<f64>, solids: &[usize]) -> Vec<u8> {
    let mm = pen.put("(LENGTH_UNIT()NAMED_UNIT(*)SI_UNIT(.MILLI.,.METRE.))".into());
    let stated = accuracy.map_or(String::new(), |a| {
        let m = pen.put(format!(
            "UNCERTAINTY_MEASURE_WITH_UNIT(LENGTH_MEASURE({a:?}),#{mm},'','')"
        ));
        format!("GLOBAL_UNCERTAINTY_ASSIGNED_CONTEXT((#{m}))")
    });
    let c = pen.put(format!(
        "(GEOMETRIC_REPRESENTATION_CONTEXT(3){stated}\
         GLOBAL_UNIT_ASSIGNED_CONTEXT((#{mm}))REPRESENTATION_CONTEXT('',''))"
    ));
    let items = Pen::refs(solids);
    pen.put(format!(
        "ADVANCED_BREP_SHAPE_REPRESENTATION('',{items},#{c})"
    ));
    format!(
        "ISO-10303-21;\nHEADER;\nENDSEC;\nDATA;\n{}ENDSEC;\nEND-ISO-10303-21;\n",
        pen.text
    )
    .into_bytes()
}

/// The control points of the free-form surfaces of `s`, bit by bit.
fn nets(s: &Solid) -> Vec<Vec<[u64; 3]>> {
    let of = |f: &kangal_kernel::brep::Face| match &f.surface {
        Surface::Bspline(b) => Some(
            b.points()
                .iter()
                .map(|p| p.to_array().map(f64::to_bits))
                .collect(),
        ),
        _ => None,
    };
    s.faces.iter().filter_map(of).collect()
}

/// The control points of the two patches as [`block`] writes them.
fn written(y0: f64, step: f64) -> Vec<Vec<[u64; 3]>> {
    written_waving(3.0, y0, step)
}

fn written_waving(wave: f64, y0: f64, step: f64) -> Vec<Vec<[u64; 3]>> {
    let (us, vs) = (knots(NU).1, knots(NV).1);
    [(0.0, 0.0), (LONG, step)]
        .map(|(x0, up)| {
            let mut out = Vec::new();
            for u in &us {
                for v in &vs {
                    let (x, y) = (x0 + LONG * u, WIDE * v);
                    out.push([x, y0 + y, height(wave, x, y) + up].map(f64::to_bits));
                }
            }
            out
        })
        .to_vec()
}

fn volume(s: &Solid) -> f64 {
    kangal_kernel::measure::solid_properties(s).unwrap().volume
}

#[test]
fn faces_that_run_into_each_other_keep_their_gap_and_their_shape() {
    let exact = read(&file(&[("exact", 0.0)]), "a.stp").unwrap();
    assert!(exact.parts[0].solid.edges.iter().all(|e| e.gap == 0.0));
    assert_eq!(exact.remark(), None);
    let step = 6e-4;
    let m = read(&file(&[("near", step)]), "b.stp").unwrap();
    let s = &m.parts[0].solid;
    assert_eq!((s.lumps.len(), s.faces.len(), s.edges.len()), (1, 7, 15));
    // The surfaces are those of the file, control point for control point.
    assert_eq!(nets(s), written(0.0, step));
    let widest = s.edges.iter().map(|e| e.gap).fold(0.0, f64::max);
    println!("widest gap {widest:e}, healed {:?}", m.parts[0].healed);
    assert!(widest > 0.4 * step && widest < 2.0 * step);
    assert!(m.parts[0].healed.surfaces.is_none());
    let note = m.remark().unwrap();
    assert_eq!(note.key, "note_step_healed");
    assert!(
        note.detail.contains("no surface was changed"),
        "{}",
        note.detail
    );
    // The second half is that much higher.
    let more = volume(s) - volume(&exact.parts[0].solid);
    assert!((more - step * LONG * WIDE).abs() < 0.1, "{more}");
    // It closes to a skin of triangles without a hole.
    let mesh = kangal_kernel::tess::tessellate(s);
    let mut sides = std::collections::HashMap::new();
    for t in &mesh.tris {
        let at = |k: usize| t.p[k % 3].to_array().map(f64::to_bits);
        for k in 0..3 {
            *sides.entry((at(k), at(k + 1))).or_insert(0) += 1;
        }
    }
    assert!(sides
        .iter()
        .all(|((a, b), n)| sides.get(&(*b, *a)) == Some(n)));
}

#[test]
fn a_solid_that_does_not_hold_together_leaves_the_others() {
    let faces = RefCell::new(Vec::new());
    let tell = |r: Reached| {
        faces
            .borrow_mut()
            .push((r.solid.to_owned(), r.done, r.faces))
    };
    let bytes = file(&[("good", 3e-4), ("broken", 0.4), ("last", 0.0)]);
    let m = read_telling(&bytes, "c.stp", Taking::default(), &tell).unwrap();
    let names: Vec<_> = m.parts[0].bodies().map(|b| b.0.unwrap()).collect();
    assert_eq!(names, ["good", "last"]);
    let s = &m.parts[0].whole();
    assert_eq!((s.lumps.len(), s.faces.len()), (2, 14));
    assert_eq!(nets(s), [written(0.0, 3e-4), written(100.0, 0.0)].concat());
    let names: Vec<&str> = m.refused.iter().map(|r| r.name.as_str()).collect();
    assert_eq!(names, ["broken"]);
    let note = m.remark().unwrap();
    assert_eq!(note.key, "note_step_left_out");
    assert!(note.detail.contains("broken: left out"), "{}", note.detail);
    let faces = faces.into_inner();
    assert_eq!(faces.len(), 21);
    assert_eq!(faces[7], ("broken".to_owned(), 0, 7));
    // Alone it is the reason why nothing opens.
    let e = read(&file(&[("broken", 0.4)]), "d.stp").unwrap_err();
    assert_eq!(e.key, "err_step_bad_solid");
}

#[test]
fn reading_stops_when_it_is_asked_to() {
    let bytes = file(&[("one", 0.0), ("two", 0.0)]);
    let check: interrupt::Check = Arc::new(|| true);
    assert!(interrupt::run(Some(check), || read(&bytes, "e.stp")).is_err());
    assert!(read(&bytes, "e.stp").is_ok());
}

const EXACT: Taking = Taking {
    exact: true,
    unit: super::super::LengthUnit::Mm,
    skip_surfaces: false,
    skip_curves: false,
};

/// Reads with the choice and without it.
fn both_ways(bytes: &[u8]) -> [Result<Model, ImportError>; 2] {
    [EXACT, Taking::default()].map(|how| read_telling(bytes, "f.stp", how, &|_| ()))
}

#[test]
fn a_flat_free_form_stays_one_when_surfaces_are_kept_as_in_the_file() {
    let flat = Block {
        name: "flat",
        step: 0.0,
        wave: 0.0,
    };
    let [exact, usual] = both_ways(&file_stating(None, &[flat])).map(Result::unwrap);
    // Kept: every control point is the file's, and there is nothing to say.
    assert_eq!(nets(&exact.parts[0].solid), written_waving(0.0, 0.0, 0.0));
    assert_eq!(exact.remark(), None);
    // Otherwise the two patches are planes, which is said although they are
    // that to the last digits.
    let part = &usual.parts[0];
    assert_eq!(nets(&part.solid), Vec::<Vec<[u64; 3]>>::new());
    let taken = part.healed.surfaces.recognised;
    assert!(taken.count == 2 && taken.most < 1e-8, "{taken:?}");
    let note = usual.remark().unwrap().detail;
    assert!(note.contains("2 surfaces are planes"), "{note}");
    // The shape is the same.
    let [a, b] = [&exact, &usual].map(|m| volume(&m.parts[0].solid));
    assert!((a - b).abs() < 1e-6 * b, "{a} {b}");
}

#[test]
fn the_accuracy_the_file_states_is_how_far_an_edge_may_lie_off() {
    let near = |step: f64| Block {
        name: "near",
        step,
        wave: 3.0,
    };
    let read_at = |accuracy, step| read(&file_stating(accuracy, &[near(step)]), "g.stp");
    // Coarser than the usual hundredth: it opens, and the notice says why.
    let m = read_at(Some(0.025), 0.02).unwrap();
    let note = m.remark().unwrap().detail;
    assert!(
        note.contains("2.5e-2 mm") && note.contains("the file states"),
        "{note}"
    );
    assert_eq!(nets(&m.parts[0].solid), written(0.0, 0.02));
    // Finer than the shape is, as many files state: it opens within the usual
    // hundredth, and the notice says both numbers.
    let m = read_at(Some(1e-6), 6e-4).unwrap();
    assert_eq!(nets(&m.parts[0].solid), written(0.0, 6e-4));
    assert!(m.parts[0].healed.gaps > 0);
    let widest = format!(
        "{:.1e} mm off their faces, more than",
        m.parts[0].healed.widest
    );
    let note = m.remark().unwrap().detail;
    assert!(
        note.contains(&widest) && note.contains("states 1.0e-6 mm"),
        "{note}"
    );
    // Wider than that is refused where the file says nothing, or less.
    for accuracy in [None, Some(1e-4)] {
        let e = read_at(accuracy, 0.02).unwrap_err();
        assert_eq!(e.key, "err_step_bad_solid");
        assert!(e.detail.contains("mm off its faces"), "{}", e.detail);
    }
    // No statement makes a gap of a millimetre a matter of accuracy.
    assert!(read_at(Some(2.0), 1.0).is_err());
    let m = read_at(None, 6e-4).unwrap();
    let note = m.remark().unwrap().detail;
    assert!(note.contains("the file states no accuracy"), "{note}");
}

/// A post with a wavy skin that closes on itself but for `open` mm: its two
/// ends are flat.
fn post(open: f64) -> (Vec<u8>, Vec<[f64; 3]>) {
    post_stating(1e-2, open)
}

/// The same, stating `accuracy`.
fn post_stating(accuracy: f64, open: f64) -> (Vec<u8>, Vec<[f64; 3]>) {
    let mut pen = Pen::default();
    let around = 24;
    let row = |z: f64| -> Vec<[f64; 3]> {
        let at = |k: usize| {
            let a = std::f64::consts::TAU * (k % around) as f64 / around as f64;
            let r = 10.0 + 0.6 * (3.0 * a).sin();
            [r * a.cos(), r * a.sin(), z]
        };
        (0..=around).map(at).collect()
    };
    let rows = [row(0.0), row(20.0)];
    // The edges close; the last points of the skin lie beside the first.
    let mut net: Vec<[[f64; 3]; 2]> = (0..=around).map(|k| [rows[0][k], rows[1][k]]).collect();
    net[around].iter_mut().for_each(|p| p[1] += open);
    let refs: Vec<String> = net
        .iter()
        .map(|r| Pen::refs(&r.map(|p| pen.point(p))))
        .collect();
    let (many, at) = distinct(around + 1);
    let skin = pen.put(format!(
        "B_SPLINE_SURFACE_WITH_KNOTS('',3,1,({}),.UNSPECIFIED.,.T.,.F.,.F.,{many},(2,2),{at},(0.,1.),.UNSPECIFIED.)",
        refs.join(",")
    ));
    let v = [0, 1].map(|j| pen.vertex(rows[j][0]));
    let rims = [0, 1].map(|j| {
        let points: Vec<usize> = rows[j].iter().map(|p| pen.point(*p)).collect();
        pen.spline(&points, [v[j]; 2])
    });
    let seam = pen.line([rows[0][0], rows[1][0]], v);
    let (x, z) = ([1.0, 0.0, 0.0], [0.0, 0.0, 1.0]);
    let floor = pen.plane([0.0; 3], [0.0, 0.0, -1.0], x);
    let roof = pen.plane([0.0, 0.0, 20.0], z, x);
    let faces = [
        pen.face(
            skin,
            &[
                (rims[0], true),
                (seam, true),
                (rims[1], false),
                (seam, false),
            ],
        ),
        pen.face(floor, &[(rims[0], false)]),
        pen.face(roof, &[(rims[1], true)]),
    ];
    let shell = pen.put(format!("CLOSED_SHELL('',{})", Pen::refs(&faces)));
    let solid = pen.put(format!("MANIFOLD_SOLID_BREP('post',#{shell})"));
    (
        finished(pen, Some(accuracy), &[solid]),
        net.into_iter().flatten().collect(),
    )
}

/// A file that states less than its points keep: it opens as one that states
/// a hundredth does.
#[test]
fn a_skin_that_nearly_closes_opens_whatever_accuracy_is_stated() {
    let [fine, usual] = [1e-6, 1e-2].map(|accuracy| {
        let m = read(&post_stating(accuracy, 3e-4).0, "h.stp").unwrap();
        m.parts[0].solid.clone()
    });
    assert!((volume(&fine) - volume(&usual)).abs() < 1e-2);
}

#[test]
fn a_skin_that_nearly_closes_is_joined_and_said_or_left_as_it_is() {
    let bits = |p: &[f64; 3]| p.map(f64::to_bits);
    // One that closes needs nothing: all its points are the file's.
    let (bytes, points) = post(0.0);
    for m in both_ways(&bytes).map(Result::unwrap) {
        let own = nets(&m.parts[0].solid);
        assert!(points.iter().all(|p| own[0].contains(&bits(p))));
        assert!(m.parts[0].healed.surfaces.is_none());
        assert_eq!(m.remark(), None);
    }
    for open in [2e-7, 3e-4] {
        let (bytes, points) = post(open);
        let [exact, usual] = both_ways(&bytes);
        // Joined: the last points are the first; count and distance are said,
        // below the modelling tolerance too.
        let m = usual.unwrap();
        let joined = m.parts[0].healed.surfaces.joined;
        assert_eq!(joined.count, 1);
        assert!((joined.most - open).abs() < 1e-3 * open, "{joined:?}");
        let note = m.remark().unwrap().detail;
        assert!(note.contains("1 surfaces closed on themselves"), "{note}");
        // Kept: every point is the file's, or the solid is refused by name
        // with this as a reason. Never a changed surface.
        match exact {
            Ok(m) => {
                let own = nets(&m.parts[0].solid);
                let file: Vec<_> = points.iter().map(bits).collect();
                assert_eq!(own, [file]);
                assert!(m.parts[0].healed.surfaces.is_none());
            }
            Err(e) => {
                assert_eq!(e.key, "err_step_bad_solid");
                assert!(
                    e.detail.contains("left as the file has them"),
                    "{}",
                    e.detail
                );
            }
        }
    }
}
