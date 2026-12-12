//! Renderer and GPU selection.
//!
//! Everything here must run before iced creates its compositor: neither the
//! backend nor the adapter can change once a surface exists.

use moonbeauty::libraries::config::ShellSettings;

/// Pick the renderer and its GPU from settings.
///
/// Both renderers are compiled in, so "auto" leaves `ICED_BACKEND` unset and
/// iced's fallback compositor tries wgpu, dropping to tiny-skia if the driver
/// cannot give it a surface. Explicit env vars from the service still win.
pub fn apply_renderer_env(settings: &ShellSettings) {
    // The shell only ever renders through Vulkan on Wayland. Letting wgpu
    // probe every backend pulls Mesa's GL/EGL stack (libgallium and the
    // llvmpipe driver, which JITs with libLLVM) into the process for a path
    // never drawn with: idle PSS 101 → 86 MB, RSS 109 → 89 MB. Without
    // Vulkan the fallback compositor uses tiny-skia instead.
    if std::env::var_os("WGPU_BACKEND").is_none() {
        std::env::set_var("WGPU_BACKEND", "vulkan");
    }

    if std::env::var_os("ICED_BACKEND").is_none() {
        match settings.overlay.render_mode.as_str() {
            "cpu" => std::env::set_var("ICED_BACKEND", "tiny-skia"),
            "wgpu" => std::env::set_var("ICED_BACKEND", "wgpu"),
            _ => {}
        }
    }

    // Pin the wgpu adapter by PCI id. The patched compositor in
    // vendor/iced_wgpu matches it against the adapter's ids; the Vulkan
    // loader's own device selection does not reach wgpu's adapter choice.
    if std::env::var_os("MBS_RENDER_GPU").is_none() && !settings.overlay.render_gpu.is_empty() {
        moonbeauty::dbg_log!(
            "[main] renderer pinned to GPU {}",
            settings.overlay.render_gpu
        );
        std::env::set_var("MBS_RENDER_GPU", &settings.overlay.render_gpu);
    }
}
