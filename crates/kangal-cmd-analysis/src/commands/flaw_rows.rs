// SPDX-License-Identifier: AGPL-3.0-or-later
//! The rows of Bodies for the holes a scan shows (docs/design/scan-flaws.md).

use super::analysis_values::row;
use crate::analysis::{AnalysedBody, Flaws, MOST_ROWS};
use crate::command::{Cx, Field, FieldValue, ListRow};
use crate::doc::{Feature, FeatureKind};
use crate::i18n::{tr, Lang};
use crate::import::MeshBody;
use glam::DVec3;
use kangal_voxel::scan::enclosed::{enclosed, Hole};
use kangal_voxel::scan::{self, Options, ScanError};

const HOLES: &str = "f_ana_flaws";
const SCAN: &str = "f_ana_flaws_scan";
const VOXEL: &str = "f_ana_flaws_voxel";
const FIND: &str = "f_ana_flaws_find";
const SAID: &str = "f_ana_flaws_said";
/// Flatter or longer ones are cracks and worms, not round holes.
const SLIM: f64 = 1.0 / 3.0;
/// Voxels kept around the skin.
const BAND: f64 = 3.0;

/// The imported meshes of the analysed part.
fn scans(cx: &Cx) -> impl Iterator<Item = (&Feature, &MeshBody)> {
    let part = cx.analysis.source.iter().flat_map(|s| s.designs.first());
    let all = part.flat_map(|d| &d.state.features);
    all.filter_map(|f| match &f.kind {
        FeatureKind::Mesh(m) => Some((f, m)),
        _ => None,
    })
}

/// How a scan is looked at; what is found goes into the body.
#[derive(Default)]
pub(super) struct FlawRows {
    on: bool,
    /// The scans there are, by name.
    names: Vec<String>,
    scan: usize,
    voxel: f64,
}

impl FlawRows {
    pub(super) fn of(cx: &Cx, own: Option<&Flaws>) -> FlawRows {
        let names: Vec<String> = scans(cx).map(|s| s.0.name.clone()).collect();
        let scan = own.and_then(|o| names.iter().position(|n| *n == o.scan));
        let mut out = FlawRows {
            on: own.is_some(),
            names,
            scan: 0,
            voxel: 0.5,
        };
        out.choose(cx, scan.unwrap_or(0));
        out.voxel = own.map_or(out.voxel, |o| o.voxel);
        out
    }

    pub(super) fn is_list(key: &str) -> bool {
        key == SCAN
    }

    pub(super) fn list(&self) -> Vec<ListRow> {
        self.names.iter().cloned().map(ListRow::plain).collect()
    }

    /// Another scan, with the voxel that suits its triangles.
    pub(super) fn choose(&mut self, cx: &Cx, scan: usize) {
        let Some((_, m)) = scans(cx).nth(scan) else {
            return;
        };
        self.scan = scan;
        let usual = scan::usual_voxel(&m.mesh.vertices, &m.mesh.triangles);
        self.voxel = usual.map_or(self.voxel, |v| v * m.scale());
    }

    pub(super) fn push_rows(&self, own: Option<&Flaws>, out: &mut Vec<Field>) {
        out.push(row(HOLES, FieldValue::Bool(self.on)));
        if !self.on {
            return;
        }
        let rows = self.names.len();
        let selected = (rows > 0).then_some(self.scan);
        out.push(row(SCAN, FieldValue::List { rows, selected }));
        out.push(row(VOXEL, FieldValue::Length(self.voxel)));
        let enabled = rows > 0;
        out.push(row(FIND, FieldValue::Button { enabled }));
        if own.is_some() || rows == 0 {
            out.push(row(SAID, FieldValue::Text));
        }
    }

    /// What was found in the scan.
    pub(super) fn text(&self, key: &str, own: Option<&Flaws>, lang: Lang) -> Option<String> {
        if key != SAID {
            return None;
        }
        let Some(own) = own else {
            return Some(tr(lang, "ana_flaws_no_scan").to_owned());
        };
        let mut out = tr(lang, "ana_flaws_found")
            .replacen("{}", &own.holes.len().to_string(), 1)
            .replacen("{}", &own.scan, 1)
            .replacen("{}", &format!("{:.4}", own.volume()), 1)
            .replacen("{}", &format!("{:.3}", own.widest()), 1);
        for (n, key) in [(own.slim, "ana_flaws_slim"), (own.small, "ana_flaws_small")] {
            if n > 0 {
                out += "; ";
                out += &tr(lang, key).replacen("{}", &n.to_string(), 1);
            }
        }
        Some(out)
    }

    /// Takes a row; false: it is none of these. Switched off, the body loses its
    /// holes.
    pub(super) fn set(&mut self, key: &str, value: &FieldValue) -> bool {
        match (key, value) {
            (HOLES, FieldValue::Bool(on)) => self.on = *on,
            (VOXEL, FieldValue::Length(v)) if *v > 0.0 => self.voxel = *v,
            (HOLES | VOXEL, _) => {}
            _ => return false,
        }
        true
    }

    pub(super) fn is_on(&self) -> bool {
        self.on
    }

    /// The holes of the scan, or why there are none to take.
    pub(super) fn find(&self, cx: &Cx, body: &AnalysedBody) -> Result<Flaws, &'static str> {
        const NO_SCAN: &str = "err_ana_flaws_scan";
        // The scan lies in the axes of its part, a component does not.
        if !body.component.is_empty() {
            return Err("err_ana_flaws_part");
        }
        let (feature, mesh) = scans(cx).nth(self.scan).ok_or(NO_SCAN)?;
        let points = mesh.mesh.vertices.iter().map(|p| *p * mesh.scale());
        let points: Vec<DVec3> = points.collect();
        let options = Options {
            voxel: self.voxel,
            band: BAND * self.voxel,
            holes: 0.0,
            // The skin of a hole is a piece of its own.
            pieces: 0.0,
        };
        const FINE: &str = "err_ana_flaws_fine";
        let stopped = &kangal_kernel::interrupt::stopped;
        let made = scan::grid_of(&points, &mesh.mesh.triangles, &options, stopped).map_err(
            |e| match e {
                ScanError::Grid(_) => FINE,
                ScanError::Empty | ScanError::Open { .. } => NO_SCAN,
            },
        )?;
        let grid = made.0;
        let (all, small) = enclosed(&grid).map_err(|_| FINE)?;
        let round = |h: &Hole| h.slim >= SLIM;
        let slim = all.iter().filter(|h| !round(h)).count();
        let holes: Vec<_> = all.into_iter().filter(round).map(|h| h.runs).collect();
        if holes.is_empty() {
            return Err("err_ana_flaws_none");
        }
        if holes.iter().map(Vec::len).sum::<usize>() > MOST_ROWS {
            return Err(FINE);
        }
        let frame = kangal_voxel::Samples::frame(&grid);
        Ok(Flaws {
            scan: feature.name.clone(),
            voxel: self.voxel,
            from: frame.centre([0; 3]).to_array(),
            holes,
            slim,
            small,
        })
    }

    pub(super) fn is_find(key: &str) -> bool {
        key == FIND
    }
}
