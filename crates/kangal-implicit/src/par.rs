// SPDX-License-Identifier: AGPL-3.0-or-later
//! Work spread over the machine's cores where there are threads (not on
//! the web): the searches and meshers hand out independent pieces and put
//! the results back in their order, so the result is the same bits on one
//! thread or many. The threads are the kernel's ([`kangal_geom::parallel`]).

pub use kangal_geom::parallel::{map_with as map, threads};
