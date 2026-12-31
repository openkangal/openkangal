// SPDX-License-Identifier: AGPL-3.0-or-later
//! Results of the last long operations on solids, found again by what they
//! were made from (docs/design/long-operations.md, "The same result is
//! computed once").
//!
//! A dialog's preview, its check at OK and the update after it run the same
//! kernel operation on the same solids, each through its own path and with
//! names of its own put on the result afterwards. The key here is a 128-bit
//! digest of the solids and of the operation's own values, so all three
//! meet, whoever asks. The results are bounded in number and size; those used
//! longest ago go first. A result a stop cut short ([`crate::interrupt`]) is
//! never kept.

use crate::brep::{Edge, Face, Solid};
use crate::curve::Curve;
use crate::intersect::{End, MarchedCurve};
use crate::surface::Surface;
use crate::tess::hash_surface;
use glam::DVec3;
use std::any::Any;
use std::collections::hash_map::DefaultHasher;
use std::collections::HashMap;
use std::fmt::{self, Debug, Write as _};
use std::hash::{Hash, Hasher};
use std::sync::{Arc, Mutex, OnceLock};

/// Two hashers over the same words with different first bytes.
pub(crate) struct Digest(DefaultHasher, DefaultHasher);

impl Hasher for Digest {
    fn write(&mut self, bytes: &[u8]) {
        self.0.write(bytes);
        self.1.write(bytes);
    }

    fn finish(&self) -> u64 {
        self.0.finish()
    }
}

impl fmt::Write for Digest {
    fn write_str(&mut self, s: &str) -> fmt::Result {
        self.write(s.as_bytes());
        Ok(())
    }
}

impl Digest {
    pub fn new() -> Digest {
        let mut d = Digest(DefaultHasher::new(), DefaultHasher::new());
        d.0.write_u8(0x3c);
        d.1.write_u8(0xc3);
        d
    }

    pub fn key(&self) -> u128 {
        (u128::from(self.0.finish()) << 64) | u128::from(self.1.finish())
    }

    pub fn numbers(&mut self, xs: &[f64]) {
        for x in xs {
            self.write_u64(x.to_bits());
        }
    }

    pub fn points(&mut self, ps: &[DVec3]) {
        ps.len().hash(self);
        for p in ps {
            self.point(*p);
        }
    }

    fn point(&mut self, p: DVec3) {
        self.numbers(&p.to_array());
    }

    pub fn curve(&mut self, c: &Curve) {
        std::mem::discriminant(c).hash(self);
        match c {
            Curve::Line(l) => {
                self.point(l.origin);
                self.point(l.dir);
            }
            Curve::Circle(c) => {
                for p in [c.center, c.x, c.y] {
                    self.point(p);
                }
                self.numbers(&[c.radius]);
            }
            Curve::Ellipse(e) => {
                for p in [e.center, e.x, e.y] {
                    self.point(p);
                }
                self.numbers(&[e.a, e.b]);
            }
            Curve::Intersection(m) => crate::intersect::marched_digest::digest(m).hash(self),
            Curve::Spline(s) => {
                for p in [s.frame.origin, s.frame.x, s.frame.y, s.frame.z] {
                    self.point(p);
                }
                let c = &s.curve;
                (c.degree(), c.is_periodic(), c.points().len()).hash(self);
                self.numbers(c.knots());
                for p in c.points() {
                    self.numbers(&p.to_array());
                }
                c.is_rational().hash(self);
                self.numbers(c.weights().unwrap_or(&[]));
            }
            Curve::Bspline(c) => {
                (c.degree(), c.is_periodic(), c.points().len()).hash(self);
                self.numbers(c.knots());
                for p in c.points() {
                    self.point(*p);
                }
                c.is_rational().hash(self);
                self.numbers(c.weights().unwrap_or(&[]));
            }
        }
    }

