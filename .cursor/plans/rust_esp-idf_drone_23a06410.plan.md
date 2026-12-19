---
name: Rust ESP-IDF Drone
overview: Incremental Rust + ESP-IDF firmware. Default image is ESP32-S3 SuperMini (Xtensa LX7); Elegoo ESP32-WROOM-32 remains an alternate profile. POC phases proved build/flash/I2C/PWM; grow toward a flyable MVP, then WiFi/CRTP and product features in priority-ranked phases.
todos:
    - id: p0-toolchain
      content: "Phase 0: esp-drone-rs scaffold — build, flash, serial log on ESP32-WROOM-32 devkit"
      status: completed
    - id: p1-poc-imu
      content: "Phase 1 POC: I2C MPU6050 on D14/D13. Board was rotated and the readings look right. MPU axes are the body axes — no extra software rotation."
      status: completed
    - id: p1-poc-motor
      content: "Phase 1 POC: LEDC PWM and serial motor commands"
      status: completed
    - id: p2-bench-quad
      content: "Phase 2: 4-motor bench, arming gate, disarmed by default. SI2300 low-side + 1N5819 per channel is the documented motor stage, not new work."
      status: completed
    - id: p3-attitude-fw
      content: "Phase 3 firmware: Mahony, angle/rate PID, X mixer, 250 Hz stabilizer (not 1 kHz; now pinned to core 1 with IMU), serial att. Flight exit is a separate task."
      status: completed
    - id: p5-battery-fw
      content: "1S voltage sense and low-pack cut in firmware (D34 / GPIO34, ADC1, divider ×2, bat). Guard stays idle until a stable pack is seen."
      status: completed
    - id: frame-page
      content: "Frame design page docs/hardware/frame-90mm.html — 90 mm shaft-to-shaft, interactive 3D. 55 mm props are an assumption. Printing is separate."
      status: completed
    - id: p5-battery-wiring
      content: "Not started: wire the pack divider and confirm bat on the bench — SuperMini IO10 (or Elegoo D34): 10 kΩ LiPo+ to sense, 10 kΩ sense to GND, 100 nF to GND. Do not tie the cell straight to the pin. No flight required."
      status: pending
    - id: p3-mixer-check
      content: "Not started: props-off mixer sign check — arm, att on, att thrust 15, low side speeds up. No flight required. 2026-12-19 mixer review: X-mix signs match SuperMini M1 IO5 FR / M2 IO8 BR / M3 IO9 BL / M4 IO4 FL; log corrections raise the low side. Hardware tilt check still open. Hold the craft level so all four duties stay non-zero."
      status: pending
    - id: p3-att-imu-recover
      content: "In progress: att thrust was cutting motors because IMU recover() slept ~300 ms, past the 100 ms stale-sample disarm. Short I2C faults now only clear the FIFOs. Hardware retest still needed — a new SuperMini (USB serial D4:05:92:40:E1:A4, COM6) appeared 2026-12-19, then USB dropped during usbipd attach before flash."
      status: in_progress
    - id: imu-data-ready-int
      content: "Completed: 250 Hz IMU sample task waits on MPU-6050 data-ready. INT is SuperMini IO6 and Elegoo D35. Stabilizer stays 250 Hz. Hardware INT wire still needed (IO6 / D35)."
      status: completed
    - id: board-layout-seam
      content: "Completed: shared LEDC motor wiring, chip-selected battery ADC calibration, and sdkconfig.defaults.<mcu>. Cargo target plus MCU selects the image. SuperMini is the default. A new same-chip layout is a BoardProfile. No runtime board switch."
      status: completed
    - id: board-esp32s3-supermini
      content: "Completed: ESP32-S3 SuperMini is the default image (xtensa-esp32s3-espidf). Pins: motors M1–M4 IO5/IO8/IO9/IO4, IMU IO11/IO12, battery IO10, LED IO13. USB-C console. Board booted 2026-12-19: IMU ready, serial REPL answered. Elegoo profile stays in the tree. Separate from ESP-FLY S3. Does not replace the props-off mixer check."
      status: completed
    - id: frame-measure-prop
      content: "Completed: prop diameter measured 75 mm. Firmware has no prop-size input. 55 mm on the frame page was the old assumption."
      status: completed
    - id: frame-print
      content: "Not started: do not print the 90 mm frame for 75 mm props. Opposite shafts are 90 mm, so adjacent shafts are ~64 mm and the discs overlap. Resize the frame first."
      status: pending
    - id: frame-resize-75mm
      content: "Not started: resize the frame for 75 mm props. Adjacent shafts need more than 75 mm plus clearance; 90 mm opposite-shaft spacing is too small."
      status: pending
    - id: dash-battery
      content: "Show battery on the IMU dashboard and on its 3D airframe view. Firmware 1 Hz bat line is opt-in (bat on); dashboard sends bat on on connect. bat still answers on demand."
      status: completed
    - id: dash-log-export
      content: "Completed: IMU dashboard persists the live session on the host and exports CSV (time series) plus JSONL (full event log) for tuning debug."
      status: completed
    - id: pid-nvs-persist
      content: "Completed: apply stays runtime-only. pid save / dashboard save default overwrites NVS boot defaults with the currently applied PID set. Boot restores that set. pid defaults restores the saved boot set. Hardware flash and reboot check still needed."
      status: completed
    - id: p3-usb-failsafe
      content: "Completed: SuperMini USB unplug cuts motors after the host has been seen (~500 ms latch, ~250 ms drop). Replug stays disarmed. Wokwi without SOF stays idle. Elegoo UART cannot see host SOF. Bench unplug retest still needed."
      status: completed
    - id: p3-two-prop-low-thrust
      content: "Completed: user confirmed all four motors can spin. Earlier two/three-prop logs were mixer clamp on a nose-up hold, not a dead M4. Remaining issue is PID overshoot/instability, tracked under mixer check and tethered hover."
      status: completed
    - id: p3-tether-hover
      content: "Not started: tethered hover, then rate-then-angle tune. Phase 3 exit. Airframe AUW is 90 g. 2026-12-19: user reports all motors spin but the craft is unstable and may overshoot. Do mixer sign check first, then rate then angle, props-off until tethered. Do not fly untethered. 2026-12-19: firmware roll-rate/pitch-rate defaults are 1000 350 10. Angle loops and yaw-rate stay Crazyflie. Hover likely 55–75% thrust. Flash still needed; NVS save from an earlier tune would override the new defaults."
      status: pending
    - id: pid-rate-defaults
      content: "Completed: firmware roll-rate/pitch-rate defaults are 1000 350 10. Angle and yaw-rate stay Crazyflie. Dashboard PID_DEFAULTS and serial docs match. Flash still needed; an existing NVS save still boots until factory+save or chip erase."
      status: completed
    - id: p4-wifi-crtp
      content: "Completed (firmware + dashboard): Phase 4 — WiFi SoftAP (ESP-DRONE_<MAC>, 192.168.43.42, UDP 2390/2399), CRTP link/platform/mem/param/log/RPYT/stop, 500 ms + station-disconnect watchdog, core 0/1 split, dashboard --link wifi with explicit Disarm. Hardware/phone flight check still needed."
      status: completed
    - id: p4-wifi-thrust-dead
      content: "Completed: LiteWing USB-powered tests chirped then browned out. Pack-powered retest 2026-12-19: chirp, arm, thrust with motor duties, no BOD. Two-prop observation is pitch correction on a nose-up held board, not this brownout cut."
      status: completed
    - id: p5-autoland
      content: "Not started: auto-land thresholds beyond the existing low-pack cut"
      status: pending
    - id: p5-leds
      content: "Not started: status LED sequences and boot patterns"
      status: pending
    - id: p5-buzzer
      content: "Not started: buzzer / sound cues"
      status: pending
    - id: p5-mag-baro
      content: "Not started: magnetometer + baro (HMC5883L, MS5611)"
      status: pending
    - id: p5-kalman
      content: "Not started: Kalman estimator"
      status: pending
    - id: p5-pos-hold
      content: "Not started: position hold (PMW3901 flow deck)"
      status: pending
    - id: p5-param-log
      content: "Not started: runtime param/log tuning"
      status: pending
    - id: p5-esp-now
      content: "Not started: ESP-NOW radio control"
      status: pending
    - id: p5-esp-fly-s3
      content: "Not started: ESP-FLY S3 pin profile"
      status: pending
    - id: p5-esplane-v1
      content: "Not started: ESPLANE_V1 board profile. esplane_v1.rs holds pin constants only; the feature does not build."
      status: pending
