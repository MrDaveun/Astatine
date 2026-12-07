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
  <img src="assets/v0.1.0-beta.4/preview.gif" alt="Astatine Animated Preview (v0.1.0-beta.4)" width="100%" />
  <br />
  <sub>Animated preview of <code>v0.1.0-beta.4</code> (network icons, theme hot-reload, workspaces &amp; island transitions)</sub>
</p>

<p align="center">
  <img src="assets/v0.1.0-beta.4/preview.png" alt="Astatine Static Preview (v0.1.0-beta.4)" width="100%" />
  <br />
  <sub>Static preview of <code>v0.1.0-beta.4</code> (themes: <code>gold</code>, <code>tokyo-night</code>, <code>catppuccin</code>, <code>emerald</code> + network &amp; battery states)</sub>
</p>

<details>
  <summary>Previous previews (<code>v0.1.0-beta.3</code>, <code>v0.1.0-beta.2</code>)</summary>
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

- **Left**: Animated cat sitting outside the pills, combined `CPU xx% | RAM xx%` pill, and clickable Hyprland workspaces pill (with sliding gold active indicator)
- **Center**: Animated multitasking island pill that expands with blurred MPRIS album art (`mpris:artUrl`, PNG/JPEG/WebP, local `file://` and async `https://`) fading smoothly to black behind the media controls, cross-slide on track change, timestamp, and progress bar; structured for future modes like search
- **Right**: Network status icon (Ethernet, Wi-Fi signal strength, cellular/tethering, VPN badge, connecting pulse, airplane mode, limited route, offline) paired with the battery pill (or in its own pill on desktops without a battery), next to the local clock pill (`HH:MM`)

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

   -- Syntax may vary by Hyprland version — check your version!
   hl.layer_rule({
       match = { namespace = "astatine" },
       blur = true,
       ignore_alpha = 0.3,
   })
   ```

   **Legacy Hyprland (`~/.config/hypr/hyprland.conf` — see `hyprland-example.conf`):**
   ```ini
   exec-once = ~/.local/bin/astatine

   # Syntax depends on your Hyprland version — check your version!
   layerrule = blur, astatine
   layerrule = ignorealpha 0.3, astatine
   ```
3. Reload Hyprland or start a new session.

## Configuration (Colors & Themes)

On first run, Astatine creates `~/.config/astatine/config.toml` automatically (respecting `$XDG_CONFIG_HOME`). Saving changes hot-reloads colors live without restarting the bar.

```toml
# Built-in presets: "gold", "tokyo-night", "catppuccin", "rose-pine", "nord", "emerald", "crimson"
theme = "gold"

[colors]
# Optional per-color overrides (#RGB, #RGBA, #RRGGBB, or #RRGGBBAA)
accent = "#D4AF37"
background = "#121212AA"
pill = "#202024DA"
text = "#F2F2F2"
muted = "#9B9BA6"
danger = "#E54B4B"
warning = "#E8AD44"
vpn = "#78D2E1"
```

## Publishing a Release (maintainers)

Pushing a version tag (`v*`) automatically runs tests, compiles the `x86_64-unknown-linux-gnu` release binary, and publishes `astatine-x86_64-linux.tar.gz` to GitHub Releases:

```bash
git tag v0.1.0
git push origin v0.1.0
```

## Build from source

Requires Linux with `cargo`, `pkg-config`, and `libdbus-1-dev` (for the unused `music` module in `src/data/`):

```bash
cargo test
cargo build --release
```

## License

MIT — see [LICENSE](LICENSE). The embedded `Poppins-Regular` font is licensed under the SIL Open Font License 1.1.
