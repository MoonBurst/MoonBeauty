# moonbeauty

A Wayland desktop shell written in Rust with Iced: a capsule top bar, a matrix
of layer-shell overlays (launcher, notes, calendar, mail, clipboard, screenshot
annotator, lockscreen, …), notifications, and an Among Us tracker.

## Requirements

- A compositor that implements `wlr-layer-shell` (sway, Hyprland, niri, …)
- A Rust toolchain plus the Wayland, xkbcommon, OpenGL, Vulkan loader,
  fontconfig, FreeType, PipeWire, ALSA, PAM, D-Bus and OpenSSL development
  libraries. On Debian/Ubuntu:
  `sudo apt install build-essential pkg-config libwayland-dev wayland-protocols libxkbcommon-dev libgl1-mesa-dev libvulkan-dev libfontconfig1-dev libfreetype-dev libpipewire-0.3-dev libasound2-dev libpam0g-dev libdbus-1-dev libssl-dev`
- The runtime tools in `flake.nix`'s `runtimeTools`: `grim`, `slurp`,
  `wl-clipboard`, `libnotify`, `imagemagick`, `libjxl`, `tesseract`, `curl`,
  `pipewire`, `pulseaudio`, `pciutils`, `iproute2`, `procps`, `xdg-utils`,
  `pass`, `pamtester`, `sops`, `age`. They are wrapped onto the systemd
  service's `PATH` by the Nix package; a bare `cargo run` needs them on your
  own `PATH`.

## Build and run

```sh
cargo build             # fast rebuild: target/debug/moonbeauty
cargo build --release   # optimised: target/release/moonbeauty
cargo build --profile ship  # smallest binary, slow build: target/ship/moonbeauty
cargo test --lib
```

Builds use the system C compiler and linker by default. On NixOS, use the dev
shell (`direnv allow` or `nix develop`) to get the headers and the runtime
library path. `.cargo/config.toml` sets `jobs = 8`: a build uses half of this
machine's 16 threads, so the rest of the machine stays responsive. Pass `-j` to
override it for one build.

With a NixOS/home-manager config that imports `nixosModules.default` (or
`homeManagerModules.default`), the bar runs as `moonbeauty.service`:

```sh
systemctl --user start moonbeauty.service
systemctl --user restart moonbeauty.service
```

The binary is also its own CLI. `moonbeauty --help` prints the commands and
overlay names; the common ones:

```sh
moonbeauty                 # run the bar
moonbeauty --toggle notes  # open/close an overlay in the running bar
moonbeauty --screenshot    # freeze the screen into the annotator
moonbeauty --magnifier     # toggle Sway's round pointer magnifier
moonbeauty --restart-bar   # restart via systemd when the unit is active
```

## Configuration and data

- Settings: `$XDG_CONFIG_HOME/moonbeauty/settings.json` (2 MB cap), written
  atomically at mode `0600` by the Settings overlay.
- Bar background image: set `bar_background` to the path of a GIF, PNG, JPG
  or WebP (or use Settings → Bar Layout → Style & Sizes → Bar Background
  Image → Browse… to search your files). The picture crops to fill the bar
  shape; a GIF plays its frames, and capsule fills become see-through so the
  picture shows behind them. The Custom Editor's Test Cycle also has a Pick
  Image button that searches for an image or icon and adds `image:<path>`.
- Weather location: type your address in the weather dropdown, on the row
  `⌖ Set location by address`. The bar looks it up and saves the result as
  `weather_latitude` and `weather_longitude` in `settings.json`, so you can
  also set those two numbers by hand. With both set, the bar does not look the
  place up at all. With neither set, the bar asks the IP location service, which
  is only as close as the city your provider sends traffic through. If that
  fails, the weather capsule shows
  `⚠️ --°F/--°C` and the dropdown opens the address box with the reason.
- The address lookup uses Nominatim (OpenStreetMap) with `curl`: one request
  per search, and a User-Agent that names moonbeauty. Address data
  © OpenStreetMap contributors.
- Friend profiles: `friend_profiles.json` next to it; it wins over the copy
  embedded in `settings.json` when it has entries.
- A `settings.json` that exists but cannot be parsed is moved to
  `settings.json.corrupt` before defaults load, so a typo does not silently
  discard your layout.
- User data (notes, todos, email cache, drafts, avatars) lives under
  `$XDG_DATA_HOME/moonbeauty/`.
- Per-session scratch state lives under `$XDG_RUNTIME_DIR/mbs-tmp/` (0700).
  Files older than an hour are pruned on bar start-up.

## Environment variables

| Variable | Value | Meaning |
| --- | --- | --- |
| `MBS_DEBUG` | any | Start-up and hot-path diagnostics on stderr; `--debug` sets it. |
| `MBS_SETTINGS_DEBUG` | any | Settings load/save tracing and the settings debug log. |
| `MBS_OUTPUT` | output name | Binds this surface to one output. The bar resolves it and children inherit it. |
| `MBS_RENDER_GPU` | PCI id | Pins the wgpu adapter; set from Settings → Hardware. |
| `MBS_TIMING` | `1` | Prints launcher scan timings. |
| `MBS_TICK_DIAG` | any | Tooltip animation tick diagnostics. |
| `MBS_TICK_MS` | `1`–`100` | Overrides the tooltip animation tick. |
| `MBS_LOCK_OUTPUT` | output name | Output a lockscreen child covers. |
| `MBS_LOCK_PRIMARY` | `1` | Marks the one lockscreen child allowed to take the keyboard. |
| `MBS_LOCK_SOCKET` | path | Lockscreen coordinator IPC socket. |
| `MBS_LOCK_DEBUG` | any | Verbose lockscreen diagnostics. |
| `MBS_LOCK_DEBUG_PASS` | password | PAM bypass for lock debugging; only compiled in with `--features lock-debug-bypass`. |
| `MBS_ASKPASS_EXE` | path | Program the askpass helper reports as its own executable. |
| `MBS_ANNOTATOR_PATH` | path under `mbs-tmp` | Opens the annotator on an existing screenshot. |
| `MBS_CALC_EXPR` | expression | Pre-fills the calculator. |
| `MBS_CALENDAR_DATE` | `YYYY:M` or `YYYY:M:D` | Pins the calendar's visible month. |
| `MBS_INPUT` | text | Selection passed to a custom module's `$1`/`$MBS_INPUT`. |

Variables other than `MBS_DEBUG`, `MBS_SETTINGS_DEBUG`, `MBS_OUTPUT`,
`MBS_RENDER_GPU` and `MBS_TIMING` are set by the shell when it spawns helpers;
they are documented here because they are useful when reproducing a bug by
hand.

## Layout

```
src/bar/         top bar, capsules, tray, weather
src/overlays/    every overlay and the lockscreen
src/libraries/   config, IPC, process/file helpers, backends (sys, audio, mail, music)
src/app/         Message enum, update loop, view, subscriptions
src/main.rs      iced entry point and command dispatch
```
