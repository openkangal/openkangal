// SPDX-License-Identifier: AGPL-3.0-or-later
//! Parameters of a Volute (docs/design/volute.md): every dimension of its
//! definition. Those its wheel gives are not used while it follows one.

use super::{d, FieldDesc, Slot};
use crate::params::ParamKind::{Angle, Length, Real};
use crate::volute::Volute;

pub(super) fn rows(x: &mut Volute) -> Vec<(FieldDesc, Slot<'_>)> {
    let s = &mut x.spec;
    let r = Slot::Real;
    vec![
        (d("Inlet", Length, "f_vo_inlet"), r(&mut s.inlet)),
        (d("Width", Length, "f_vo_width"), r(&mut s.width)),
        (d("Floor", Length, "f_vo_floor"), r(&mut s.floor)),
        (d("FlowAngle", Angle, "f_vo_angle"), r(&mut s.flow_angle)),
        (d("Base", Real, "f_vo_base"), r(&mut s.base)),
        (d("Speed", Real, "f_vo_speed"), r(&mut s.speed)),
        (d("Flank", Angle, "f_vo_flank"), r(&mut s.flank)),
        (d("Tongue", Length, "f_vo_tongue"), r(&mut s.tongue)),
        (d("Outlet", Length, "f_vo_outlet"), r(&mut s.outlet)),
        (
            d("OutletLength", Length, "f_vo_outlet_length"),
            r(&mut s.outlet_length),
        ),
        (d("Wall", Length, "f_vo_wall"), r(&mut x.wall)),
    ]
}