isProject: false
---

# Rust + ESP-IDF Quadcopter — Incremental Plan

## Strategy

Build **incrementally with quick wins first**. Each phase has a narrow scope, a concrete hardware setup, and pass/fail exit criteria before moving on. The existing C firmware in `[Firmware/esp-drone/](Firmware/esp-drone/)` stays as **reference only** — we port behavior, not files.

**End target:** Rust on ESP-IDF (`esp-idf-rs`), FreeRTOS underneath. **Default board:** ESP32-S3 SuperMini (`xtensa-esp32s3-espidf`). Elegoo ESP32-WROOM-32 stays as an alternate image. The stabilizer runs at **250 Hz** pinned to **Core 1** alongside the IMU sample task; WiFi/CRTP, serial REPL, USB failsafe, and battery monitor run on **Core 0**. A 1 kHz loop waits on a faster sensor.

**Near-term focus:** Phases 0–2 are done. Phase 3 firmware is in; the flight exit is not. SuperMini boot on the physical board is confirmed (2026-12-19). Pack-powered LiteWing thrust works, and the user confirmed all four motors can spin. Mixer mapping looks correct. Firmware roll-rate/pitch-rate defaults are now `1000 350 10`. IMU sampling is paced by MPU data-ready; wire INT (**IO6** on SuperMini, **D35** on Elegoo) before expecting live samples. Next hardware with no flight: props-off mixer sign check (hold level, `att thrust 15`, low side speeds up), then a tethered rate-then-angle tune. Pack divider (`bat` — **IO10** on SuperMini, **D34** on Elegoo) is still unwired.

This file is the only task and decision log. Cursor rule `.cursor/rules/update-plan.mdc` requires updating it when a task is added, started, or completed: set the `todos` status, mark the phase or backlog row with `**Status:**`, and record decisions under `## Decisions`. YAML `pending` covers both **in progress** and **not started**; the todo text and the phase body say which.

## Decisions

Newest first. One or two lines. Date is when the decision was recorded.

