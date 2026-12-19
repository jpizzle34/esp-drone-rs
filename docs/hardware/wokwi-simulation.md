# Wokwi simulation

Simulate **8520 brushed motors**, the **serial REPL**, **joystick mode**, and **MPU-6050 IMU** in [Wokwi](https://wokwi.com/) before flashing the ESP32-S3 SuperMini.

Files live in [`Firmware/esp-drone-rs/`](../../Firmware/esp-drone-rs/):

| File | Purpose |
|------|---------|
| [`wokwi.toml`](../../Firmware/esp-drone-rs/wokwi.toml) | Points Wokwi at the Rust ELF + registers custom chips |
| [`diagram.json`](../../Firmware/esp-drone-rs/diagram.json) | ESP32-S3-DevKitC-1 + 4× SI2300 + 4× DC motor + bat pot on IO10 (SuperMini pins) |
| [`boards/esp32s3-supermini/`](../../Firmware/esp-drone-rs/boards/esp32s3-supermini/) | Draft SuperMini `board.json` + SVG (upstream candidate; not used by VS Code yet) |
| [`chips/`](../../Firmware/esp-drone-rs/chips/) | Custom Wokwi chips (`.chip.c`, `.chip.json`, `.chip.wasm`) |
| [`chips/si2300.chip.wasm`](../../Firmware/esp-drone-rs/chips/si2300.chip.wasm) | Compiled SI2300 low-side switch (required for VS Code sim) |
| [`chips/dc-motor.chip.wasm`](../../Firmware/esp-drone-rs/chips/dc-motor.chip.wasm) | Compiled 8520 DC motor (spinning prop display) |
| [`chips/dc-motor.chip.json`](../../Firmware/esp-drone-rs/chips/dc-motor.chip.json) | Motor pinout + 3.3 V supply control |
| [`chips/dc-motor.chip.c`](../../Firmware/esp-drone-rs/chips/dc-motor.chip.c) | Motor simulation source |
| [`chips/si2300.chip.json`](../../Firmware/esp-drone-rs/chips/si2300.chip.json) | SI2300 pinout (gate, drain, source) |
| [`chips/chip-diode.chip.wasm`](../../Firmware/esp-drone-rs/chips/chip-diode.chip.wasm) | 1N5819 Schottky flyback (freewheel) |
| [`chips/chip-diode.chip.c`](../../Firmware/esp-drone-rs/chips/chip-diode.chip.c) | Diode sim source ([drf5n/Wokwi-Chip-Diode](https://github.com/drf5n/Wokwi-Chip-Diode)) |

Build output goes to `Firmware/esp-drone-rs/target/` (same folder as `wokwi.toml`).

## Circuit (matches the SuperMini pin map)

Wokwi still has **no** ESP32-S3 SuperMini board part. Built-in alternatives checked:

| Part | Verdict |
|------|---------|
| `board-esp32-s3-devkitc-1` | **Used** — same MCU; exposes GPIO 4/5/8–13 for motors, IMU, LED |
| `board-xiao-esp32-s3` | Smaller Type-C S3, but pinout omits GPIO 11/12/13 |
| `board-aitewinrobot-esp32c3-supermini` / `…-h2-supermini` | SuperMini look, wrong chip |

The diagram keeps **ESP32-S3-DevKitC-1** with SuperMini GPIOs (`flashSize` 4, USB Serial/JTAG). Labels in the diagram show the SuperMini header map. A draft custom board (SVG + pin map) lives in [`boards/esp32s3-supermini/`](../../Firmware/esp-drone-rs/boards/esp32s3-supermini/) for a future [wokwi-boards](https://github.com/wokwi/wokwi-boards) PR; VS Code cannot load local custom boards yet. The serial monitor is USB Serial/JTAG, so the diagram does not wire TX and RX.

Each motor channel is an **SI2300** N-channel MOSFET as a low-side switch, gate tied straight to the GPIO, plus a flyback diode. The four motors are in parallel on the supply. No series resistors and no pull-downs.

**Battery sense (IO10):** Hardware is a 10 kΩ / 10 kΩ divider from a 1S cell to GPIO10 (pack = pin × 2). Wokwi does **not** simulate resistor dividers ([wokwi-features#203](https://github.com/wokwi/wokwi-features/issues/203)) — a battery plus two resistors would not produce a mid-point voltage on the ADC. The diagram uses a **potentiometer** on GPIO10 as the mid-point stand-in, preset near ~1.9 V so firmware reports a healthy pack (~3.7–4.0 V) after ×2. After ~1 s of in-window samples, `bat` should report `OK battery 3.xx V` (not `no pack` / `unwired`). Turn the knob to try low / critical / unplug behaviour. Automatic 1 Hz `bat …V …` lines stay off until `bat on` (the IMU dashboard sends that).

```
GPIO (PWM) ───────────► SI2300 GATE
motor supply ─────────► motor +  (8520 + terminal; 3V3 POC or 1S LiPo)
                    ┌──►|── 1N5819 (band / cathode → motor +)
motor − ────────────┴──► SI2300 DRAIN
SI2300 SOURCE ────────► GND

1S mid-point (sim) ───► GPIO10  (potentiometer SIG; hardware: 10 kΩ / 10 kΩ)
```

SOT-23 pin order, marking facing you: pin 1 gate, pin 2 source, pin 3 drain. The Wokwi part is a digital switch, so the simulated gate still reads as a logic level.

**Flyback diode:** one **1N5819** per motor. The band (cathode) goes to **motor + / supply**, the anode to **motor − / SI2300 drain**. It clamps inductive kick when the MOSFET turns off.

| Motor | GPIO | Header | Frame corner | Wokwi part |
|-------|------|--------|--------------|------------|
| M1 | 5 | IO5 | Front-right | `motor_m1` |
| M2 | 8 | IO8 | Back-right | `motor_m2` |
| M3 | 9 | IO9 | Back-left | `motor_m3` |
| M4 | 4 | IO4 | Front-left | `motor_m4` |
| Status | 13 | IO13 | — | Orange LED, cathode to GND |
| Battery | 10 | IO10 | — | Potentiometer SIG (÷2 mid-point stand-in) |
| IMU SDA | 11 | IO11 | — | MPU-6050 SDA |
| IMU SCL | 12 | IO12 | — | MPU-6050 SCL |
| IMU INT | 6 | IO6 | — | MPU-6050 INT (data-ready) |

Motors are custom **`chip-dc-motor`** parts (8520 coreless, 48×48 spinning prop). PWM is **15 kHz LEDC** from firmware — same as hardware.

**Power note:** The Wokwi diagram ties motor **+** to the devkit **3V3** pin for a safe, low-torque simulation. On hardware, use **8520 @ 3.8 V** (1S LiPo) for meaningful thrust — motor **+** must not be powered from the ESP **3V3** pin on a real quad; only **GND** is common with the ESP32-S3.

## Setup (one time)

1. Install the [Wokwi for VS Code](https://marketplace.visualstudio.com/items?itemName=wokwi.wokwi-vscode) extension.
2. Install the ESP Rust toolchain — see [README setup](../../README.md#4-install-esp-rust-tools) (`espup install`).
3. **Open the folder** `Firmware/esp-drone-rs` in VS Code (Wokwi reads `wokwi.toml` from the workspace root).

## Build and run

From `Firmware/esp-drone-rs/` (the script loads the ESP environment automatically — no manual `source` needed):

```bash
cd Firmware/esp-drone-rs
./scripts/build-for-wokwi.sh   # first time, or if chip WASM is missing
# day-to-day firmware changes:
cargo build                    # same debug ELF Wokwi uses
```

`build-for-wokwi.sh` also compiles custom Wokwi chip WASM if `wokwi-cli` is available. ELF path: `target/xtensa-esp32s3-espidf/debug/esp-drone-rs`.

In VS Code:

1. **Terminal → Run Build Task** (or `Ctrl+Shift+B`) — choose **Build for Wokwi** (works when the repo root or `esp-drone-rs` folder is open).
2. Command palette → **Wokwi: Start Simulator**.
3. **Stop and restart** the simulator after rebuilding so it reloads the ELF.

Keep the Wokwi tab focused so the simulation keeps running.

## Expected behaviour

1. Serial banner with pin map (`serial command mode`).
2. Orange **IO13** — short blink during init.
3. `Serial command task ready — type 'help'` and `>` prompt. **Motors stay off** until commanded.
4. Orange IO13 — two quick blinks, then 500 ms heartbeat.
5. In the Wokwi serial monitor, try:
   - `arm` — M1→M4 chirp, then armed
   - `motor 2 30` — one motor (requires armed)
   - `joy on` then **E** / **W** / **A** — mix (**Q** disarm)
   - `disarm` — instant all-off
   - `imu on` / `imu off` / `imu cal` — MPU-6050 attitude stream and gyro re-zero
   - `bat` — pack voltage from the IO10 pot mid-point (~3.7–4.0 V `ok` at the default knob); `bat on` / `bat off` for optional 1 Hz telemetry

Full command list: [serial-commands.md](./serial-commands.md).

## LED-only diagram (optional)

[`diagram-led.json`](../../Firmware/esp-drone-rs/diagram-led.json) swaps motors for LEDs and still includes the same IO10 bat potentiometer. Rename it to `diagram.json` to use, or see [motor-led-flash-test.md](./motor-led-flash-test.md).

## Troubleshooting

| Issue | Fix |
|-------|-----|
| **`Missing chip Breakout`** (SI2300, motor, or diode) | Custom chips need **`.chip.wasm`** + `[[chip]]` in `wokwi.toml`. Run `./scripts/build-for-wokwi.sh`, then **restart** the simulator. |
| Firmware file not found | Run `cargo build` or `./scripts/build-for-wokwi.sh`. ELF: `target/xtensa-esp32s3-espidf/debug/esp-drone-rs` |
| Stale firmware in sim | **Stop** Wokwi completely, rebuild, **Start Simulator** again |
| Wrong workspace root | Open `Firmware/esp-drone-rs`, not the repo root |
| `~/export-esp.sh` not found | Run `espup install`. `cargo build` and the helper scripts load it automatically |
| `LIBCLANG_PATH` / linker errors | Re-run `espup install` so `~/export-esp.sh` exists, then `cargo build` |
| Simulation hangs / boot loop | Click the Wokwi panel; check serial for panic after `NVS initialized` |
| No `>` prompt | Wait for `Serial command task ready`; click serial monitor input |
| Motors never spin | Type `arm` first, then `motor 2 30` or `joy on` |
| Wrong motor order | Compare labels M1–M4 with [esp32s3-supermini.md](./esp32s3-supermini.md) |
| IMU init failed | Add MPU-6050 (SDA→GPIO11, SCL→GPIO12, INT→GPIO6, VCC→3V3, GND) or ignore for motor-only tests |
| IMU INT wait failed | MPU INT must reach GPIO6. Without that edge the sample task holds the last attitude |
| `bat` says `no pack` / `unwired` with a mid-pack voltage | IO10 needs the pot (`pot_bat`). Restart the sim after diagram edits. Knob too low (&lt; ~2.9 V pack) also looks like no pack. Large knob swings during the first second delay latch |
| Battery / 10 kΩ divider does nothing | Expected — Wokwi ignores resistor dividers on ADC pins; use the pot mid-point stand-in |
| Multiple motors spin together | Wiring fault in diagram — each GPIO must drive only one SI2300 gate |
| Joystick keys ignored | Type `joy on` first; use **E/C/W/A/S/D**, not command lines |

## Optional: Wokwi CLI (CI)

For automated checks you can use [wokwi-ci](https://docs.wokwi.com/vscode/ci) with a `wokwi-cli` token — not required for local development.
