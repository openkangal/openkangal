// SPDX-License-Identifier: AGPL-3.0-or-later
//! Sections that do not follow the plane and the parts (docs/design/assembly.md,
//! "Held sections"): the picture stands until it is asked for anew.

use crate::command::{Cx, Field, FieldValue};
use crate::export::sheet2d::hatch_lines;
use crate::i18n::tr;
use crate::kept_cuts::held::{same_picture, HeldCut, HeldPlane, Renewal};
use glam::{DVec2, DVec3};

pub(super) const RENEWAL: &str = "f_sec_renewal";
pub(super) const ANEW: &str = "f_sec_anew";
const WAYS: &[&str] = &["asm_sec_follows", "asm_sec_on_click", "asm_sec_held"];

/// Lines of the hatch across the picture.
const LINES: f64 = 40.0;

#[derive(Default)]
pub(super) struct Hold {
    renewal: Renewal,
    /// What is shown when it does not follow.
    planes: Vec<HeldPlane>,
    /// The product gives another picture by now (`OnClick`).
    old: bool,
    /// It was asked for anew.
    anew: bool,
    hatch: Vec<[DVec3; 2]>,
    /// What the view says beside it.
    label: Option<(DVec3, String)>,
}

impl Hold {
    pub fn from_kept(cut: Option<HeldCut>) -> Self {
        let cut = cut.map(|c| (c.renewal, c.planes));
        let (renewal, planes) = cut.unwrap_or_default();
        Hold {
            renewal,
            planes,
            ..Self::default()
        }
    }

    pub fn as_kept(&self) -> Option<HeldCut> {
        (self.renewal != Renewal::Follows).then(|| HeldCut {
            renewal: self.renewal,
            planes: self.planes.clone(),
        })
    }

    /// A picture is shown that stays when the plane moves.
    pub fn stands(&self) -> bool {
        self.renewal != Renewal::Follows && !self.planes.is_empty()
    }

    /// Is the cut of the product as it is of any use?
    pub fn asks(&self) -> bool {
        self.renewal != Renewal::Held || self.anew || self.planes.is_empty()
    }

    /// What is shown, `now` being the cut as the product gives it; `failed`:
    /// it gave none, and a picture that is there is not lost for it.
    pub fn shown(&mut self, cx: &Cx, now: Vec<HeldPlane>, failed: bool) -> Vec<HeldPlane> {
        let anew = std::mem::take(&mut self.anew) || self.planes.is_empty();
        self.hatch.clear();
        self.label = None;
        if self.renewal == Renewal::Follows {
            self.planes.clear();
            return now;
        }
        if anew && !failed {
            self.planes = now;
            self.old = false;
        } else {
            let compared = self.renewal == Renewal::OnClick;
            self.old = compared && (failed || !same_picture(&self.planes, &now));
        }
        self.dress(cx);
        self.planes.clone()
    }

    /// The hatch, one way and the other from body to body, and the word beside
    /// the first plane.
    fn dress(&mut self, cx: &Cx) {
        for plane in &self.planes {
            let Some((lo, hi)) = plane.bounds() else {
                continue;
            };
            let frame = plane.frame();
            let to_3d = |p: DVec2| frame.origin + frame.x * p.x + frame.y * p.y;
            if self.label.is_none() {
                let word = match (self.renewal, self.old) {
                    (Renewal::Held, _) => "asm_sec_says_held",
                    (_, true) => "asm_sec_says_old",
                    (_, false) => "asm_sec_says_current",
                };
                let word = tr(cx.options.language, word).to_owned();
                self.label = Some((to_3d(hi), word));
            }
            let spacing = (hi - lo).length() / LINES;
            for (k, body) in plane.bodies.iter().enumerate() {
                let slope = if k % 2 == 0 { 1.0 } else { -1.0 };
                let angle = slope * std::f64::consts::FRAC_PI_4;
                for face in &body.faces {
                    let lines = hatch_lines(face, angle, spacing);
                    let lines = lines.into_iter().map(|(a, b)| [to_3d(a), to_3d(b)]);
                    self.hatch.extend(lines);
                }
            }
        }
    }

    pub fn hatch(&self) -> &[[DVec3; 2]] {
        &self.hatch
    }

    pub fn label(&self) -> Vec<(DVec3, String)> {
        self.label.iter().cloned().collect()
    }

    pub fn field(&self) -> Field {
        Field {
            key: RENEWAL,
            value: FieldValue::Choice {
                options: WAYS,
                selected: self.renewal as usize,
            },
        }
    }

    /// Make Anew: pale while the picture is known to be the one of now.
    pub fn button(&self) -> Option<Field> {
        (self.renewal != Renewal::Follows).then(|| Field {
            key: ANEW,
            value: FieldValue::Button {
                enabled: self.renewal == Renewal::Held || self.old,
            },
        })
    }

    pub fn choose(&mut self, selected: usize) {
        self.renewal = match selected {
            0 => Renewal::Follows,
            1 => Renewal::OnClick,
            _ => Renewal::Held,
        };
    }

    pub fn ask_anew(&mut self) {
        self.anew = true;
    }
}