- 2026-12-19: IMU sampling stays 250 Hz and is paced by the MPU-6050 data-ready interrupt. SuperMini INT is IO6; Elegoo INT is D35. Stabilizer stays 250 Hz. Chip sample divider is set so data-ready fires at 250 Hz.
- 2026-12-19: Firmware roll-rate and pitch-rate defaults are `1000 350 10`. Angle loops and yaw-rate stay the Crazyflie numbers. `pid factory` restores this firmware set. A board that already saved NVS gains still boots those until `pid factory` + `pid save` or a chip erase.
- 2026-12-19: User rate PID to keep: roll-rate and pitch-rate `1000 350 10` (P=1000, I=350, D=10). Yaw-rate and the angle loops were not given.
- 2026-12-19: PID apply stays runtime-only. `pid save` and the dashboard **save default** button overwrite NVS boot defaults with the currently applied gains. `pid defaults` restores that saved set. Crazyflie factory numbers remain available with `pid factory` and are the boot set until the first save.
- 2026-12-19: IMU dashboard will persist the live session on the host and export CSV (time series) plus JSONL (full event log) so a tune can be reviewed offline. Recording includes IMU samples, motor duties, commands, PID lines, and serial/WiFi text — not only the 200-line on-screen log.
- 2026-12-19: PID estimate only, no flash. 90 g AUW on 8520 / 75 mm likely hovers near 55–75% `att thrust`. Conservative first-tether set: angle roll/pitch `5.0 2.0 0`, rate roll/pitch `180 300 2.0`, yaw-rate `100 16.7 0`. Boot gains stay Crazyflie ESP32 defaults until a tethered hover. Bench 2–13% holds are below hover and 0-clamp, so they do not finalize gains.
- 2026-12-19: User confirmed all four motors can spin. Mixer review: `mix_x` signs and SuperMini pins M1 IO5 FR, M2 IO8 BR, M3 IO9 BL, M4 IO4 FL match the log (nose-down raises front, nose-up raises rear, left-down raises left). Remaining instability is PID overshoot at Crazyflie ESP32 defaults, not mix mapping. No gain change and no flash this turn. Tune path: props-off mixer check, then rate, then angle, then tethered hover.
- 2026-12-19: Above 25% retry: user saw 3 props spin. Serial held M4 (front-left, IO4) at 0 through 29–37% and at 1–2% at 43–44%, while M1/M2/M3 had duty. Brief 52% commanded M4=40. Mixer/pin map unchanged; M4 still needs a props-off spin check.
- 2026-12-19: Pack-powered LiteWing thrust works (no BOD). Rest pitch ~+6 to +8°. At 2–16% thrust the mixer clamped front M1/M4 to 0 and drove rear M2/M3; 24% and 42% commanded all four. Two props firing is attitude correction on a nose-up held board, not a pin-map or mixer-sign bug. Firmware unchanged.
- 2026-12-19: Latest LiteWing USB test: chirp, arm, 22% thrust with motor duties, then USB drop. Retry chirped and armed, then `BOD` before any `att thr` line. User sees chirp then no thrust because the board browns out on USB power.
- 2026-12-19: LiteWing SuperMini capture: first radio arm applied 37% thrust then the 500 ms commander watchdog (`Timeout`) cut motors. A second arm tracked live thrust 53%→0→59% until `BOD` brownout on USB power. IMU sample-lost was not the cut.
- 2026-12-19: App partition is ESP-IDF single-app large (1.5 MB factory). The WiFi/CRTP release image is ~1.13 MB and does not fit the default 1 MB slot on the 4 MB SuperMini flash. Cargo's espflash runner passes `partitions.csv` so `flash.sh` uses that table.
- 2026-12-19: Radio arm chirp runs off the CRTP task so commander packets and the 500 ms watchdog stay live. After attitude enable the stabilizer waits up to 300 ms for a fresh IMU sample before cutting. Serial `arm` still chirps on the REPL thread.
- 2026-12-19: Radio watchdog disarms (`DisarmReason::LinkLost`) after 500 ms without commander packets or immediately on WiFi station disconnect / UDP peer loss; USB failsafe yields while a radio session is live (`RadioHold`). Explicit remote disarm uses CRTP Generic Commander Stop (`port 7 ch 0 [0]`) from dashboard `--link wifi` (stock phone app has no disarm button: thrust 0 stops motors, watchdog disarms on link loss).
- 2026-12-19: Dual-core split: IMU sample task and 250 Hz stabilizer pinned to Core 1 (`FLIGHT_CORE`); WiFi/CRTP, serial REPL, USB failsafe, and battery monitor pinned to Core 0 (`RADIO_CORE`).
- 2026-12-19: WiFi/CRTP (Phase 4) pulled forward with IMU dashboard `--link wifi` telemetry/PID/commander/Disarm in the same slice.
- 2026-12-19: Full drone all-up weight is 90 g. Airframe is 8520 coreless, 75 mm props, 1S. Boot PID defaults stay the Crazyflie ESP32 numbers until a tethered tune lands.
- 2026-12-19: Tethered-hover failsafe: SuperMini USB Serial/JTAG host drop disarms and cuts motors. Guard latches only after ~500 ms of SOF, then cuts after ~250 ms gone. Wokwi without SOF stays idle. Elegoo CP2102 cannot see USB host frames.
- 2026-12-19: Props measured 75 mm. Firmware mixer, PID, and `att thrust` stay duty-percent; there is no prop-diameter constant. The 90 mm opposite-shaft frame cannot take 75 mm props (adjacent shafts ~64 mm). Do not print that frame until it is resized.
- 2026-12-19: Short IMU I2C faults only clear the bus FIFOs. Full MPU re-init waits until ~200 bad reads, because that re-init sleeps ~300 ms and the stabilizer disarms attitude mode after 100 ms without a sample.
- 2026-12-19: Positive yaw is nose right. Firmware negates MPU-6050 gyro Z before bias, Mahony, the IMU stream, and the yaw rate loop. Roll and pitch stay on the chip axes.
- 2026-12-19: IMU dashboard default serial port is the first of `/dev/ttyACM0` (SuperMini) then `/dev/ttyUSB0` (Elegoo). `--port` still overrides.
- 2026-12-19: SuperMini physical boot confirmed over USB Serial/JTAG (`/dev/ttyACM0` after usbipd attach). IMU WHO_AM_I=0x68, gyro calibrated, serial REPL answered `imu`. Props-off mixer check and pack divider remain open.
- 2026-11-28: Battery 1 Hz `bat …V …` telemetry is off by default (`bat on` / `bat off`, same style as IMU). The IMU dashboard sends `bat on` on connect. Pack latch allows ~1.0 V peak-to-peak and PRESENT/SANE highs of 4.70 / 5.20 V so Wokwi ADC wander still reports `ok`; floating near 0 V stays unwired.
- 2026-11-28: Wokwi battery sense on IO10 uses a potentiometer mid-point stand-in (~1.9 V → pack ~3.8 V after ×2). Real hardware stays 10 kΩ / 10 kΩ; Wokwi ignores resistor dividers on ADC pins, so a battery + two resistors would not drive `bat`.
- 2026-11-28: Re-checked Wokwi: still no ESP32-S3 SuperMini. XIAO S3 lacks GPIO 11–13; C3/H2 SuperMini parts are wrong MCU. Keep `board-esp32-s3-devkitc-1` in `diagram.json`; draft SuperMini board SVG under `Firmware/esp-drone-rs/boards/esp32s3-supermini/` for a future wokwi-boards PR (VS Code cannot load local custom boards yet).
- 2026-11-28: Docs and README treat SuperMini as the default image; Elegoo stays documented as the alternate (target + MCU + `board-elegoo-poc`).
- 2026-11-28: rust-analyzer targets `xtensa-esp32s3-espidf` / `MCU=esp32s3` / `board-esp32s3-supermini`, matching `.cargo/config.toml`. Elegoo analysis needs a manual switch of those three.
- 2026-11-28: Wokwi uses `board-esp32-s3-devkitc-1` wired to the SuperMini pins, with USB Serial/JTAG. There is no SuperMini part in Wokwi.
- 2026-11-19: The battery task can print `bat 3.92V ok` once a second for the IMU dashboard (now opt-in via `bat on`). `bat` still answers on demand. The gauge is linear from 3.00 V to 4.20 V; unwired means no pack.
- 2026-11-19: Attitude firmware is Mahony, angle/rate PID, an X mixer, and a 250 Hz stabilizer in `flight/stabilizer.rs`. It is not core-pinned. Phase 3 stays in progress until the props-off mixer check and a tethered hover.
- 2026-11-19: 1S voltage sense and the low-pack cut are in `drivers/power/`. The D34 divider is not wired. Auto-land beyond that cut stays later. MPU-6050 axes are the body axes; there is no extra software rotation.
- 2026-11-19: `docs/hardware/frame-90mm.html` is the frame design (90 mm shafts). 55 mm props are an assumption until measured. The frame is not printed.
- 2026-11-19: This plan is the tracker. New tasks, completions, and decisions are written here as they happen, not in a separate doc.

