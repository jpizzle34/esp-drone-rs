# ESP32-S3 Type-C SuperMini

**Default board.** Cargo feature `board-esp32s3-supermini` (crate default), target `xtensa-esp32s3-espidf`, `MCU=esp32s3` in [`.cargo/config.toml`](../../Firmware/esp-drone-rs/.cargo/config.toml).
Console and flash are the USB-C port (USB Serial/JTAG on GPIO 19 and 20). Unplugging that cable after the host has been seen cuts the motors — see [serial-commands.md](./serial-commands.md).

## Pin map

| Signal | GPIO | Header | Notes |
|--------|------|--------|-------|
| M4 front-left | 4 | IO4 | |
| M1 front-right | 5 | IO5 | |
| M2 back-right | 8 | IO8 | |
| M3 back-left | 9 | IO9 | |
| Battery | 10 | IO10 | ADC1. 10 kΩ / 10 kΩ divider, 100 nF to GND |
| IMU SDA | 11 | IO11 | MPU-6050 |
| IMU SCL | 12 | IO12 | MPU-6050 |
| IMU INT | 6 | IO6 | MPU-6050 data-ready. Required. |
| Status LED | 13 | IO13 | External LED, cathode to GND |

GPIO 3 is unused (strapping). GPIO 19 and 20 stay on USB. The sample task waits on INT; leave IO6 unwired and the IMU holds the last attitude.

From above, M1 and M3 spin clockwise and M4 and M2 spin counterclockwise. Positive yaw (nose right) speeds up M2 and M4.

## Battery

Same 1S divider as the Elegoo build. The cell must not go straight to IO10. Without the divider, `bat` stays "no pack" and arming still works. IO10 is on **ADC1**, so battery sensing coexists cleanly with WiFi SoftAP (ADC2 cannot be used while WiFi is active).

## WiFi / CRTP and dual-core split

The firmware brings up a WiFi SoftAP (`ESP-DRONE_<MAC>`, password `12345678`, IP `192.168.43.42`, UDP `2390`/`2399`) on **Core 0** alongside the serial REPL, USB failsafe, and battery monitor. The IMU sample task and 250 Hz stabilizer are pinned to **Core 1**. Once a radio commander session is live, unplugging USB-C does not cut motors; the 500 ms radio watchdog (and WiFi station disconnect check) handles link-loss disarm instead. See [serial-commands.md](./serial-commands.md).

## Elegoo image

The Elegoo profile is still in the tree. To build it, set the Cargo target back to `xtensa-esp32-espidf`, `MCU` to `esp32`, and pass `--no-default-features --features board-elegoo-poc`.

Wokwi has no SuperMini part. Simulation uses **ESP32-S3-DevKitC-1** on this pin map; a draft SuperMini SVG lives under `Firmware/esp-drone-rs/boards/esp32s3-supermini/`. See [wokwi-simulation.md](./wokwi-simulation.md).
