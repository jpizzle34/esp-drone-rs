# ESP32-S3 Type-C SuperMini (Wokwi board draft)

Wokwi still has **no** built-in `board-esp32-s3-supermini`. Closest built-ins:

| Part | Why not used here |
|------|-------------------|
| `board-esp32-s3-devkitc-1` | Correct MCU; large DevKit silhouette — **used in `diagram.json`** |
| `board-xiao-esp32-s3` | Small Type-C S3, but header map omits GPIO 11/12/13 (IMU + status LED) |
| `board-aitewinrobot-esp32c3-supermini` / `…-esp32h2-supermini` | SuperMini look, wrong chip |

This folder is a **draft** `board.json` + `board.svg` matching the real SuperMini header map (USB-C top; left TX/RX/1–7; right 5V/GND/3V3/13–8). VS Code / `wokwi.toml` cannot load local custom boards yet (`wokwi-custom-board` is web-only for testing).

## How to preview the SVG board (web)

1. Open a new project on [wokwi.com](https://wokwi.com/).
2. F1 → **Load custom board file…** → select this directory.
3. Set `diagram.json` part type to `wokwi-custom-board`.
4. Rewire connections to pin names `4`, `5`, `8`, `9`, `11`, `12`, `13`, `3V3`, `GND` (not DevKit `3V3.1` / `GND.2`).

## How we simulate today (VS Code)

Keep using **`board-esp32-s3-devkitc-1`** in [`diagram.json`](../../diagram.json) with SuperMini GPIO numbers. See [wokwi-simulation.md](../../../../docs/hardware/wokwi-simulation.md).

To get a first-class part in the extension, contribute this (or a refined version) upstream to [wokwi/wokwi-boards](https://github.com/wokwi/wokwi-boards).
