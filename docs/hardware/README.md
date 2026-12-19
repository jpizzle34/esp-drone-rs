# Hardware documentation

Pinout and wiring for the Rust firmware (`Firmware/esp-drone-rs/`).

**Default boot behaviour:** **disarmed** serial REPL (`arm` / `disarm`, `motor`, `joy on` when armed, `imu on/off`, `bat` / optional `bat on`). On the SuperMini, unplugging USB-C after the host has been seen cuts the motors. See [serial-commands.md](./serial-commands.md).

| Document | Description |
|----------|-------------|
| [serial-commands.md](./serial-commands.md) | **UART REPL** — motor commands, joystick mode, IMU stream |
| [esp32s3-supermini.md](./esp32s3-supermini.md) | **Default board** — ESP32-S3 SuperMini pin map |
| [elegoo-esp32-wroom32.md](./elegoo-esp32-wroom32.md) | Alternate — Elegoo board overview and pin profiles |
| [poc-left-header-wiring.md](./poc-left-header-wiring.md) | Alternate — Elegoo left-header POC wiring |
| [wokwi-simulation.md](./wokwi-simulation.md) | **Wokwi** — simulate motors + MPU-6050 in VS Code |
| [motor-led-flash-test.md](./motor-led-flash-test.md) | **Optional** — LED GPIO checks and sequential bench tests |
| [frame-90mm.html](./frame-90mm.html) | **90 mm X frame** — top view, interactive 3D model, and print dimensions for the 8520 / 55 mm build |
| [IMU live dashboard](../../tools/imu-dashboard/README.md) | Browser graphs for the serial IMU stream, plus CSV/JSONL session export (`tools/imu-dashboard`) |

## Build and flash

All Rust commands run from **`Firmware/esp-drone-rs/`**. `cargo build` / `cargo run` and the helper scripts in `scripts/` load the ESP toolchain automatically — see the [README](../../README.md#helper-scripts).

```bash
cd Firmware/esp-drone-rs
./scripts/flash.sh          # release — build + flash + monitor
./scripts/build-for-wokwi.sh  # debug build for Wokwi (or use `cargo build`)
```

## Firmware source (`Firmware/esp-drone-rs/src/`)

```text
src/
├── main.rs           composition root
├── board/            BoardProfile + PeripheralPins (SuperMini default, Elegoo alternate, ESPLANE_V1 planned)
├── drivers/
│   ├── motors/       LEDC PWM + MotorWiring + optional bench tests [active]
│   ├── imu/          MPU6050 I2C + ImuWiring [active]
│   └── power/        1S battery ADC + low-pack cut [active]
├── sensors/          IMU sample task, gyro bias (sensors::init) [active]
├── estimation/       Mahony attitude [active]
├── flight/           attitude PID, X mixer, 250 Hz stabilizer [active]
├── comm/             serial REPL + joystick [active]
└── safety/           MotorGate arming + SuperMini USB failsafe [active]
```

**Board pin maps**

- **SuperMini (default):** [`esp32s3_supermini.rs`](../../Firmware/esp-drone-rs/src/board/esp32s3_supermini.rs) — `xtensa-esp32s3-espidf` / `MCU=esp32s3`; GPIO claimed via [`BoardProfile::take`](../../Firmware/esp-drone-rs/src/board/profile.rs) → [`PeripheralPins::split`](../../Firmware/esp-drone-rs/src/board/profile.rs)
- **Elegoo POC (alternate):** [`elegoo_esp32_wroom32.rs`](../../Firmware/esp-drone-rs/src/board/elegoo_esp32_wroom32.rs) — `POC_LEFT_HEADER`; target `xtensa-esp32-espidf`, `MCU=esp32`, `--no-default-features --features board-elegoo-poc`
- **ESPLANE_V1 (planned):** [`esplane_v1.rs`](../../Firmware/esp-drone-rs/src/board/esplane_v1.rs) — GPIO constants; full [`BoardProfile`](../../Firmware/esp-drone-rs/src/board/profile.rs) not implemented yet

**Boot sequence:** init motors (off, disarmed) + IMU → serial REPL → status LED heartbeat. All PWM via [`safety/motor_gate.rs`](../../Firmware/esp-drone-rs/src/safety/motor_gate.rs).