---

## POC hardware (Phases 0–2)

**Status:** completed (2026-11-19).

**Board:** Elegoo ESP32-WROOM-32 — `**POC_LEFT_HEADER` profile (all signals on left header, VIN bottom-left). Documented in `[docs/hardware/](docs/hardware/)`.

| Item        | Header / GPIO                                         |
| ----------- | ----------------------------------------------------- |
| Status LED  | **D27 / GPIO 27** (external LED; onboard D2 not used) |
| IMU I2C     | **D14 SDA, D13 SCL, D35 INT** (GPIO 14, 13, 35)       |
| Motor M1–M4 | **D32, D33, D25, D26** (GPIO 32, 33, 25, 26)          |
| Battery     | **D34 / GPIO 34** — ADC1, input-only. Divider not wired. |
| 3V3 / GND   | Right **3V3** for IMU; **GND** on either header       |

Code: `[Firmware/esp-drone-rs/src/board/elegoo_esp32_wroom32.rs](Firmware/esp-drone-rs/src/board/elegoo_esp32_wroom32.rs)`

Motor stage, already documented, not open work: each channel is an **SI2300** low-side switch and a **1N5819** across the motor. See `[docs/hardware/poc-left-header-wiring.md](docs/hardware/poc-left-header-wiring.md)`.

POC wiring diagram (minimal):

```mermaid
flowchart LR
    esp32["ESP32-WROOM-32"]
    mpu["MPU6050 breakout"]
    mot["SI2300 + motor"]

    esp32 -->|"I2C D14/D13 + INT D35"| mpu
    esp32 -->|"LEDC D32 D33 D25 D26"| mot
```

### Airframe

- **Design page** — **completed** (2026-11-19). `[docs/hardware/frame-90mm.html](docs/hardware/frame-90mm.html)`: 90 mm shaft-to-shaft, interactive 3D viewer. **55 mm props are an assumption, not a measurement.**
- **Measure the real prop diameter** — **completed** (2026-12-19). Props are **75 mm**.
- **Resize the frame for 75 mm props** — **not started.** Opposite shafts 90 mm means adjacent shafts ~64 mm; 75 mm discs overlap.
- **Print the frame** — **not started.** Do not print the 90 mm design for these props.

---

## Architecture (unchanged principle)

- **Stack:** `[esp-idf-sys](https://github.com/esp-rs/esp-idf-sys)` + `[esp-idf-hal](https://github.com/esp-rs/esp-idf-hal)` + `[esp-idf-svc](https://github.com/esp-rs/esp-idf-svc)` (WiFi SoftAP + UDP CRTP active on Core 0)
- **Target (default):** `xtensa-esp32s3-espidf`, `MCU=esp32s3`, ESP-IDF **v5.5.3**. Elegoo alternate: `xtensa-esp32-espidf` / `MCU=esp32`.
- **Not** `esp-hal` (no_std) — you asked to keep ESP-IDF
- **Flight loop (in tree):** 250 Hz, same rate as the IMU sample task, both pinned to **Core 1** (`FLIGHT_CORE`). 1 kHz waits on a faster sensor. WiFi/CRTP, serial, USB failsafe, and battery run on **Core 0** (`RADIO_CORE`).

---

## Repo layout (single crate, module tree)

```
Firmware/
  esp-drone/          # existing C — reference only
  esp-drone-rs/       # Rust firmware (single binary crate)
    Cargo.toml
    src/
      main.rs         # composition root
      board/          # SuperMini [default]; Elegoo [alternate]; ESPLANE_V1 constants only
      drivers/        # motors, imu, power (1S sense + cut) [active]
      sensors/        # IMU 250 Hz + gyro bias [active]
      estimation/     # Mahony fusion [active]
      flight/         # angle/rate PID, X mixer, 250 Hz stabilizer [active]
      comm/           # serial REPL, att, bat; WiFi SoftAP + CRTP/UDP [active, core 0]
      safety/         # arming gate, core pinning, USB failsafe + RadioHold [active]
```

Split into separate workspace crates later only if compile times or coupling warrant it.

---

## Phase 0 — Rust on ESP32 works (quick win #1)

**Status:** completed (2026-11-19).

**Goal:** Prove WSL2 toolchain → build → flash → serial log on real hardware.

**Scope:**