    /// All `m` holds ([`crate::intersect::marched_digest`] keeps the key).
    pub fn marched(&mut self, m: &MarchedCurve) {
        hash_surface(&m.a, self);
        hash_surface(&m.b, self);
        m.points.len().hash(self);
        for p in &m.points {
            self.point(*p);
        }
        for uv in m.uv_a.iter().chain(&m.uv_b) {
            self.numbers(&uv.to_array());
        }
        self.numbers(&m.params);
        self.numbers(&[m.deviation]);
        for end in [m.start, m.end] {
            std::mem::discriminant(&end).hash(self);
            if let End::Point(p) = end {
                self.point(p);
            }
        }
    }

    /// The curve of `e` and its range.
    pub fn edge(&mut self, e: &Edge) {
        self.curve(&e.curve);
        self.numbers(&[e.t0, e.t1]);
        if e.gap > 0.0 {
            self.numbers(&[e.gap]);
        }
    }

    /// `e` in space: its curve, its range and where its ends are.
    pub fn placed_edge(&mut self, vertices: &[DVec3], e: &Edge) {
        self.edge(e);
        self.point(vertices[e.start]);
        self.point(vertices[e.end]);
    }

    pub fn surface(&mut self, s: &Surface) {
        hash_surface(s, self);
    }

    /// `face` in space: its surface, its side and its loops, whatever the
    /// numbers of its edges and vertices are.
    pub fn placed_face(&mut self, vertices: &[DVec3], edges: &[Edge], face: &Face) {
        self.surface(&face.surface);
        (face.reversed, face.loops.len()).hash(self);
        for lp in &face.loops {
            lp.len().hash(self);
            for ce in lp {
                let e = &edges[ce.edge];
                self.placed_edge(vertices, e);
                (ce.reversed, e.seam).hash(self);
            }
        }
    }

    /// Everything `s` holds, in its order.
    pub fn solid(&mut self, s: &Solid) {
        s.vertices.len().hash(self);
        for p in &s.vertices {
            self.point(*p);
        }
        s.edges.len().hash(self);
        for e in &s.edges {
            self.edge(e);
            (e.start, e.end, e.seam).hash(self);
        }
        s.faces.len().hash(self);
        for f in &s.faces {
            hash_surface(&f.surface, self);
            (f.reversed, f.loops.len()).hash(self);
            for lp in &f.loops {
                lp.len().hash(self);
                for ce in lp {
                    (ce.edge, ce.reversed).hash(self);
                }
            }
        }
        for sh in &s.shells {
            sh.faces.hash(self);
        }
        for l in &s.lumps {
            l.shells.hash(self);
        }
    }
}

struct Entry {
    value: Arc<dyn Any + Send + Sync>,
    size: usize,
    used: u64,
}

#[derive(Default)]
struct Store {
    entries: HashMap<u128, Entry>,
    size: usize,
    clock: u64,
}

/// At most this many results.
const COUNT: usize = 1024;
/// At most about this many vertices, edges and faces in all of them (some
/// 100 MB; the points of a marched curve are shared, not copied).
const SIZE: usize = 400_000;

fn store() -> &'static Mutex<Store> {
    static STORE: OnceLock<Mutex<Store>> = OnceLock::new();
    STORE.get_or_init(Default::default)
}

impl Store {
    fn get(&mut self, key: u128) -> Option<Arc<dyn Any + Send + Sync>> {
        self.clock += 1;
        let e = self.entries.get_mut(&key)?;
        e.used = self.clock;
        Some(e.value.clone())
    }

    fn put(&mut self, key: u128, value: Arc<dyn Any + Send + Sync>, size: usize) {
        if size > SIZE / 2 {
            return;
        }
        self.clock += 1;
        let used = self.clock;
        if let Some(old) = self.entries.insert(key, Entry { value, size, used }) {
            self.size -= old.size;
        }
        self.size += size;
        if self.entries.len() <= COUNT && self.size <= SIZE {
            return;
        }
        // Down to three quarters, so that this is rare.
        let mut by_age: Vec<(u64, u128)> = self.entries.iter().map(|(k, e)| (e.used, *k)).collect();
        by_age.sort_unstable();
        for (_, k) in by_age {
            if self.entries.len() <= COUNT * 3 / 4 && self.size <= SIZE * 3 / 4 {
                break;
            }
            if let Some(e) = self.entries.remove(&k) {
                self.size -= e.size;
            }
        }
    }
}

