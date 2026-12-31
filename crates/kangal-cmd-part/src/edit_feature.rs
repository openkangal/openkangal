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
        FeatureKind::Pad(ext) | FeatureKind::Pocket(ext) if ext.is_multi() => {
            let kind = match cx.doc.feature(id).map(|f| &f.kind) {
                Some(FeatureKind::Pocket(_)) => crate::extrude::Kind::Pocket,
                _ => crate::extrude::Kind::Pad,
            };
            cx.exit_sketch();
            cx.select_only(id);
            Some(Box::new(MultiPadCommand::edit(kind, id, &ext)))
        }
        FeatureKind::Pad(pad) => {
            cx.exit_sketch();
            cx.select_only(id);
            Some(Box::new(PadCommand::edit(id, &pad)))
        }
        FeatureKind::Pocket(pocket) => {
            cx.exit_sketch();
            cx.select_only(id);
            Some(Box::new(PadCommand::edit_kind(
                crate::extrude::Kind::Pocket,
                id,
                &pocket,
            )))
        }
        FeatureKind::Shaft(rev) | FeatureKind::Groove(rev) => {
            let kind = match cx.doc.feature(id).map(|f| &f.kind) {
                Some(FeatureKind::Shaft(_)) => RevKind::Shaft,
                _ => RevKind::Groove,
            };
            cx.exit_sketch();
            cx.select_only(id);
            Some(Box::new(ShaftCommand::edit(kind, id, &rev)))
        }
        FeatureKind::Chamfer(chamfer) => {
            cx.exit_sketch();
            let cmd = ChamferCommand::edit(id, &chamfer);
            cmd.show_objects(cx);
            Some(Box::new(cmd))
        }
        // A fillet with radii opens the Variable Radius Fillet dialog.
        FeatureKind::EdgeFillet(fillet) if fillet.variable.is_some() => {
            cx.exit_sketch();
            let cmd = VariableFilletCommand::edit(id, &VariableFillet(fillet));
            cmd.show_objects(cx);
            Some(Box::new(cmd))
        }
        FeatureKind::EdgeFillet(fillet) => {
            cx.exit_sketch();
            let cmd = FilletCommand::edit(id, &fillet);
            cmd.show_objects(cx);
            Some(Box::new(cmd))
        }
        FeatureKind::Shell(shell) => {
            cx.exit_sketch();
            let cmd = ShellCommand::edit(id, &shell);
            cmd.show_faces(cx);
            Some(Box::new(cmd))
        }
        FeatureKind::Thickness(thickness) => {
            cx.exit_sketch();
            let cmd = ThicknessCommand::edit(id, &thickness);
            cmd.show_faces(cx);
            Some(Box::new(cmd))
        }
        FeatureKind::DraftAngle(data) => {
            cx.exit_sketch();
            let cmd = DraftAngleCommand::edit(id, &data);
            cmd.show_selection(cx);
            Some(Box::new(cmd))
        }
        FeatureKind::Stiffener(data) => {
            cx.exit_sketch();
            cx.select_only(id);
            Some(Box::new(StiffenerCommand::edit(id, &data)))
        }
        FeatureKind::ThreadTap(data) => {
            cx.exit_sketch();
            let cmd = ThreadTapCommand::edit(id, &data);
            cmd.show_selection(cx);
            Some(Box::new(cmd))
        }
        FeatureKind::Rib(data) if data.more.section.is_some() => {
            cx.exit_sketch();
            let cmd = crate::commands::tube::TubeCommand::edit(cx, id, &data);
            cmd.show_selection(cx);
            Some(Box::new(cmd))
        }
        FeatureKind::Rib(data) => {
            cx.exit_sketch();
            let cmd = RibCommand::edit(id, &data, false);
            cmd.show_selection(cx);
            Some(Box::new(cmd))
        }
        FeatureKind::Slot(data) => {
            cx.exit_sketch();
            let cmd = RibCommand::edit(id, &data, true);
            cmd.show_selection(cx);
            Some(Box::new(cmd))
        }
        FeatureKind::MultiSections(data) => {
            cx.exit_sketch();
            let cmd = MultiSectionsCommand::edit(id, &data, false);
            cmd.show_selection(cx);
            Some(Box::new(cmd))
        }
        FeatureKind::RemovedMultiSections(data) => {
            cx.exit_sketch();
            let cmd = MultiSectionsCommand::edit(id, &data, true);
            cmd.show_selection(cx);
            Some(Box::new(cmd))
        }
        FeatureKind::SmWallOnEdge(data) => {
            cx.exit_sketch();
            let cmd = SmWallOnEdgeCommand::edit(id, &data);
            cmd.show_selection(cx);
            Some(Box::new(cmd))
        }
        FeatureKind::SmCutout(data) => {
            cx.exit_sketch();
            let cmd = SmCutoutCommand::edit(id, &data);
            cmd.show_selection(cx);
            Some(Box::new(cmd))
        }
        FeatureKind::SmStamp(data) => {
            cx.exit_sketch();
            let cmd = SmStampCommand::edit(&cx.doc, id, &data);
            cmd.show_selection(cx);
            Some(Box::new(cmd))
        }
        FeatureKind::SmRolled(data) => {
            cx.exit_sketch();
            let cmd = SmRolledCommand::edit(id, &data);
            cmd.show_selection(cx);
            Some(Box::new(cmd))
        }
        FeatureKind::SmTransition(data) => {
            cx.exit_sketch();
            let cmd = SmTransitionCommand::edit(&cx.doc, id, &data);
            cmd.show_selection(cx);
            Some(Box::new(cmd))
        }
        FeatureKind::SmFromSolid(data) => {
            cx.exit_sketch();
            let cmd = SmFromSolidCommand::edit(&cx.doc, id, &data);
            cmd.show_selection(cx);
            Some(Box::new(cmd))
        }
        FeatureKind::SmMark(data) => {
            cx.exit_sketch();
            let cmd = SmMarkCommand::edit(id, &data);
            cmd.show_selection(cx);
            Some(Box::new(cmd))
        }
        FeatureKind::SmClose(data) => {
            cx.exit_sketch();
            let cmd = SmCloseCommand::edit(id, &data);
            cmd.show_selection(cx);
            Some(Box::new(cmd))
        }
        FeatureKind::SmCorners(data) => {
            cx.exit_sketch();
            let cmd = SmCornersCommand::edit(id, &data);
            cmd.show_selection(cx);
            Some(Box::new(cmd))
        }
        FeatureKind::SmOutline(data) => {
            cx.exit_sketch();
            let cmd = SmOutlineCommand::edit(id, &data);
            cmd.show_selection(cx);
            Some(Box::new(cmd))
        }
        FeatureKind::SmFlange(data) => {
            cx.exit_sketch();
            let cmd = SmFlangeCommand::edit(id, &data);
            cmd.show_selection(cx);
            Some(Box::new(cmd))
        }
        FeatureKind::SmBendFromFlat(data) => {
            cx.exit_sketch();
            let cmd = SmBendFromFlatCommand::edit(id, &data);
            cmd.show_selection(cx);
            Some(Box::new(cmd))
        }
        FeatureKind::SmWall(data) => {
            cx.exit_sketch();
            let cmd = SmWallCommand::edit(id, &data);
            cmd.show_selection(cx);
            Some(Box::new(cmd))
        }
        FeatureKind::SheetMetalParameters(_) => {
            cx.exit_sketch();
            let cmd = SmParametersCommand::new(&cx.doc);
            Some(Box::new(cmd))
        }
        FeatureKind::MoveFace(data) => {
            cx.exit_sketch();
            let cmd = crate::commands::move_face::MoveFaceCommand::edit(id, &data);
            cmd.show_selection(cx);
            Some(Box::new(cmd))
        }
        FeatureKind::RemoveFace(data) => {
            cx.exit_sketch();
            let cmd = RemoveFaceCommand::edit(id, &data);
            cmd.show_selection(cx);
            Some(Box::new(cmd))
        }
        FeatureKind::ReplaceFace(data) => {
            cx.exit_sketch();
            let cmd = ReplaceFaceCommand::edit(id, &data);
            cmd.show_selection(cx);
            Some(Box::new(cmd))
        }
        FeatureKind::RemoveLump(data) => {
            cx.exit_sketch();
            let cmd = RemoveLumpCommand::edit(id, &data);
            cmd.show_selection(cx);
            Some(Box::new(cmd))
        }
        FeatureKind::MouldHalves(data) => {
            cx.exit_sketch();
            let cmd = MouldHalvesCommand::edit(id, &data);
            cmd.show_selection(cx);
            Some(Box::new(cmd))
        }
        // The core of a mould opens the mould, a bar its Frame; the pieces of a Split are
        // another workbench's.
        FeatureKind::Piece(piece) => match cx.doc.feature(piece.of)?.kind.clone() {
            FeatureKind::MouldHalves(data) => {
                cx.exit_sketch();
                let cmd = MouldHalvesCommand::edit(piece.of, &data);
                cmd.show_selection(cx);
                Some(Box::new(cmd))
            }
            FeatureKind::Frame(data) => {
                cx.exit_sketch();
                let cmd = BarFrameCommand::edit(piece.of, &data);
                cmd.show_selection(cx);
                Some(Box::new(cmd))
            }
            _ => None,
        },
        FeatureKind::SolidCombine(data) => {
            cx.exit_sketch();
            let cmd = SolidCombineCommand::edit(id, &data);
            cmd.show_selection(cx);
            Some(Box::new(cmd))
        }
        FeatureKind::TritangentFillet(data) => {
            cx.exit_sketch();
            let cmd = TritangentFilletCommand::edit(id, &data);
            cmd.show_selection(cx);
            Some(Box::new(cmd))
        }
        FeatureKind::FaceFillet(data) => {
            cx.exit_sketch();
            let cmd = FaceFilletCommand::edit(id, &data);
            cmd.show_selection(cx);
            Some(Box::new(cmd))
        }
        FeatureKind::BladedWheel(data) => {
            cx.exit_sketch();
            let cmd = BladedWheelCommand::edit(id, &data);
            cmd.show_selection(cx);
            Some(Box::new(cmd))
        }
        FeatureKind::Volute(data) => {
            cx.exit_sketch();
            let cmd = VoluteCommand::edit(id, &data);
            cmd.show_selection(cx);
            Some(Box::new(cmd))
        }
        FeatureKind::MouldHoles(data) => {
            cx.exit_sketch();
            let cmd = MouldHolesCommand::edit(id, &data);
            cmd.show_selection(cx);
            Some(Box::new(cmd))
        }
        FeatureKind::Lens(data) => {
            cx.exit_sketch();
            let cmd = LensCommand::edit(cx, id, &data);
            cmd.show_selection(cx);
            Some(Box::new(cmd))
        }
        FeatureKind::Frame(data) => {
            cx.exit_sketch();
            let cmd = BarFrameCommand::edit(id, &data);
            cmd.show_selection(cx);
            Some(Box::new(cmd))
        }
        FeatureKind::StandardPart(data) => {
            cx.exit_sketch();
            let cmd = StandardPartCommand::edit(cx, id, &data);
            cmd.show_selection(cx);
            Some(Box::new(cmd))
        }
        FeatureKind::CableBundle(data) => {
            cx.exit_sketch();
            let cmd = CableBundleCommand::edit(cx, id, &data);
            cmd.show_selection(cx);
            Some(Box::new(cmd))
        }
        FeatureKind::PipeRun(data) => {
            cx.exit_sketch();
            let cmd = PipeRunCommand::edit(cx, id, &data);
            cmd.show_selection(cx);
            Some(Box::new(cmd))
        }
        FeatureKind::Hose(data) => {
            cx.exit_sketch();
            let cmd = HoseCommand::edit(cx, id, &data);
            cmd.show_selection(cx);
            Some(Box::new(cmd))
        }
        // new-tool: activate
        FeatureKind::Hole(hole) => {
            cx.exit_sketch();
            cx.select_only(id);
            let cmd = HoleCommand::edit(cx, id, &hole);
            Some(Box::new(cmd))
        }
        FeatureKind::UnionTrim(data) => {
            cx.exit_sketch();
            let cmd = UnionTrimCommand::edit(cx, id, &data);
            cmd.show_selection(cx);
            Some(Box::new(cmd))
        }
        kind if kind.boolean().is_some() => {
            cx.exit_sketch();
            cx.select_only(id);
            let cmd = BooleanCommand::edit(cx, id)?;
            Some(Box::new(cmd))
        }
        kind if kind.is_transformation() => {
            cx.exit_sketch();
            cx.select_only(id);
            let cmd = BodyTransform::edit(id, &kind)?;
            Some(Box::new(cmd))
        }
        kind if kind.is_pattern() => {
            cx.exit_sketch();
            cx.select_only(id);
            let cmd = PatternCommand::edit(id, &kind)?;
            Some(Box::new(cmd))
        }
        // Reference elements (features.md §16).
        kind if kind.is_reference_element() => {
            cx.exit_sketch();
            cx.select_only(id);
            let cmd = RefCommand::edit(id, &kind)?;
            Some(Box::new(cmd))
        }
        _ => None,
    }
}
