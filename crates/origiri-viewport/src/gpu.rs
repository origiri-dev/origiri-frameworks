//! One GPU device for all of an app's windows.

use anyhow::{Context, Result};
use slint::wgpu_30::WGPUConfiguration;
use slint::wgpu_30::wgpu;

use crate::ViewportBridge;

/// The configuration for `slint::BackendSelector::require_wgpu_30`: a device
/// made here, which every window then uses. Left to itself Slint makes one per
/// window, and a texture of one (a viewport's image) cannot be drawn by
/// another.
///
/// Where no device can be made ahead of the windows, Slint makes them after
/// all.
pub fn shared_wgpu() -> WGPUConfiguration {
    create().unwrap_or_else(|err| {
        eprintln!("origiri-viewport: every window gets a GPU device of its own: {err:#}");
        WGPUConfiguration::Automatic(ViewportBridge::recommended_wgpu_settings())
    })
}

fn create() -> Result<WGPUConfiguration> {
    let settings = ViewportBridge::recommended_wgpu_settings();
    // Those Slint's own renderers draw with.
    let backends =
        settings.backends & (wgpu::Backends::VULKAN | wgpu::Backends::METAL | wgpu::Backends::DX12);
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
        backends,
        flags: settings.instance_flags,
        backend_options: settings.backend_options,
        memory_budget_thresholds: settings.instance_memory_budget_thresholds,
        display: None,
    });
    let adapter = match ready(wgpu::util::initialize_adapter_from_env(&instance, None))? {
        Ok(adapter) => adapter,
        Err(_) => ready(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: settings.power_preference,
            force_fallback_adapter: false,
            compatible_surface: None,
            apply_limit_buckets: false,
        }))?
        .context("no GPU")?,
    };
    let (device, queue) = ready(
        adapter.request_device(&wgpu::DeviceDescriptor {
            label: settings.device_label.as_deref(),
            required_features: settings.device_required_features
                | (adapter.features() - wgpu::Features::all_experimental_mask()),
            // Images as large as a window.
            required_limits: settings
                .device_required_limits
                .using_resolution(adapter.limits()),
            experimental_features: settings.device_experimental_features,
            memory_hints: settings.device_memory_hints,
            trace: wgpu::Trace::default(),
        }),
    )?
    .context("the GPU gives no device")?;
    Ok(WGPUConfiguration::Manual {
        instance,
        adapter,
        device,
        queue,
    })
}

/// The result of a wgpu future, which is ready at once on native platforms.
fn ready<T>(future: impl Future<Output = T>) -> Result<T> {
    let mut context = std::task::Context::from_waker(std::task::Waker::noop());
    match std::pin::pin!(future).poll(&mut context) {
        std::task::Poll::Ready(result) => Ok(result),
        std::task::Poll::Pending => anyhow::bail!("wgpu is not ready"),
    }
}
