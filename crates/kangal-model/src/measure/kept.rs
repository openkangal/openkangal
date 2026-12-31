// SPDX-License-Identifier: AGPL-3.0-or-later
//! The measures of solids, remembered: front ends read them with every state
//! (the MCP server reports every body's volume and mass after a call) and a
//! free-form solid takes seconds to integrate. One memory for all threads: an
//! update on a worker measures for the window.

use kangal_kernel::brep::Solid;
use kangal_kernel::curve::Curve;
use kangal_kernel::measure::{solid_measures, MassProperties, SolidProperties};
use kangal_kernel::surface::Surface;
use std::collections::HashMap;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::sync::{LazyLock, Mutex, PoisonError};

/// Solids remembered. Far above the bodies of a document: with fewer places
/// than bodies, reading them in turn finds none of them.
const KEPT: usize = 1 << 16;

type Measures = Option<(SolidProperties, MassProperties)>;

static MEASURES: LazyLock<Mutex<HashMap<u64, Measures>>> = LazyLock::new(Mutex::default);

/// Volume, surface area and centre of gravity of a solid
/// ([`kangal_kernel::measure::solid_properties`]).
pub fn solid_properties(solid: &Solid) -> Option<SolidProperties> {
    measures(solid).map(|m| m.0)
}

/// Those and the second moments of its volume
/// ([`kangal_kernel::measure::solid_mass_properties`]).
pub fn solid_mass_properties(solid: &Solid) -> Option<MassProperties> {
    measures(solid).map(|m| m.1)
}

fn measures(solid: &Solid) -> Measures {
    let key = fingerprint(solid);
    let kept = || MEASURES.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(hit) = kept().get(&key) {
        return *hit;
    }
    // Not under the lock: two threads may measure the same solid once each,
    // but none waits for another's.
    let made = solid_measures(solid);
    let mut kept = kept();
    if kept.len() >= KEPT {
        kept.clear();
    }
    kept.insert(key, made);
    made
}

/// A hash of everything that decides a solid's measures.
fn fingerprint(solid: &Solid) -> u64 {
    let mut h = DefaultHasher::new();
    for v in &solid.vertices {
        v.to_array().map(f64::to_bits).hash(&mut h);
    }
    for e in &solid.edges {
        (e.start, e.end, e.t0.to_bits(), e.t1.to_bits(), e.seam).hash(&mut h);
        match &e.curve {
            Curve::Intersection(m) => m.points.len().hash(&mut h),
            // As text a spline of many points takes long.
            Curve::Bspline(b) => {
                (b.degree(), b.is_periodic()).hash(&mut h);
                b.knots().iter().for_each(|k| k.to_bits().hash(&mut h));
                for p in b.points() {
                    p.to_array().map(f64::to_bits).hash(&mut h);
                }
                for w in b.weights().into_iter().flatten() {
                    w.to_bits().hash(&mut h);
                }
            }
            other => format!("{other:?}").hash(&mut h),
        }
    }
    for f in &solid.faces {
        match &f.surface {
            Surface::Bspline(b) => b.digest().hash(&mut h),
            other => format!("{other:?}").hash(&mut h),
        }
        f.reversed.hash(&mut h);
        for ce in f.loops.iter().flatten() {
            (ce.edge, ce.reversed).hash(&mut h);
        }
    }
    h.finish()
}

#[cfg(test)]
mod tests {
    use super::*;
    use kangal_kernel::geom::Frame;
    use kangal_kernel::primitive::make_box;

    /// A second question about the same solid is answered from memory, also
    /// on another thread, and the answers are those of the kernel.
    #[test]
    fn a_solid_is_measured_once() {
        let mut solid = make_box(&Frame::WORLD, 3.0, 4.0, 5.0).unwrap();
        let first = solid_mass_properties(&solid).unwrap();
        assert!((first.volume - 60.0).abs() < 1e-9);
        let key = fingerprint(&solid);
        let same = solid.clone();
        let other = std::thread::spawn(move || (fingerprint(&same), solid_properties(&same)));
        let (there, props) = other.join().unwrap();
        assert_eq!(there, key);
        assert_eq!(props.unwrap().volume, first.volume);
        assert!(MEASURES.lock().unwrap().contains_key(&key));
        solid.vertices[0].x += 1.0;
        assert_ne!(fingerprint(&solid), key);
    }

    /// Bodies read in turn again and again, as the summary after every call
    /// of an agent does: with eight places a ninth body emptied the cache on
    /// each round, and an aircraft of nine bodies took 25 s for a click.
    #[test]
    fn the_properties_of_every_body_are_kept() {
        let bodies: Vec<_> = (1..=40)
            .map(|k| make_box(&Frame::WORLD, f64::from(k), 1.0, 1.0).unwrap())
            .collect();
        for (k, b) in bodies.iter().enumerate() {
            let v = solid_properties(b).unwrap().volume;
            assert!((v - (k + 1) as f64).abs() < 1e-9, "body {k}: {v}");
        }
        {
            let kept = MEASURES.lock().unwrap();
            for b in &bodies {
                assert!(kept.contains_key(&fingerprint(b)));
            }
        }
    }
}
