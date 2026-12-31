// SPDX-License-Identifier: AGPL-3.0-or-later
//! How the shape of a STEP or IGES file is taken over (docs/design/import.md,
//! "Surfaces are not healed" and "Gaps"): what is asked for, what became of
//! the surfaces, and how far an edge may lie off its faces.

use std::cell::Cell;

/// What the user asks of an import.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Taking {
    /// Surfaces come in exactly as the file has them, control point for
    /// control point: none is joined at its seam, recognised as a plane or a
    /// cylinder, or fitted. A solid that does not hold together that way is
    /// refused by name.
    pub exact: bool,
    /// What the numbers of a STEP file that names no unit are in.
    pub unit: super::LengthUnit,
    /// Leave out the skins that are no solid.
    pub skip_surfaces: bool,
    /// Leave out free curves and points.
    pub skip_curves: bool,
}

/// Faces something happened to, and the greatest distance (mm) it moved one.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Many {
    pub count: usize,
    pub most: f64,
}

impl Many {
    pub fn add(&mut self, mm: f64) {
        self.count += 1;
        self.most = self.most.max(mm);
    }

    pub fn and(self, o: Many) -> Many {
        Many {
            count: self.count + o.count,
            most: self.most.max(o.most),
        }
    }
}

/// What became of the surfaces of a file.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Changes {
    /// Closed on themselves but for a small distance: the last control points
    /// were laid onto the first.
    pub joined: Many,
    /// B-splines that are a plane, a cylinder, a cone, a sphere or a torus,
    /// and were taken as such.
    pub recognised: Many,
    /// Offsets of a B-spline: no B-spline is one, they are fitted.
    pub fitted: Many,
    /// Closed but for a small distance and left so ([`Taking::exact`]): no
    /// change, but the reason why a solid may not hold together.
    pub open: Many,
}

impl Changes {
    pub fn and(self, o: Changes) -> Changes {
        Changes {
            joined: self.joined.and(o.joined),
            recognised: self.recognised.and(o.recognised),
            fitted: self.fitted.and(o.fitted),
            open: self.open.and(o.open),
        }
    }

    /// Is every surface the file's own?
    pub fn is_none(&self) -> bool {
        self.joined.count + self.recognised.count + self.fitted.count == 0
    }

    /// Each kind of change with its count and its greatest distance.
    pub fn said(&self) -> Vec<String> {
        let kinds = [
            (
                self.joined,
                "closed on themselves were joined at the seam over up to",
            ),
            (
                self.recognised,
                "are planes, cylinders, cones, spheres or tori and were taken as such, within",
            ),
            (
                self.fitted,
                "are offsets of a free form and were fitted within",
            ),
        ];
        (kinds.iter().filter(|(m, _)| m.count > 0))
            .map(|(m, what)| format!("{} surfaces {what} {:.1e} mm", m.count, m.most))
            .collect()
    }
}

/// The changes of a reader, noted while it reads.
#[derive(Debug, Default)]
pub struct Log(Cell<Changes>);

impl Log {
    pub fn note(&self, more: Changes) {
        self.0.set(self.0.get().and(more));
    }

    pub fn get(&self) -> Changes {
        self.0.get()
    }

    /// What a refusal has to add: a surface that was left open.
    pub fn why_open(&self) -> Option<String> {
        let open = self.get().open;
        (open.count > 0).then(|| {
            format!(
                "{} surfaces are closed but for up to {:.1e} mm and were left as the file has them",
                open.count, open.most
            )
        })
    }
}

/// What an edge may lie off its faces whatever the file states, mm. Many
/// programs write a far finer accuracy than their shapes have (1e-6 is common).
const UNSAID: f64 = 1e-2;
/// The most it may, however coarse the file says it is, mm. Above what modelling systems
/// write (0.001 mm to a thousandth of an inch, 0.0254 mm), and the finest class
/// of the general tolerances for small sizes (ISO 2768-1, f: 0.05 mm): a wider
/// gap would show in the workpiece, so it is a fault of the shape and no matter
/// of accuracy.
const CEILING: f64 = 5e-2;

/// How far an edge of the file may lie off its faces.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Limit {
    pub mm: f64,
    /// The accuracy the file states, mm.
    pub stated: Option<f64>,
}

impl Limit {
    pub fn of(stated: Option<f64>) -> Limit {
        let stated = stated.filter(|mm| mm.is_finite() && *mm > 0.0);
        Limit {
            mm: stated.unwrap_or(UNSAID).clamp(UNSAID, CEILING),
            stated,
        }
    }

    /// Within which distance points are one at a second try, for a solid that
    /// does not hold together when only those within `merge` are.
    pub fn wider(merge: f64) -> Option<f64> {
        (merge < UNSAID).then_some(UNSAID)
    }

    /// Whether a distance is more than the file promises.
    pub fn is_broken_by(&self, mm: f64) -> bool {
        self.stated.is_some_and(|stated| mm > stated)
    }

    /// The limit and where it comes from, for the notice.
    pub fn said(&self) -> String {
        let why = match self.stated {
            None => "the file states no accuracy".to_owned(),
            Some(mm) if mm > CEILING => format!("the most allowed; the file states {mm:.1e} mm"),
            Some(mm) if mm < UNSAID => format!("the usual limit; the file states {mm:.1e} mm"),
            Some(_) => "the accuracy the file states".to_owned(),
        };
        format!("an edge may lie {:.1e} mm off its faces ({why})", self.mm)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_stated_accuracy_counts_up_to_the_ceiling() {
        assert_eq!(Limit::of(None).mm, 1e-2);
        assert_eq!(Limit::of(Some(0.0)).mm, 1e-2);
        assert_eq!(Limit::of(Some(f64::NAN)).stated, None);
        assert_eq!(Limit::of(Some(2.54e-2)).mm, 2.54e-2);
        // Finer than shapes are as a rule: the usual limit, and both are said.
        let fine = Limit::of(Some(1e-6));
        assert_eq!(fine.mm, 1e-2);
        assert!(fine.is_broken_by(6e-4) && !Limit::of(None).is_broken_by(6e-4));
        let said = fine.said();
        assert!(said.contains("1.0e-2") && said.contains("1.0e-6"), "{said}");
        assert_eq!(
            Limit::of(Some(1e-2)).said(),
            "an edge may lie 1.0e-2 mm off its faces (the accuracy the file states)"
        );
        let wide = Limit::of(Some(0.4));
        assert_eq!(wide.mm, 5e-2);
        assert!(wide.said().contains("4.0e-1"), "{}", wide.said());
    }
}