- Scaffold from `[esp-rs/esp-idf-template](https://github.com/esp-rs/esp-idf-template)`, MCU `esp32`
- `sdkconfig.defaults`: 240 MHz, dual-core, 4 MB flash, no PSRAM
- `main.rs`: NVS init, boot banner, blink devkit LED (GPIO 2 on many DevKitC boards). POC blink landed on an external LED on **D27**.

**Host setup:**

```bash
cargo install cargo-generate espup espflash ldproxy
espup install && source ~/export-esp.sh
cd Firmware/esp-drone-rs && cargo build
espflash flash --monitor target/xtensa-esp32-espidf/debug/drone
```

**Exit criteria:** Device boots, Rust log visible on monitor, LED blinks. **Stop here if this fails** — fix toolchain before any drivers.

**Effort:** ~0.5–1 day

---

## Phase 1 — POC drivers (quick wins #2 and #3)

**Status:** completed (2026-11-19). Both slices below are done.

### Phase 1a — MPU6050 over I2C

**Status:** completed (2026-11-19).

**Goal:** Confirm Rust I2C + register reads match reality.

**Scope:**

- Minimal MPU6050 driver (init, gyro/accel read, scales) — not full 3500-line C driver
- FreeRTOS task @ 100–250 Hz printing roll/pitch/yaw derived from accel (no fusion yet)
- Pins landed on the POC left header: **SDA D14 / GPIO 14, SCL D13 / GPIO 13**

**Landed:** The user physically rotated the board and the readings look right. Firmware treats the MPU-6050 axes as the body axes. There is no extra software rotation. Fusion came later, in Phase 3.

**Reference C:** `[mpu6050.c](Firmware/esp-drone/components/drivers/i2c_devices/mpu6050/mpu6050.c)`, sensor task in `[sensors_mpu6050_hm5883L_ms5611.c](Firmware/esp-drone/components/core/crazyflie/hal/src/sensors_mpu6050_hm5883L_ms5611.c)`

**Exit criteria:** Tilt the board → printed angles change smoothly; I2C address 0x68 detected.

**Effort:** ~1–2 days

### Phase 1b — LEDC PWM (motor or LED)

**Status:** completed (2026-11-19).

**Goal:** Confirm Rust can drive PWM the way `[motors.c](Firmware/esp-drone/components/drivers/general/motors/motors.c)` does.

**Scope:**

- One LEDC channel on a safe GPIO (e.g. 25)
- Serial command: `motor 0..100` sets duty cycle
- Optional: swap LED for one brushed motor on bench **with prop removed**

**Exit criteria:** Duty cycle changes motor/LED speed monotonically; no watchdog resets.

**Effort:** ~0.5–1 day

---

## Phase 2 — Bench quad + arming gate

**Status:** completed (2026-11-19).

**Goal:** All four motor channels work; safe arming semantics before closed-loop flight.

**Scope:**

- Extend LEDC to 4 channels on POC GPIOs **D32, D33, D25, D26**
- Motor test chirp on arm (from C `motors.c` test tones)
- `board` module: Elegoo POC profile is the one that builds. ESPLANE_V1 is constants only — see Phase 5, **not started**
- Arming: disarmed by default; arm only via explicit serial command; disarm on any error
- Motor stage already in the wiring doc: **SI2300** gate driven by the GPIO, **1N5819** across each motor. Not a new task.

**Deferred at the time:** attitude control and battery ADC. Both firmwares have since landed (Phase 3 attitude firmware, battery sense below). WiFi is still Phase 4.

**Exit criteria:** All 4 motors respond to manual throttle mix test; disarm kills PWM immediately.

**Effort:** ~2–3 days

---

## Phase 3 — Flyable MVP (closed loop)

**Status:** in progress. The firmware task is completed. The exit checks are **not started**. Airframe all-up weight is 90 g. All four motors can spin; remaining issue is PID overshoot. Mixer code review matches the pin map; the props-off tilt check is still open.

**Goal:** Tethered hover with **serial setpoints** — first real flight on Rust, still no WiFi.

### Attitude firmware

**Status:** completed (2026-11-19). This is not a stub. Landing it does not close the phase.

| Component            | Where |
| -------------------- | ----- |
| Mahony fusion        | `[estimation/fusion.rs](Firmware/esp-drone-rs/src/estimation/fusion.rs)` — roll/pitch on MPU axes; gyro Z negated so positive yaw is nose right |
| Angle/rate PID       | `[flight/pid.rs](Firmware/esp-drone-rs/src/flight/pid.rs)`, `[flight/attitude.rs](Firmware/esp-drone-rs/src/flight/attitude.rs)` |
| X-quad mixer         | `[flight/mixer.rs](Firmware/esp-drone-rs/src/flight/mixer.rs)` |
| 250 Hz stabilizer    | `[flight/stabilizer.rs](Firmware/esp-drone-rs/src/flight/stabilizer.rs)` — 250 Hz (not 1 kHz), pinned to Core 1 with the IMU task |
| Serial `att`         | `[comm/serial](Firmware/esp-drone-rs/src/comm/serial.rs)` |

C reference, for the port: `[sensfusion6.c](Firmware/esp-drone/components/core/crazyflie/modules/src/sensfusion6.c)`, `[controller_pid.c](Firmware/esp-drone/components/core/crazyflie/modules/src/controller_pid.c)`, `[pid.c](Firmware/esp-drone/components/core/crazyflie/modules/src/pid.c)`, `[power_distribution_stock.c](Firmware/esp-drone/components/core/crazyflie/modules/src/power_distribution_stock.c)`, `[stabilizer.c](Firmware/esp-drone/components/core/crazyflie/modules/src/stabilizer.c)`.

### IMU data-ready interrupt

**Status:** completed (2026-12-19). Firmware waits on MPU INT. Hardware still needs the INT wire: SuperMini **IO6**, Elegoo **D35**. Stabilizer stays 250 Hz.

The sample task used to poll I2C every 4 ms. The MPU now raises data-ready at 250 Hz (`SMPLRT_DIV` = 3). The sample task waits on that rising edge, then burst-reads. A missing edge holds the last attitude the same way a bad I2C read does.

