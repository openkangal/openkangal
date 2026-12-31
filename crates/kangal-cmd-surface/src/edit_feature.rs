// SPDX-License-Identifier: AGPL-3.0-or-later
//! Double-click on a feature of this workbench: the command that edits it,
//! opened on its data (`kangal-commands` asks the workbenches in turn).

use crate::command::{Command, Cx};
use crate::commands::*;
use crate::doc::{FeatureId, FeatureKind};

/// The dialog of feature `id`, whose data is `kind`, with its inputs shown;
/// `None` for a kind of another workbench, or one that has no dialog (it is
/// selected at most).
pub fn edit_feature(cx: &mut Cx, id: FeatureId, kind: FeatureKind) -> Option<Box<dyn Command>> {
    match kind {
        FeatureKind::SurfaceExtrude(data) => {
            cx.exit_sketch();
            let cmd = surface_sweep::ExtrudeCommand::edit(id, &data);
            Some(Box::new(cmd))
        }
        FeatureKind::SurfaceRevolve(data) => {
            cx.exit_sketch();
            let cmd = surface_sweep::RevolveCommand::edit(id, &data);
            Some(Box::new(cmd))
        }
        kind @ (FeatureKind::Circle(_)
        | FeatureKind::Polyline(_)
        | FeatureKind::Sphere(_)
        | FeatureKind::Helix(_)
        | FeatureKind::Spline(_)
        | FeatureKind::Parallel(_)
        | FeatureKind::Cylinder(_)
        | FeatureKind::Intersection(_)
        | FeatureKind::Projection(_)
        | FeatureKind::Boundary(_)
        | FeatureKind::Extract(_)
        | FeatureKind::Join(_)
        | FeatureKind::Invert(_)
        | FeatureKind::Disassemble(_)
        | FeatureKind::Moved(_)) => {
            cx.exit_sketch();
            let cmd = wireframe::WireCommand::edit(id, &kind)?;
            Some(Box::new(cmd))
        }
        FeatureKind::TableCurve(x) => {
            cx.exit_sketch();
            let cmd = table_curve::TableCurveCommand::edit(id, &x);
            Some(Box::new(cmd))
        }
        FeatureKind::Healing(x) => {
            cx.exit_sketch();
            let cmd = healing::HealingCommand::edit(id, &x);
            Some(Box::new(cmd))
        }
        kind @ (FeatureKind::Sweep(_)
        | FeatureKind::MultiSectionsSurface(_)
        | FeatureKind::Fill(_)
        | FeatureKind::SurfaceFillet(_)
        | FeatureKind::SkinFillet(_)
        | FeatureKind::CurveSmooth(_)
        | FeatureKind::FormFinding(_)
        | FeatureKind::Develop(_)) => {
            cx.exit_sketch();
            let cmd = gsd_surface::SurfaceCommand::edit(id, &kind)?;
            Some(Box::new(cmd))
        }
        kind @ (FeatureKind::SurfaceOffset(_)
        | FeatureKind::Extrapolate(_)
        | FeatureKind::Blend(_)) => {
            cx.exit_sketch();
            let cmd = surface_ops::SurfaceOpCommand::edit(id, &kind)?;
            Some(Box::new(cmd))
        }
        kind @ (FeatureKind::CurveOffset3D(_)
        | FeatureKind::Combine(_)
        | FeatureKind::ReflectLine(_)
        | FeatureKind::Spine(_)
        | FeatureKind::IsoCurve(_)
        | FeatureKind::Spiral(_)
        | FeatureKind::Extremum(_)
        | FeatureKind::ExtremumPolar(_)) => {
            cx.exit_sketch();
            let cmd = gsd_wire::GsdWireCommand::edit(id, &kind)?;
            Some(Box::new(cmd))
        }
        FeatureKind::SurfaceCheck(x) => {
            cx.exit_sketch();
            cx.selection.clear();
            use crate::surface_check::CheckKind;
            let cmd: Box<dyn Command> = match x.kind {
                CheckKind::Draft | CheckKind::Curvature | CheckKind::Connect => {
                    Box::new(surface_analysis::AnalysisCommand::edit(id, &x))
                }
                _ => Box::new(skin_check::SkinCheckCommand::edit(id, &x)),
            };
            Some(cmd)
        }
        FeatureKind::Law(x) => {
            cx.exit_sketch();
            let cmd = curve_laws::LawCommand::edit(cx, id, &x);
            Some(Box::new(cmd))
        }
        FeatureKind::PointRepetition(x) => {
            cx.exit_sketch();
            let cmd = curve_laws::RepetitionCommand::edit(cx, id, &x);
            Some(Box::new(cmd))
        }
        kind @ (FeatureKind::Network(_)
        | FeatureKind::Corner(_)
        | FeatureKind::Deform(_)
        | FeatureKind::Near(_)
        | FeatureKind::Untrim(_)
        | FeatureKind::SurfacePattern(_)) => {
            cx.exit_sketch();
            Some(Box::new(shaping::ShapingCommand::edit(id, &kind)))
        }
        FeatureKind::ConnectCurve(x) => {
            cx.exit_sketch();
            let cmd = curve_laws::ConnectCommand::edit(id, &x);
            Some(Box::new(cmd))
        }
        FeatureKind::Split(data) => {
            cx.exit_sketch();
            let cmd = SplitCommand::edit(id, &data);
            cmd.show_selection(cx);
            Some(Box::new(cmd))
        }
        // A piece is made by its Split: that is what can be changed.
        FeatureKind::Piece(piece) => {
            cx.exit_sketch();
            let FeatureKind::Split(data) = cx.doc.feature(piece.of)?.kind.clone() else {
                return None;
            };
            let cmd = SplitCommand::edit(piece.of, &data);
            cmd.show_selection(cx);
            Some(Box::new(cmd))
        }
        FeatureKind::ThickSurface(data) => {
            cx.exit_sketch();
            let cmd = ThickSurfaceCommand::edit(id, &data);
            cmd.show_selection(cx);
            Some(Box::new(cmd))
        }
        FeatureKind::CloseSurface(data) => {
            cx.exit_sketch();
            let cmd = CloseSurfaceCommand::edit(id, &data);
            cmd.show_selection(cx);
            Some(Box::new(cmd))
        }
        FeatureKind::SurfaceSplit(data) => {
            cx.exit_sketch();
            let cmd = SurfaceSplitCommand::edit(id, &data);
            cmd.show_selection(cx);
            Some(Box::new(cmd))
        }
        FeatureKind::Trim(data) => {
            cx.exit_sketch();
            let cmd = TrimCommand::edit(id, &data);
            cmd.show_selection(cx);
            Some(Box::new(cmd))
        }
        kind @ (FeatureKind::Rebuild(_)
        | FeatureKind::ControlPoints(_)
        | FeatureKind::MatchCurve(_)
        | FeatureKind::MatchSurface(_)) => {
            cx.exit_sketch();
            let cmd = FreeformCommand::edit(id, &kind)?;
            Some(Box::new(cmd))
        }
        FeatureKind::SewSurface(data) => {
            cx.exit_sketch();
            let cmd = SewSurfaceCommand::edit(id, &data);
            cmd.show_selection(cx);
            Some(Box::new(cmd))
        }
        FeatureKind::CageSkin(x) => {
            cx.exit_sketch();
            Some(Box::new(cage::CageCommand::edit(id, &x)))
        }
        // new-tool: activate
        _ => None,
    }
}
