# Vendored crates

Patched copies of three dependencies, referenced from `[patch.crates-io]` in
the root `Cargo.toml`. Each edit is marked with a `PATCHED (moonbeauty)`
comment at the site, so `git grep -n 'PATCHED (moonbeauty)' -- vendor` lists
every change that differs from upstream.

## `layershellev-0.14.2`

The Wayland event loop re-armed a 1 ms timeout permanently, waking the process
1000 times a second while idle (~5% of one core). It now re-arms 1 ms only
while a frame is presenting and 16 ms otherwise.

## `iced_layershell`

`iced` and `iced_renderer` are pinned to `default-features = false` so the
shell renders through tiny-skia instead of wgpu. wgpu, Mesa and LLVM no longer
load into the process (PSS ~90 MB → ~32 MB, binary 36.4 MB → 31.6 MB).

## `iced_wgpu` 0.14.0

The compositor took whichever adapter wgpu ranked first, with no way to pick
between several GPUs. It now reads `MBS_RENDER_GPU` (a `vendor:device` pair
from sysfs, e.g. `1002:744c`, produced by `render_gpu_key` in
`libraries/backend/system.rs`) and uses the adapter whose PCI ids match.
Both halves are parsed as numbers, so padding or casing in the key cannot
defeat the match. It falls back to the normal ranking when there is no match
or no such surface support. Settings → Hardware sets the variable from
`render_gpu`; with `MBS_DEBUG` the chosen adapter is logged once at startup.

## `softbuffer` 0.4.8

The Wayland backend hardcoded `wl_shm::Format::Xrgb8888`, which declares every
layer surface opaque, so transparent regions of the bar and overlays
composited black — the "black box" behind overlays. Both `create_buffer`
calls in `src/backends/wayland/buffer.rs` now use `Argb8888`; iced's
tiny-skia renderer already writes premultiplied RGBA into the same mapping, so
the compositor now honours the alpha the renderer produces.

### Removing this fork

Drop it once softbuffer can configure an alpha mode itself (upstream has it
planned for 0.5) or the app stops using softbuffer:

1. delete `vendor/softbuffer` and its `[patch.crates-io]` entry;
2. drop the `softbuffer` dependency and the `wayland` feature on `iced` in the
   root `Cargo.toml`;
3. rebuild and confirm overlay transparency still holds.
