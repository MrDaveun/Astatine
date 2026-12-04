<p align="center">
  <img src="assets/logo.png" alt="Astatine Logo" width="200" />
</p>

<h1 align="center">Astatine</h1>

<p align="center">
  A minimalist status bar (Waybar) written in Rust for Linux.
</p>

---

> Early development (data layer).

## Current modules

- **CPU** — usage sampling via `/proc/stat`
- **RAM** — usage percentage via `/proc/meminfo`
- **Clock** — local time (`HH:MM`)
- **Music** — current track and playback controls via MPRIS
- **Cat** — reactive state based on CPU usage (`Sleeping`, `Awake`, `Walking`, `Agitated`)

## Requirements

- Linux with Rust toolchain (`cargo`)
- `pkg-config` and `libdbus-1-dev` (for `mpris`)

## Tests

```bash
cargo test
```
