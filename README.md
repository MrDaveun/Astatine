<p align="center">
  <img src="assets/logo.png" alt="Astatine Logo" width="180" />
</p>

<h1 align="center">Astatine</h1>

<p align="center">
  A minimal status bar for Wayland compositors, built for Hyprland, inspired by Waybar.
</p>

<p align="center">
  <strong>English</strong> · <a href="README.pt-BR.md">Português (BR)</a>
</p>

---

Written in pure Rust with `smithay-client-toolkit`, `tiny-skia`, and `fontdue`. Ships as a single self-contained Linux binary (`x86_64`) with an embedded font (`Poppins-Regular`) and an animated cat that reacts to CPU usage.

<p align="center">
  <img src="assets/v0.7.0-beta/preview.gif" alt="Astatine Animated Preview (v0.1.0)" width="100%" />
  <br />
  <sub>Animated preview of <code>v0.1.0</code> (editorial glass backdrop, weather, audio/mic mixer, keyboard layout, calendar, expandable CPU/RAM panel &amp; sharper expanded album art)</sub>
</p>

<p align="center">
  <img src="assets/v0.7.0-beta/preview.png" alt="Astatine Static Preview (v0.1.0)" width="100%" />
  <br />
  <sub>Static preview of <code>v0.1.0</code> (themes: <code>gold</code>, <code>tokyo-night</code>, <code>catppuccin</code>, <code>emerald</code> + all dropdown cards &amp; frosted glass backdrop)</sub>
</p>

<details>
  <summary>Previous previews (<code>v0.6.0-beta</code>, <code>v0.1.0-beta.5</code>, <code>v0.1.0-beta.4</code>, <code>v0.1.0-beta.3</code>, <code>v0.1.0-beta.2</code>)</summary>
  <p align="center">
    <strong><code>v0.6.0-beta</code></strong><br />
    <img src="assets/v0.6.0-beta/preview.gif" alt="Astatine Animated Preview (v0.6.0-beta)" width="100%" />
    <img src="assets/v0.6.0-beta/preview.png" alt="Astatine Preview (v0.6.0-beta)" width="100%" />
  </p>
  <p align="center">
    <strong><code>v0.1.0-beta.5</code></strong><br />
    <img src="assets/v0.1.0-beta.5/preview.gif" alt="Astatine Animated Preview (v0.1.0-beta.5)" width="100%" />
    <img src="assets/v0.1.0-beta.5/preview.png" alt="Astatine Preview (v0.1.0-beta.5)" width="100%" />
  </p>
  <p align="center">
    <strong><code>v0.1.0-beta.4</code></strong><br />
    <img src="assets/v0.1.0-beta.4/preview.gif" alt="Astatine Animated Preview (v0.1.0-beta.4)" width="100%" />
    <img src="assets/v0.1.0-beta.4/preview.png" alt="Astatine Preview (v0.1.0-beta.4)" width="100%" />
  </p>
  <p align="center">
    <strong><code>v0.1.0-beta.3</code></strong><br />
    <img src="assets/v0.1.0-beta.3/preview.gif" alt="Astatine Animated Preview (v0.1.0-beta.3)" width="100%" />
    <img src="assets/v0.1.0-beta.3/preview.png" alt="Astatine Preview (v0.1.0-beta.3)" width="100%" />
  </p>
  <p align="center">
    <strong><code>v0.1.0-beta.2</code></strong><br />
    <img src="assets/v0.1.0-beta.2/preview.png" alt="Astatine Preview (v0.1.0-beta.2)" width="100%" />
  </p>
</details>

## Features

- **Left**: Balanced animated cat with smooth state transitions (`Sleeping`, `Awake`, `Walking`, `Agitated`), clickable **program search / app launcher** button (`🔍`, pure-Rust XDG `.desktop` scanner with live keyboard filtering, `↑`/`↓` navigation, `Enter` to launch, and `Esc` to close), clickable `CPU xx% | RAM xx%` pill (with optional CPU temperature via `[metrics] show_temp = true`) that expands into a **details card** (CPU history sparkline, per-core bars, frequency, temperature, load average, segmented RAM bar, buffers, available memory, and swap), clickable Hyprland workspaces pill (with sliding active indicator), and optional **weather pill** (non-blocking `wttr.in` via `curl` with vector sun/moon/cloud/rain/storm/snow icons; click to refresh, auto-hides while offline)
- **Center**: Animated multitasking music island powered by MPRIS that smoothly morphs into a **rectangular card** on hover or click (configurable via `expand = "hover" | "click" | "always" | "never"`). Cross-fades from blurred album art (`mpris:artUrl`, PNG/JPEG/WebP, local `file://` and async `http(s)://` via `curl`) in compact mode to a sharper `96×96` cover when expanded, with a seamless feathered left edge and horizontal gradient to pure black behind the title, artist, and media controls (`⏮ ⏯ ⏭`). Uses a tight Wayland `wl_region` input mask so transparent space beside expanded cards stays click-through to windows underneath, without shifting Hyprland's exclusive zone
- **Right**: Combined **microphone & audio volume** pill (`wpctl` / `pactl`, scroll wheel adjusts volume, right-click toggles mute, left-click opens a mixer card with interactive sliders), clickable **keyboard layout** pill (native Hyprland IPC, cycles layout on click), clickable **network status icon** (opens a details card with interface, IPv4, Wi-Fi signal bar, VPN badge, and live RX/TX throughput) paired with the battery pill, clickable **clock pill** (optional seconds/date, opens an interactive **calendar card** with localized dates and month navigation), and a **power button** pill (menu for Lock, Suspend, Log out, Reboot, and Shut down with two-click confirmation for destructive actions)
- **Top or bottom anchor**: Set `[bar] position = "bottom"` to dock the floating bar at the bottom edge — every expandable card automatically grows upward above the bar
- **Refined motion**: Critically-damped spring expansion across all dropdown cards, staggered card reveal, morph/hop cat transitions, smooth artwork focus cross-fade, per-button hover fades, and configurable animation speed