### Attitude thrust cut on IMU recover

**Status:** in progress. Firmware change is in the tree. Hardware retest is still open: a new SuperMini (USB serial `D4:05:92:40:E1:A4`, Windows COM6) was attached on 2026-12-19, then USB dropped during usbipd attach before the firmware could be flashed.

`att on` then `att thrust 50` spun the motors briefly, then cut them, and the dashboard stream showed an error. The sample task used to re-init the MPU after 8 bad reads; that init sleeps about 300 ms, and attitude mode disarms when the last sample is older than 100 ms. Short faults now only clear the I2C FIFOs. Task stacks for the IMU and stabilizer are 16 KiB.

### Props-off mixer sign check

**Status:** not started. No flight. Do this beside the D34 divider wiring below.

`arm`, then `att on`, then `att thrust 15`. Tilt the board and watch the low side speed up. Props stay off. Same check as `[docs/hardware/serial-commands.md](docs/hardware/serial-commands.md)`.

2026-12-19 pack-powered LiteWing: rest pitch was about +8°. At `att thrust 15` and below, serial showed `M1=0 M4=0` and rear `M2`/`M3` near 30%. That is the level-hold loop lowering a nose-up craft, and a held board winds the rate I-term so the rear pair stays high even at 2% stick. Hold the craft level for this check so all four duties stay non-zero, then tilt.

Same-day mixer review: equations and SuperMini pin order match that log. User later confirmed all motors spin. This tilt check is still the next props-off step before any gain change.

### Four-prop check at low thrust

**Status:** completed (2026-12-19). User confirmed all four motors can spin. Earlier two- and three-prop logs were the mixer clamping a nose-up hold, not a dead channel.

Hold the craft level so measured pitch is near 0. Arm, raise thrust above about 25%, and confirm M1–M4 all spin. The 2026-12-19 log commanded all four at 24% (`M1=13 M2=37 M3=35 M4=11`) and 42% (`M1=27 M2=55 M3=58 M4=28`). If those duties appear on serial and a front prop still does not move, check that motor, MOSFET, and wiring.

Retry the same day: user raised stick above 25% and saw 3 props spin. Serial at 29–37% was `M1=16–31 M2=62–74 M3=46–49 M4=0` with pitch still about +4.7°. At 43–44% M4 was only 1–2%. A brief 52% pulse commanded `M4=40`. Later the same day the user reported that all motors spin; the remaining complaint is instability and possible overshoot.

### USB failsafe

**Status:** completed (2026-12-19). SuperMini USB Serial/JTAG host drop disarms and cuts motors. The guard latches after about 500 ms of host frames, then cuts after about 250 ms without them. Replug stays disarmed. Wokwi without SOF stays idle so simulator `arm` still works. Elegoo CP2102 UART cannot see USB host frames. Bench unplug retest is still open.

### Mixer review (code + log)

**Status:** completed as a firmware review (2026-12-19). The props-off tilt check is still open.

`mix_x` in `flight/mixer.rs`:

```text
M1 FR IO5 = thrust - roll + pitch - yaw
M2 BR IO8 = thrust - roll - pitch + yaw
M3 BL IO9 = thrust + roll - pitch - yaw
M4 FL IO4 = thrust + roll + pitch + yaw
```

Positive roll drops the right side. Positive pitch raises the nose. Positive yaw (nose right) speeds M2/M4. Latest thrust logs raise the low side: nose-down `meas pitch -4.8°` commanded front `M1/M4`; nose-up `+6.3°` later drove rear `M2/M3`; left-down roll raised left motors. Mix outputs slam to **0** at 2–10% thrust; they did not slam to 100 (peak duty 90). Mix mapping is not the instability source.

### Tethered hover and tune

**Status:** not started. Airframe all-up weight is 90 g. Hover and tune have not started.

2026-12-19 user report: all motors spin, craft is unstable and looks like it may overshoot. Latest holds at 6–10% thrust show pitch crossing through level (`-4.8°` → `+6.3°` → `-3.5°`) and a later 6–9% hold with pitch about `-4.9°..+3.7°`, motors repeatedly at 0. Held-craft logs also wind the I-term (rear duties stay high at 2% stick). At that time boot gains were Crazyflie ESP32 defaults: angle roll/pitch `5.9 2.9 0`, yaw `6 1 0.35`, rate roll/pitch `250 500 2.5`, yaw-rate `120 16.7 0`.

2026-12-19 gain estimate (recommendation only, firmware unchanged): 90 g needs about 22.5 g per motor. Typical 8520 + 75 mm is ~35–55 g max, so hover is likely **55–75%** `att thrust`. Crazyflie 2.x is ~29 g with similar ~92 mm span; this craft is ~3× mass with slower 75 mm props and a 250 Hz loop (C reference is 500 Hz). Conservative first-tether `pid` set, applied at runtime after the mixer check: roll/pitch `5.0 2.0 0`, yaw `6 1 0.35`, roll-rate/pitch-rate `180 300 2.0`, yaw-rate `100 16.7 0`. If the tethered hover is sluggish and not oscillating, raise rate toward `220 400 2.5`. Bench-held overshoot at 2–13% cannot finalize gains.

2026-12-19 firmware rate defaults: roll-rate and pitch-rate boot at **P=1000, I=350, D=10**. Angle roll/pitch stay `5.9 2.9 0`, yaw `6 1 0.35`, yaw-rate `120 16.7 0`. Integrator limits are unchanged. This is not a hover result. Flash the new image. If the board already saved a PID set in NVS, boot still uses that set until `pid factory` then `pid save`, or a chip erase.

Safe tune path, props stay off until the tethered hover:

1. Props-off mixer sign check: `arm`, `att on`, `att thrust 15`, hold level, tilt, low side speeds up.
2. On the tether, boot rate is `1000 350 10` on roll-rate and pitch-rate. If it oscillates, lower **rate** roll/pitch. Revert with `pid defaults`. Persist a keeper with `pid save`.
3. Then angle P, still conservative.
4. Tethered hover only. USB unplug must cut the motors. No untethered flight. Measure hover `att thrust` on that tether.

