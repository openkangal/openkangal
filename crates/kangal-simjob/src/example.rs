// SPDX-License-Identifier: AGPL-3.0-or-later
//! The example of a [`Job`]: the steady temperature of a rod heated evenly
//! along its length, both ends held at zero. Small, with a known answer
//! `T(x) = q x (L - x) / (2 k)`, which linear elements meet exactly at their
//! nodes. See `docs/design/simulation-jobs.md`.

use crate::{CodecError, Decoder, Encoder, Job, JobFailure, Watch};

/// A rod heated evenly, its ends held at the reference temperature.
#[derive(Clone, Debug, PartialEq)]
pub struct HeatedRod {
    /// mm.
    pub length: f64,
    /// Conductivity, mW/(mm K).
    pub conductivity: f64,
    /// Heat made in the material, mW/mm³.
    pub heat: f64,
    pub elements: u32,
}

/// The temperature above that of the ends, K, at evenly spaced nodes.
#[derive(Clone, Debug, PartialEq)]
pub struct RodTemperature {
    pub nodes: Vec<f64>,
}

impl Job for HeatedRod {
    const NAME: &'static str = "heated_rod";
    type Output = RodTemperature;

    fn encode(&self, to: &mut Encoder) -> Result<(), CodecError> {
        to.f64(self.length);
        to.f64(self.conductivity);
        to.f64(self.heat);
        to.u32(self.elements);
        Ok(())
    }

    fn decode(from: &mut Decoder<'_>) -> Result<HeatedRod, CodecError> {
        Ok(HeatedRod {
            length: from.f64()?,
            conductivity: from.f64()?,
            heat: from.f64()?,
            elements: from.u32()?,
        })
    }

    fn run(self, watch: &Watch<'_>) -> Result<RodTemperature, JobFailure> {
        let positive = |v: f64| v.is_finite() && v > 0.0;
        if !positive(self.length) || !positive(self.conductivity) || !self.heat.is_finite() {
            return Err(JobFailure::Refused(
                "the rod needs a positive length and conductivity and a finite heat".into(),
            ));
        }
        if self.elements < 2 {
            return Err(JobFailure::Refused("the rod needs two elements".into()));
        }
        let n = self.elements as usize;
        let h = self.length / n as f64;
        watch.log(&format!("{n} elements of {h} mm"));

        // -T[i-1] + 2 T[i] - T[i+1] = q h² / k at the inner nodes, by
        // elimination down and substitution back.
        let right = self.heat * h * h / self.conductivity;
        watch.stage("Eliminate", 0, 2)?;
        let mut upper = vec![0.0; n + 1];
        let mut value = vec![0.0; n + 1];
        for i in 1..n {
            let pivot = 2.0 - upper[i - 1];
            upper[i] = 1.0 / pivot;
            value[i] = (right + value[i - 1]) / pivot;
            if i % 1024 == 0 {
                watch.progress(i as f64 / n as f64)?;
            }
        }
        watch.stage("Substitute", 1, 2)?;
        for i in (1..n).rev() {
            value[i] += upper[i] * value[i + 1];
            if i % 1024 == 0 {
                watch.progress(1.0 - i as f64 / n as f64)?;
            }
        }
        Ok(RodTemperature { nodes: value })
    }

    fn encode_output(output: &RodTemperature, to: &mut Encoder) -> Result<(), CodecError> {
        to.f64s(&output.nodes);
        Ok(())
    }

    fn decode_output(from: &mut Decoder<'_>) -> Result<RodTemperature, CodecError> {
        Ok(RodTemperature {
            nodes: from.f64s()?,
        })
    }
}