## Install (no Rust required)

1. Download `astatine-x86_64-linux.tar.gz` from the latest [GitHub Release](../../releases/latest).
2. Extract the archive and make the binary executable:
   ```bash
   tar -xzf astatine-x86_64-linux.tar.gz
   chmod +x astatine
   ```
3. Run it inside your Wayland/Hyprland session:
   ```bash
   ./astatine
   ```

## Autostart & Blur on Hyprland

1. Move the binary to a permanent folder (for example `~/.local/bin`):
   ```bash
   mkdir -p ~/.local/bin
   mv astatine ~/.local/bin/astatine
   ```
2. Add the rules to your Hyprland config:

   **Hyprland 0.55+ (`~/.config/hypr/hyprland.lua` — see `hyprland-example.lua`):**
   ```lua
   hl.on("hyprland.start", function()
       hl.exec_cmd("/home/USER/.local/bin/astatine")
   end)

   hl.layer_rule({
       match = { namespace = "^astatine$" },
       blur = true,
       ignore_alpha = 0.25,
       no_anim = true,
   })
   ```

   **Hyprland `hyprland.conf` (see `hyprland-example.conf` for 0.53+ block syntax too):**
   ```ini
   exec-once = ~/.local/bin/astatine

   layerrule = blur, astatine
   layerrule = ignorealpha 0.25, astatine
   layerrule = noanim, astatine
   ```
3. Reload Hyprland or start a new session.

## Configuration

On first run, Astatine creates `~/.config/astatine/config.toml` automatically (respecting `$XDG_CONFIG_HOME`). See [`config.example.toml`](config.example.toml) for the full documented template. Saving changes **hot-reloads** colors, margins, modules, island mode, and animations live without restarting the bar.

```toml
# Built-in presets: "gold", "tokyo-night", "catppuccin", "rose-pine", "nord", "emerald", "crimson"
theme = "gold"

[colors]
# Optional per-color overrides (#RGB, #RGBA, #RRGGBB, or #RRGGBBAA)
# accent = "#D4AF37"
# background = "#121212AA"
# pill = "#202024DA"
# text = "#F2F2F2"
# muted = "#9B9BA6"
# danger = "#E54B4B"
# warning = "#E8AD44"
# vpn = "#78D2E1"

[bar]
position = "top"           # "top" or "bottom"
margin_top = 6             # 0..=48
margin_sides = 10          # 0..=64
radius = 12                # 0..=17

[modules]
cat = true
launcher = true
metrics = true
workspaces = true
weather = true
island = true
mic = true
keyboard = true
network = true
audio = true
battery = true
clock = true
power = true

[metrics]
show_temp = false

[island]
expand = "hover"           # "hover", "click", "always", or "never"
album_art = true
show_progress = true
show_time = true

[clock]
show_seconds = false
show_date = false
locale = "auto"            # "auto", "pt-br", or "en"

[weather]
location = ""              # Empty = auto-detect by IP, or e.g. "Curitiba"
unit = "c"                 # "c" or "f"
refresh_minutes = 15       # 5..=120

[animations]
enabled = true
speed = 1.0                # 0.25..=3.0
```

## Publishing a Release (maintainers)

Pushing a version tag (`v*`) automatically runs tests, compiles the `x86_64-unknown-linux-gnu` release binary, and publishes `astatine-x86_64-linux.tar.gz` to GitHub Releases:

```bash
git tag v0.1.0
git push origin v0.1.0
```

## Build from source

Requires Linux with `cargo`, `pkg-config`, and `libdbus-1-dev` (for MPRIS media integration):

```bash
cargo test
cargo build --release
```

## Acknowledgments

Special thanks to [@mateusbrt22-tech](https://github.com/mateusbrt22-tech) for testing the beta builds and providing valuable feedback!

## License

MIT — see [LICENSE](LICENSE). The embedded `Poppins-Regular` font is licensed under the [SIL Open Font License 1.1](assets/OFL.txt).