Hold roughly level in angle mode, manual thrust for altitude, disarm still instant, then rate-then-angle tune. USB unplug must cut the motors.

**Exit criteria:** the mixer sign check, then tethered hover. Firmware in the tree is not enough.

**Also next, no flight:** wire the D34 divider and confirm `bat` — **not started**, written up under Phase 5 P1 so the circuit stays with the battery work.

**Explicitly out of scope:** Kalman, position hold, CRTP, param/log system, deck drivers, Xtensa DSP lib (use Rust `libm` instead)

**Effort:** ~1–2 weeks

---

## Phase 4 — WiFi + CRTP (product control path)

**Status:** completed (2026-12-19) in firmware and dashboard (`--link wifi`). Hardware/phone flight verification remains open. Pack-powered LiteWing retest on 2026-12-19 applied thrust without brownout. USB-only tests had browned out.

### Pack-powered thrust retest

**Status:** completed (2026-12-19). USB-only LiteWing tests chirped, then browned out. With the pack connected, the same board chirped, armed, applied thrust, and stayed up until the 500 ms radio watchdog. The later two-prop report is a separate mixer/attitude observation, tracked under Phase 3.

**Goal:** Existing ESP-Drone mobile app works again.

**Scope:**

- WiFi AP: `ESP-DRONE` / `12345678`, UDP port **2390** (from `[wifi_esp32.c](Firmware/esp-drone/components/drivers/general/wifi/wifi_esp32.c)`) — landed as `ESP-DRONE_<MAC>` / `12345678`, IP `192.168.43.42`, UDP 2390 in / 2399 out
- CRTP framing + RPYT commander (`[crtp.c](Firmware/esp-drone/components/core/crazyflie/modules/src/crtp.c)`, `[crtp_commander_rpyt.c](Firmware/esp-drone/components/core/crazyflie/modules/src/crtp_commander_rpyt.c)`) — plus Port 15 link, Port 13 protocol v4, Port 4 empty mem TOC, Port 2 param TOC V2 (PID + flightmode + pid_store save/restore/factory), Port 5 log TOC V2 + dynamic blocks, Port 7 Generic Commander Stop explicit disarm
- WiFi on core 0, setpoints into the stabilizer. Stabilizer and IMU are now pinned to Core 1 (`FLIGHT_CORE`); WiFi/CRTP, serial, USB failsafe, and battery are pinned to Core 0 (`RADIO_CORE`). Radio arm chirp runs on a side thread so the CRTP task is not blocked for ~1 s.
- Link-loss timeout disarms — 500 ms commander watchdog + immediate WiFi station disconnect / UDP peer loss disarm (`DisarmReason::LinkLost`), `RadioHold` coordinates with USB failsafe
- Dashboard `--link wifi` (`tools/imu-dashboard`) shares the same UI for live telemetry, PID tuning over CRTP param, commander control, and a prominent explicit Disarm button

**Exit criteria:** Phone app controls flight; link loss disarms within timeout. (Firmware + dashboard code and unit/build checks are complete; live phone/hardware flight test still needed.)

**Effort:** ~1–2 weeks

---

## Phase 5+ — Priority backlog

Phase 4 firmware and dashboard `--link wifi` landed on 2026-12-19. Hardware/phone flight verification is still open. The rest of this table is **not started**.

| Priority | Feature | Status | C reference / where | Value |
| -------- | ------- | ------ | ------------------- | ----- |
| P1a | 1S voltage sense + low-pack cut | **completed** (2026-11-19) | `[drivers/power/](Firmware/esp-drone-rs/src/drivers/power/)` | Arming guard for a real pack |
| P1b | Wire the D34 divider and check `bat` on the bench | **not started** | `[poc-left-header-wiring.md](docs/hardware/poc-left-header-wiring.md)`, `[serial-commands.md](docs/hardware/serial-commands.md)` | Next hardware step that does not need a flight |
| P1c | Auto-land beyond the existing cut | **not started** | `[pm_esplane.c](Firmware/esp-drone/components/core/crazyflie/hal/src/pm_esplane.c)` | Descent, not only a cut |
| P2 | Status LEDs + boot sequences | **not started** | `[led_esp32.c](Firmware/esp-drone/components/drivers/general/led/led_esp32.c)`, `[ledseq.c](Firmware/esp-drone/components/core/crazyflie/hal/src/ledseq.c)` | User feedback |
| P3 | Buzzer / sound cues | **not started** | `[buzzer.c](Firmware/esp-drone/components/core/crazyflie/hal/src/buzzer.c)` | Arming feedback |
| P4 | Magnetometer + baro (HMC5883L, MS5611) | **not started** | deck I2C drivers | Better heading / altitude |
| P5 | Kalman estimator | **not started** | `[estimator_kalman.c](Firmware/esp-drone/components/core/crazyflie/modules/src/estimator_kalman.c)` | Smoother state est. |
| P6 | Position hold (PMW3901 flow deck) | **not started** | `[pmw3901/](Firmware/esp-drone/components/drivers/spi_devices/pmw3901/)` | Indoor hover hold |
| P7 | Runtime param/log tuning | **not started** | `[param.c](Firmware/esp-drone/components/core/crazyflie/modules/src/param.c)`, `[log.c](Firmware/esp-drone/components/core/crazyflie/modules/src/log.c)` | Dev tooling — replace with simpler NVS + structured logs |
| P8 | ESP-NOW radio control | **not started** | not in C tree | Alternative to WiFi app |
| P9 | ESP-FLY S3 pin profile | **not started** | `TARGET_ESP32_S2_DRONE_V1_2` in Kconfig | If targeting XIAO S3 hardware later |
| — | ESPLANE_V1 board profile | **not started** | `[esplane_v1.rs](Firmware/esp-drone-rs/src/board/esplane_v1.rs)` constants only; the feature does not build | Production PCB pins |

### P1a — Battery sensing firmware

**Status:** completed (2026-11-19).

