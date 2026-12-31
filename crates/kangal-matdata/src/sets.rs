// SPDX-License-Identifier: AGPL-3.0-or-later
//! Values that belong to one law, each given or not
//! (docs/design/material-data.md, "Laws").

use crate::value::Value;
use serde::{Deserialize, Serialize};

/// A struct of optional values that can also be walked through in order.
macro_rules! value_set {
    ($(#[$doc:meta])* $name:ident { $($(#[$field_doc:meta])* $field:ident,)* }) => {
        $(#[$doc])*
        #[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
        #[serde(deny_unknown_fields)]
        pub struct $name {
            $(
                $(#[$field_doc])*
                #[serde(default, skip_serializing_if = "Option::is_none")]
                pub $field: Option<Value>,
            )*
        }

        impl $name {
            pub fn is_empty(&self) -> bool {
                self.parts().iter().all(|v| v.is_none())
            }

            pub(crate) fn parts(&self) -> Vec<&Option<Value>> {
                vec![$(&self.$field,)*]
            }

            pub(crate) fn parts_mut(&mut self) -> Vec<&mut Option<Value>> {
                vec![$(&mut self.$field,)*]
            }
        }
    };
}

value_set! {
    /// Life over the strain amplitude after Coffin and Manson:
    /// `strength / E (2N)^strength_exponent + ductility (2N)^ductility_exponent`.
    StrainLife {
        /// Fatigue strength coefficient, a stress.
        strength,
        /// Below zero.
        strength_exponent,
        /// Fatigue ductility coefficient.
        ductility,
        /// Below zero.
        ductility_exponent,
    }
}

value_set! {
    /// The curve through the tips of the settled loops:
    /// `strain = s / E + (s / strength)^(1 / exponent)`.
    CyclicCurve {
        /// Cyclic strength coefficient, a stress.
        strength,
        /// Cyclic hardening exponent, up to 1.
        exponent,
    }
}

value_set! {
    /// How many times its slow yield stress a metal carries at a speed `v` of
    /// the plastic strain, by one of two laws: `1 + (v / reference)^(1 /
    /// exponent)` (Cowper and Symonds 1957) or `1 + factor ln(v / from)`, 1
    /// below `from` (Johnson and Cook 1983).
    FastFlow {
        /// A speed, 1/s.
        reference,
        exponent,
        factor,
        /// The speed of the test the stress-strain curve comes from, 1/s. Not
        /// given: 1.
        from,
    }
}

value_set! {
    /// Creep strain `A s^n exp(-Q / (R T)) t^p`, with the stress in MPa and
    /// the time in hours.
    CreepRate {
        /// ln A: A itself is a number of dozens of digits.
        log_factor,
        /// n.
        stress_exponent,
        /// Q, an energy per mole.
        activation,
        /// p, up to 1. Not given: 1, a constant rate.
        time_exponent,
    }
}

value_set! {
    /// Energy of rubber `c10 (I1 - 3) + c01 (I2 - 3) + c20 (I1 - 3)^2 +
    /// c30 (I1 - 3)^3`, the sum of `m / a (l1^a + l2^a + l3^a - 3)` over up to
    /// three pairs, and `bulk / 2 (J - 1)^2`. All but the exponents `a` are
    /// stresses. Of `c10` and the first pair one is needed.
    Rubber {
        c10,
        /// Not given: 0 (Neo-Hooke).
        c01,
        /// Bulk modulus. Not given: the material keeps its volume.
        bulk,
        /// Yeoh. Not given: 0, as the next one.
        c20,
        c30,
        /// Ogden, first pair.
        m1,
        a1,
        m2,
        a2,
        m3,
        a3,
        /// Softens on the first pull (Ogden and Roxburgh 1999): r, above 1, is
        /// how strongly. Not given: it does not.
        soft_ratio,
        /// The energy per volume over which it softens, a stress.
        soft_energy,
        /// What the largest energy so far adds to that, a share of it. Not
        /// given: 0.
        soft_share,
        /// Cords in it that only pull: their energy is
        /// `stiffness / (2 growth) (exp(growth (I - 1)^2) - 1)`, with the
        /// square I of the stretch along them. Not given: none.
        cord_stiffness,
        /// How they get stiffer; not given: 0.
        cord_growth,
        /// Their direction on the axes of the part, of any length.
        cord_x,
        cord_y,
        cord_z,
    }
}

value_set! {
    /// How the stress dies away while the material is held (a Prony series):
    /// each share of the stress at once goes with its own time. The shares add
    /// up to less than 1; what they leave stays. The change of volume does
    /// not relax.
    Relaxation {
        share1,
        time1,
        share2,
        time2,
        share3,
        time3,
        share4,
        time4,
        share5,
        time5,
        share6,
        time6,
        /// The times are those at `shift_from`, a temperature; at another one
        /// they are shorter or longer (Williams, Landel and Ferry 1955):
        /// `lg a = -shift1 (T - from) / (shift2 + T - from)`. Not given: the
        /// same at every temperature.
        shift1,
        /// A difference of temperatures.
        shift2,
        shift_from,
        /// Below `shift_from`, or everywhere when `shift1` is not given: an
        /// energy per mole after Arrhenius.
        shift_energy,
    }
}

value_set! {
    /// Viscosity of a gas after Sutherland:
    /// `viscosity (T / reference)^1.5 (reference + constant) / (T + constant)`.
    Sutherland {
        /// At the reference temperature.
        viscosity,
        /// A temperature.
        reference,
        /// A temperature.
        constant,
    }
}

value_set! {
    /// Growth of a crack in each cycle after Paris: `factor range^exponent`,
    /// metres over the range of the stress intensity in `MPa.m^0.5`
    /// (docs/design/cracks.md, "Growth").
    CrackGrowth {
        /// C, for a load that comes from nothing and goes.
        factor,
        /// m.
        exponent,
        /// g of Walker, above 0 up to 1: a load ratio R above 0 counts as a range
        /// `1 / (1 - R)^(1 - g)` times as large. Not given: R does not count.
        ratio_weight,
        /// The range below which nothing grows, at a load ratio of 0.
        threshold,
        /// The same at 0.5 and above. Not given: as at 0.
        least_threshold,
    }
}

value_set! {
    /// Strengths along the material axes, each a stress above zero: pulled
    /// and pressed along an axis, and sheared in the plane of two.
    StrengthAlong {
        pull_x,
        pull_y,
        pull_z,
        push_x,
        push_y,
        push_z,
        shear_yz,
        shear_xz,
        shear_xy,
    }
}

value_set! {
    /// Hardness by the scale it was measured on. The scales do not convert
    /// into each other, so each has its own number.
    Hardness {
        brinell,
        vickers,
        rockwell_c,
        shore_d,
    }
}

value_set! {
    /// How the melt of a plastic flows after Cross, with the temperature after
    /// Williams, Landel and Ferry (docs/design/moulding.md, "The melt"):
    /// `v = r / (1 + (r rate / limit)^(1 - exponent))` with
    /// `r = viscosity exp(-fall (T - T0) / (span + T - reference))` and
    /// `T0 = reference + by_pressure p`.
    MeltFlow {
        /// 0 to 1.
        exponent,
        /// The stress at which it starts to thin.
        limit,
        /// At rest, at the reference temperature.
        viscosity,
        reference,
        /// Not given: pressure does not count.
        by_pressure,
        fall,
        span,
        /// Below it nothing flows.
        freezes,
        /// Not given: that of the material.
        conductivity,
        /// Not given: from the density and the heat capacity of the material.
        capacity,
    }
}

value_set! {
    /// The room a plastic takes over pressure and temperature, after Tait in
    /// two domains; the names are those of the law
    /// (docs/design/moulding.md, "The melt").
    MeltVolume {
        b1m,
        b2m,
        b3m,
        b4m,
        b1s,
        b2s,
        b3s,
        b4s,
        b5,
        b6,
        /// Of crystals; not given: 0, as the next two.
        b7,
        b8,
        b9,
    }
}