/// What the operation `op` makes of `solids` with the values `with` (their
/// `Debug` text is part of the key: it must show every value): the result
/// kept from last time, or `make`'s.
pub fn run<T: Clone + Send + Sync + 'static>(
    op: &'static str,
    solids: &[&Solid],
    with: &dyn Debug,
    make: impl FnOnce() -> T,
) -> T {
    let mut d = Digest::new();
    op.hash(&mut d);
    let _ = write!(d, "{with:?}");
    solids.len().hash(&mut d);
    for s in solids {
        d.solid(s);
    }
    let key = d.key();
    let kept = store().lock().ok().and_then(|mut s| s.get(key));
    if let Some(hit) = kept.and_then(|v| v.downcast::<T>().ok()) {
        return T::clone(&hit);
    }
    let made = make();
    if !crate::interrupt::stopped() {
        // The result is about as large as what it was made from.
        let size = solids
            .iter()
            .map(|s| s.vertices.len() + s.edges.len() + s.faces.len())
            .sum::<usize>()
            .max(100);
        let value = Arc::new(made.clone());
        if let Ok(mut s) = store().lock() {
            s.put(key, value, size);
        }
    }
    made
}

/// Lets go of every result kept, here and of the intersections: they hold on
/// to the solids they were made from and to all that was worked out for those.
/// Takes as long as giving back that much memory does; nobody waits for it.
pub fn forget() {
    let kept = store().lock().map(|mut s| std::mem::take(&mut *s));
    drop(kept);
    crate::intersect::forget();
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geom::Frame;
    use crate::primitive::make_cylinder;
    use std::cell::Cell;

    fn cylinder(r: f64) -> Solid {
        let f = Frame::new(DVec3::ZERO, DVec3::Z, DVec3::X).unwrap();
        make_cylinder(&f, r, 10.0).unwrap()
    }

    #[test]
    fn the_same_operation_on_the_same_solid_runs_once() {
        let runs = Cell::new(0);
        let ask = |op, s: &Solid, with: f64| {
            run(op, &[s], &with, || {
                runs.set(runs.get() + 1);
                s.faces.len() as f64 + with
            })
        };
        let s = cylinder(4.25);
        assert_eq!(ask("recent_test", &s, 1.0), 4.0);
        assert_eq!(ask("recent_test", &s.clone(), 1.0), 4.0);
        assert_eq!(runs.get(), 1, "an equal solid is the same solid");
        ask("recent_test", &s, 1.0 + f64::EPSILON);
        ask("recent_test_2", &s, 1.0);
        ask("recent_test", &cylinder(4.25 + 1e-15), 1.0);
        assert_eq!(runs.get(), 4, "the last bit counts, and the operation");
    }

    #[test]
    fn a_stopped_result_is_not_kept() {
        let s = cylinder(4.375);
        {
            let _g = crate::interrupt::install(Some(Arc::new(|| true)));
            assert_eq!(run("recent_stop", &[&s], &(), || 1), 1);
        }
        assert_eq!(run("recent_stop", &[&s], &(), || 2), 2);
        assert_eq!(run("recent_stop", &[&s], &(), || 3), 2);
    }

    #[test]
    fn the_store_drops_what_was_used_longest_ago() {
        let mut s = Store::default();
        for k in 0..COUNT as u128 {
            s.put(k, Arc::new(0u8), 1);
        }
        assert!(s.get(0).is_some());
        s.put(COUNT as u128, Arc::new(0u8), 1);
        assert!(s.entries.len() <= COUNT);
        assert!(s.get(0).is_some(), "used last");
        assert!(s.get(1).is_none());
        // Few but large ones are bounded too.
        for k in 0..10 {
            s.put(10_000 + k, Arc::new(0u8), SIZE / 4);
            assert!(s.size <= SIZE);
        }
    }
}