- Pin: **D34 / GPIO34**, ADC1, input-only, POC left header.
- Scale: 1S only, divider ×2. The pin is meant to see half the cell (about 2.1 V at 4.2 V).
- Guard stays off until the reading is stable inside the 1S window, so an unwired bench still arms.
- Below **3.20 V**: warn. Below **3.00 V**: refuse `arm`; if already armed, cut after **5 s**. Unplug, or a reading outside **2.50–5.20 V**: cut in about **0.5 s**. Arming allowed again at **3.30 V**.
- Serial: `bat` on demand; 1 Hz `bat 3.92V ok` only after `bat on` (dashboard enables it). Docs: `[poc-left-header-wiring.md](docs/hardware/poc-left-header-wiring.md)`, `[serial-commands.md](docs/hardware/serial-commands.md)`.

### P1b — Divider wiring and bench `bat` check

**Status:** not started. This is the hardware step to do without a flight, next to the props-off mixer check in Phase 3.

Circuit, not yet built: **10 kΩ** from LiPo+ to D34, **10 kΩ** from D34 to GND, **100 nF** from D34 to GND. Do not tie the cell straight to D34. Then confirm `bat` on the bench.

### Dashboard battery

**Status:** completed (2026-11-19).

Show pack voltage on the IMU dashboard (`[tools/imu-dashboard](tools/imu-dashboard)`) and on the 3D airframe view there. Firmware keeps the 1 Hz `bat 3.92V ok` line off until `bat on`; the dashboard sends that on connect. `bat` still answers on demand.

### Dashboard session export

**Status:** completed (2026-12-19).

The IMU dashboard records the full host session from startup: IMU samples, battery, motor/bench state, dashboard commands, and every serial/WiFi line. Files land in `tools/imu-dashboard/logs/session-YYYYMMDD-HHMMSS.jsonl`. The Logs panel exports CSV (time series with last-known motors, thrust/setpoints, battery, and PID) or JSONL (full event record). The on-screen serial pane still keeps only the last 200 non-telemetry lines.

### PID save default

**Status:** completed (2026-12-19). Firmware and dashboard code are in the tree. Flash the new image, apply a set, save default, reboot, and confirm `pid` still shows the saved gains.

Dashboard **apply** still writes live gains only. **save default** (`pid save`) stores the currently applied set in NVS and that set becomes the boot default. **defaults** restores the saved boot set. `pid factory` puts the firmware factory numbers back in RAM without writing flash. Roll-rate and pitch-rate factory gains are `1000 350 10`.

---

### ESP32-S3 Type-C SuperMini

**Status:** completed (2026-12-19).

The firmware default image is the ESP32-S3 SuperMini (`xtensa-esp32s3-espidf`, `MCU=esp32s3`, feature `board-esp32s3-supermini`). ESP32-S3 is Xtensa LX7. Console is USB Serial/JTAG on the Type-C port. Wokwi still has no S3 SuperMini part; the sim keeps ESP32-S3-DevKitC-1 on the same pins, with a draft board SVG in `Firmware/esp-drone-rs/boards/esp32s3-supermini/`. README and `docs/hardware/` match this default.

Pin map (`docs/hardware/esp32s3-supermini.md`): motors IO5 (M1), IO8 (M2), IO9 (M3), IO4 (M4), IMU SDA IO11 / SCL IO12 / INT IO6, battery IO10 (ADC1, same 10 kΩ / 10 kΩ divider), status LED IO13. GPIO 3 is unused.

The Elegoo profile stays in the tree and builds only with the ESP32 target. This is a different board from `p5-esp-fly-s3`. The props-off mixer check stays open. Physical boot on the SuperMini board is still open.

On 2026-12-19 the board booted the Rust firmware over USB-C: MPU-6050 init OK, gyro calibrated, serial REPL answered `imu` with roll/pitch/yaw.

**Exit:** the SuperMini boots the Rust firmware and the serial REPL answers. The pin map and docs are already written down.

---

## What we are NOT doing early

- Full ~405-file C port
- Xtensa DSP library port (~14k LOC) — use Rust math instead
- WiFi before Phase 4
- Kalman / position hold before the MVP has hovered
- Treating the frame page as a printed frame. Props are 75 mm; the 90 mm page is not a printable fit for them.

---

## ESP32-WROOM-32 notes

- 4 MB flash typical; disable PSRAM in sdkconfig
- Battery sense is already on **ADC1** (GPIO34). Keep using ADC1 when WiFi is on (Phase 4+); ADC2 and WiFi do not share.
- Avoid strapping pins 0, 2, 12, 15 for outputs that boot incorrectly
- Dual-core: `CONFIG_FREERTOS_UNICORE=n`

---

## Risks

| Risk                     | Mitigation                                                     |
| ------------------------ | -------------------------------------------------------------- |
| Toolchain pain on WSL2   | Phase 0 is a hard gate; use `espup` + project in WSL home dir  |
| POC wiring ≠ drone PCB   | `board` trait; SuperMini default, Elegoo alternate; ESPLANE_V1 not started |
| Scope creep              | Each phase has exit criteria; no WiFi until Phase 4            |
| GPL on ported algorithms | Mark ported modules; retain LICENSE when copying control logic |
| Unwired pack sense       | Guard stays idle so the bench still arms; do not read a floating pin as an empty pack cut (IO10 / D34) |

---

## First PR after plan approval (Phase 0 + Phase 1a only)

**Status:** completed (2026-11-19). That first slice landed, and later phases have moved past it. Kept here so the original cut stays visible.

Keep the first PR **small**:

1. Add `Firmware/esp-drone-rs/` — template scaffold, `esp32` target
2. Boot banner + LED blink (Phase 0)
3. MPU6050 I2C read + serial stream (Phase 1a)

Motor PWM and everything else lands in follow-up PRs once IMU POC is confirmed on hardware.

**Total estimate:** Phase 0–1 ~2–4 days with devkit in hand; Phase 2–3 ~2–3 weeks; Phase 4+ ~2–4 weeks depending on backlog priorities.
