// SPDX-License-Identifier: AGPL-3.0-or-later
//! Smaller elements around the front of a crack, the others as they are:
//! the longest edge of an element that is too large is divided, after those
//! that are longer still around it (M. C. Rivara, 1984).

use super::contour::Contour;
use super::net::Net;
use super::Asked;
use crate::error::CrackError;

/// An edge up to this much longer than wanted stays.
const LONGER: f64 = 1.3;
/// So much larger may elements become with the distance from the front.
const GROWTH: f64 = 0.4;
/// Within so many sizes of the front they are all small.
const CORE: f64 = 2.0;

/// The longest edge wanted `far` from the front.
fn wanted(size: f64, far: f64) -> f64 {
    LONGER * (size + GROWTH * (far - CORE * size).max(0.0))
}

pub(super) fn refine(net: &mut Net, contour: &Contour, asked: &Asked) -> Result<(), CrackError> {
    let is_too_large = |net: &Net, tet: u32| {
        let long = net.longest(tet).0.sqrt();
        // Its next point may be nearer than its middle.
        let middle = net.corners(tet).iter().sum::<glam::DVec3>() / 4.0;
        long > wanted(asked.size, 0.0)
            && long > wanted(asked.size, contour.distance(middle) - 0.25 * long)
    };
    let mut open: Vec<u32> = (0..net.tets.len() as u32)
        .filter(|t| is_too_large(net, *t))
        .collect();
    while let Some(tet) = open.pop() {
        if (asked.stopped)() {
            return Err(CrackError::Stopped);
        }
        if !is_too_large(net, tet) {
            continue;
        }
        let mut longest = net.longest(tet);
        loop {
            let around = net.around(longest.1).into_iter();
            let more = around.map(|t| net.longest(t)).find(|l| {
                let order = l.0.total_cmp(&longest.0).then(l.1.cmp(&longest.1));
                order.is_gt()
            });
            match more {
                Some(l) => longest = l,
                None => break,
            }
        }
        let new = net.split(longest.1, 0.5);
        if net.nodes.len() > asked.most_nodes {
            return Err(CrackError::Mesh(
                "the elements at the front of the crack are too small for a mesh of this part: \
                 take larger ones"
                    .into(),
            ));
        }
        open.push(tet);
        open.extend(&net.at[new as usize]);
    }
    Ok(())
}
