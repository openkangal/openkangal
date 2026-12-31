// SPDX-License-Identifier: AGPL-3.0-or-later
//! Which graphics card and interface the window draws with.
//!
//! On Windows DirectX 12 goes before Vulkan. With some Vulkan drivers a new
//! depth buffer can stay unusable: after a change of the window's size
//! everything that takes part in the depth test is missing until the size
//! changes again (`resize_tests`: more than half of the changes with one such
//! driver, none with DirectX 12 on the same card).

use eframe::egui_wgpu::{wgpu, WgpuSetup};
#[cfg(not(target_arch = "wasm32"))]
use std::time::{Duration, Instant};

/// How long a card whose driver started anew is waited for.
#[cfg(not(target_arch = "wasm32"))]
const COMES_BACK: Duration = Duration::from_secs(3);

/// Order of choice, best first: a card of its own before a built-in one, and
/// the interface of the platform before the others.
fn rank(kind: wgpu::DeviceType, backend: wgpu::Backend) -> (u8, u8) {
    let kind = match kind {
        wgpu::DeviceType::DiscreteGpu => 0,
        wgpu::DeviceType::IntegratedGpu => 1,
        wgpu::DeviceType::VirtualGpu => 2,
        wgpu::DeviceType::Other => 3,
        wgpu::DeviceType::Cpu => 4,
    };
    let backend = match backend {
        wgpu::Backend::Dx12 => 0,
        wgpu::Backend::Vulkan => 1,
        _ => 2,
    };
    (kind, backend)
}

/// The best of the adapters that can draw to the window.
pub fn choose(
    adapters: &[wgpu::Adapter],
    surface: Option<&wgpu::Surface<'_>>,
) -> Result<wgpu::Adapter, String> {
    adapters
        .iter()
        .filter(|a| surface.is_none_or(|s| a.is_surface_supported(s)))
        .min_by_key(|a| {
            let info = a.get_info();
            rank(info.device_type, info.backend)
        })
        .cloned()
        .ok_or_else(|| "no graphics adapter can draw to the window".to_owned())
}

/// Sets the choice up on Windows. A choice made by the user with wgpu's own
/// variables stays theirs; other platforms keep the usual choice.
pub fn prefer_platform_interface(setup: &mut WgpuSetup) {
    let chosen = ["WGPU_BACKEND", "WGPU_POWER_PREF"]
        .iter()
        .any(|name| std::env::var_os(name).is_some());
    if let (true, false, WgpuSetup::CreateNew(new)) = (cfg!(windows), chosen, setup) {
        new.native_adapter_selector = Some(std::sync::Arc::new(choose));
    }
}

/// For the window that follows a lost device: only the interface of the
/// platform is asked, as soon as it answers.
///
/// Decision: not all of them at once, as for the first window. Each loads
/// drivers of its own, which takes many seconds on a busy computer whose driver
/// has just failed, and the card would be drawn with through another interface
/// than before. When it does not answer in [`COMES_BACK`] all are asked.
#[cfg(not(target_arch = "wasm32"))]
pub fn after_a_loss(setup: &mut WgpuSetup) {
    let chosen = std::env::var_os("WGPU_BACKEND").is_some();
    let (true, false, WgpuSetup::CreateNew(new)) = (cfg!(windows), chosen, setup) else {
        return;
    };
    let platform = wgpu::Backends::DX12;
    let since = Instant::now();
    while since.elapsed() < COMES_BACK {
        if answers(platform) {
            new.instance_descriptor.backends = platform;
            return;
        }
        std::thread::sleep(Duration::from_millis(200));
    }
    log::warn!("the graphics card does not answer through the interface it had");
}

/// Is there a card behind `backends`, and no program that only imitates one?
#[cfg(not(target_arch = "wasm32"))]
fn answers(backends: wgpu::Backends) -> bool {
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
        backends,
        ..wgpu::InstanceDescriptor::new_without_display_handle()
    });
    let adapters = super::ready(instance.enumerate_adapters(backends)).unwrap_or_default();
    let is_card = |a: &wgpu::Adapter| a.get_info().device_type != wgpu::DeviceType::Cpu;
    adapters.iter().any(is_card)
}

#[cfg(test)]
mod tests {
    use super::rank;
    use eframe::egui_wgpu::wgpu::{Backend, DeviceType};

    #[test]
    fn the_card_counts_before_the_interface() {
        let mut all = [
            (DeviceType::Cpu, Backend::Dx12),
            (DeviceType::IntegratedGpu, Backend::Dx12),
            (DeviceType::DiscreteGpu, Backend::Gl),
            (DeviceType::DiscreteGpu, Backend::Vulkan),
            (DeviceType::DiscreteGpu, Backend::Dx12),
        ];
        all.sort_by_key(|&(kind, backend)| rank(kind, backend));
        assert_eq!(all[0], (DeviceType::DiscreteGpu, Backend::Dx12));
        assert_eq!(all[1], (DeviceType::DiscreteGpu, Backend::Vulkan));
        assert_eq!(all[3], (DeviceType::IntegratedGpu, Backend::Dx12));
        assert_eq!(all[4], (DeviceType::Cpu, Backend::Dx12));
    }
}
