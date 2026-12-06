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
  <img src="assets/preview.png" alt="Astatine Preview" width="100%" />
</p>

## Features

- **Left**: Animated cat reacting to CPU load (`Sleeping`, `Awake`, `Walking`, `Agitated`) paired with live `CPU xx%` and `RAM xx%` metrics
- **Center**: Multitasking island (currently active MPRIS music player with previous / play-pause / next controls, track info, timestamp, and progress bar; structured for future modes like search)
- **Right**: Local clock (`HH:MM`)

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
2. Open `~/.config/hypr/hyprland.conf` and add the lines from `hyprland-example.conf`:
   ```ini
   exec-once = ~/.local/bin/astatine

   # Syntax depends on your Hyprland version — check your version!
   layerrule = blur, astatine
   layerrule = ignorealpha 0.3, astatine
   ```
3. Reload Hyprland or start a new session.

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
