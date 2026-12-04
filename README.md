<p align="center">
  <img src="assets/logo.png" alt="Astatine Logo" width="200" />
</p>

<h1 align="center">Astatine</h1>

<p align="center">
  A minimalist status bar (Waybar) written in Rust for Linux.
</p>

---

> Early development.

## Current modules

- **data** — `cpu` (`/proc/stat`), `ram` (`/proc/meminfo`), `clock` (`HH:MM`), `music` (MPRIS), and `cat` (reactive CPU state)
- **interface** — Wayland `wlr-layer-shell` `window` (`smithay-client-toolkit` + `tiny-skia`) and `pixels` (`RGBA` → `ARGB8888`)

## Requirements

- Linux (Wayland with `wlr-layer-shell`) and Rust toolchain (`cargo`)
- `pkg-config`, `libdbus-1-dev`, and `libxkbcommon-dev`

## Run & Test

```bash
cargo run
cargo test
```
