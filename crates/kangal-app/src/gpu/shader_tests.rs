// SPDX-License-Identifier: AGPL-3.0-or-later
//! The shaders read and checked without a GPU, as wgpu reads them.

use super::*;
use wgpu::naga;

fn read(source: &str) -> naga::Module {
    let module = naga::front::wgsl::parse_str(source)
        .unwrap_or_else(|e| panic!("{}", e.emit_to_string(source)));
    // Nothing optional: the browser's graphics interface has to do.
    let caps = naga::valid::Capabilities::empty();
    naga::valid::Validator::new(naga::valid::ValidationFlags::all(), caps)
        .validate(&module)
        .unwrap_or_else(|e| panic!("{}", e.emit_to_string(source)));
    module
}

#[test]
fn the_shaders_are_valid_and_hold_the_uniforms() {
    read(include_str!("../blit.wgsl"));
    let scene = read(include_str!("../scene.wgsl"));
    let span = (scene.types.iter())
        .find(|(_, t)| t.name.as_deref() == Some("Uniforms"))
        .map(|(_, t)| match t.inner {
            naga::TypeInner::Struct { span, .. } => span as usize,
            _ => 0,
        });
    assert_eq!(span, Some(std::mem::size_of::<Uniforms>()));
}
