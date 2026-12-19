# Serial commands (UART REPL)

Interactive motor and IMU control over USB serial (**115200 baud**). The firmware prints a `>` prompt in **command mode**; type a line and press **Enter**.

**Runtime help:** type `help` at the `>` prompt (matches [`commands.rs`](../../Firmware/esp-drone-rs/src/comm/serial/commands.rs)).

Used by:

- `./scripts/flash.sh` (hardware monitor)
- Wokwi serial monitor — see [wokwi-simulation.md](./wokwi-simulation.md)

## Boot behaviour

After reset the firmware boots **disarmed** — motors stay off until `arm`. On the SuperMini, once USB has been seen for about half a second, unplugging the cable cuts the motors. Boot sequence:

1. Pin map log
2. Status LED — one short blink (**IO13** on SuperMini; **D27** on Elegoo)
3. Motor PWM + IMU init (motors **off**)
4. Serial REPL starts (`Serial command task ready — disarmed; type 'help'`)
5. Status LED — two quick blinks, then 500 ms heartbeat

The IMU samples at **250 Hz** in the background (Mahony roll/pitch/yaw), paced by the MPU-6050 data-ready interrupt (**IO6** on SuperMini, **D35** on Elegoo). Positive yaw is nose right: gyro Z is negated from the MPU-6050 chip sign so the stream, fusion, and stabilizer share that convention. Lines **do not print** until `imu on`. Gyro bias is averaged at boot — leave the board still for about a second after reset. Yaw has no magnetometer and will drift. `imu cal` repeats the bias average and re-aligns roll/pitch to gravity. Bad I2C / all-zero samples, or a missing INT edge, are rejected: fusion and the last good attitude are held until the sensor recovers. A short glitch only clears the I2C FIFOs; a full MPU re-init waits until the fault has lasted long enough that attitude mode has already cut the motors.

## Arming gate (Phase 2)

| State | Motor commands | `joy on` | `att on` |
|-------|----------------|----------|---------|
| **Disarmed** (default) | Blocked — `ERR disarmed — type 'arm' first` | Blocked | Blocked |
| **Armed** | PWM applied | Allowed | Allowed |
| **Attitude mode** | Blocked — stabilizer owns PWM | Blocked | Already on |

- **`arm`** — runs a short **M1 → M4 chirp** (~30% PWM, 150 ms per motor), then enables output
- **`disarm`** / **`stop`** — instant all-off and return to disarmed
- Joystick **Q** — quit joystick and **disarm**
- SuperMini USB unplug — after the host has been seen, motors cut in about **250 ms** and the board stays disarmed. `arm` is refused while the cable is out (`ERR USB disconnected`)

## Command mode

| Command | Action |
|---------|--------|
| `help` or `?` | List commands |
| `arm` | Arm motors (chirp + enable output) |
| `disarm` | Disarm — all motors off |
| `motor <0-100>` | Set **M1** duty percent (**armed only**) |
| `motor <1-4> <0-100>` | Set one motor duty percent (**armed only**) |
| `motor all <0-100>` | Set **all four** motors to the same duty (**armed only**) |
| `motor pulse <0-100> <ms>` | All motors at duty for **1–30000 ms**, then stop (**armed only**) |
| `stop` | Same as `disarm` |
| `joy on` | Enter **joystick mode** (**armed only**) |
| `joy off` | Disarm |
| `imu` | Attitude and stream status |
| `imu on` | Stream IMU at **10 Hz** (default) |
| `imu on <hz>` | Stream IMU at **1–100 Hz** |
| `imu off` | Stop IMU stream |
| `imu cal` | Re-zero gyro bias — keep the board still (~1 s) |
| `bat` | Battery voltage (IO10 SuperMini / D34 Elegoo) |
| `bat on` | 1 Hz `bat 3.92V ok` telemetry (off by default; dashboard sends this) |
| `bat off` | Stop 1 Hz battery telemetry |
| `att` | Attitude-mode setpoints, measured attitude, and last duties |
| `att on` | Angle mode (**armed**). Holds level and the current yaw, thrust **0** |
| `att off` | Leave angle mode — motors stop, **stay armed** |
| `att level` | Roll/pitch setpoints 0, recapture yaw |
| `att thrust <0-100>` | Collective thrust percent |
| `att roll <deg>` | Roll setpoint, **-30..+30** (right side down is +) |
| `att pitch <deg>` | Pitch setpoint, **-30..+30** (nose up is +) |
| `att yaw <deg>` | Yaw setpoint in degrees |
| `pid` | Angle and rate PID gains (kp ki kd) |
| `pid defaults` | Restore the saved boot defaults (firmware factory gains until the first `pid save`) |
| `pid save` | Overwrite the boot defaults with the currently applied gains |
| `pid factory` | Restore firmware factory gains in RAM only — `pid save` after that to keep them |
| `pid <loop> <kp> <ki> <kd>` | Set one loop: `roll`, `pitch`, `yaw`, `roll-rate`, `pitch-rate`, `yaw-rate` |

IMU lines use plain `println!` (no log prefix) while streaming so the monitor stays readable.

## Battery (`bat`)

1S pack voltage through a 10 kΩ / 10 kΩ divider (pack volts = pin volts × 2) and 100 nF to GND. Default SuperMini pin: **IO10 / GPIO10** — [esp32s3-supermini.md](./esp32s3-supermini.md). Elegoo alternate: **D34 / GPIO34** — [poc-left-header-wiring.md](./poc-left-header-wiring.md).

The guard stays off until the reading is stable inside the 1S window for about a second. An open pin does not disarm the bench, and `arm` still works. The latch window allows up to about **1.0 V** peak-to-peak (Wokwi ADC wander); a floating pin near **0 V** still counts as no pack.

`bat` answers on demand. The 1 Hz `bat 3.92V ok` line is **off by default** — same idea as `imu on` / `imu off`. Use `bat on` for the IMU dashboard (the dashboard sends that on connect); `bat off` stops it. Telemetry lines use that exact form: volts with two digits and no space before `V`, then `ok`, `low`, `critical`, or `unwired`.

| Reading | What happens |
|---------|----------------|
| No stable pack | `OK battery 0.02 V — no pack (IO10)` on SuperMini (header name follows the board). Motors are not touched |
| Pack detected | `battery 3.92 V — pack detected`, then `bat` prints `OK battery 3.92 V` |
| Below **3.20 V** | `battery low — 3.15 V`. Motors keep running |
| Below **3.00 V** | `arm` is refused. If already armed, motors cut after **5 s**: `OK disarmed — battery 2.95 V` |
| Pack unplugged, or the reading leaves 2.50–5.20 V | Cut after about **0.5 s**: `OK disarmed — battery unplugged` |
| Recovers to **3.30 V** | Arming is allowed again |

`imu cal` and attitude mode are unchanged. A battery cut also leaves attitude mode, same as `disarm`.

## USB failsafe (tethered hover)

Tethered hover is serial over the SuperMini USB-C port. The firmware watches USB Serial/JTAG start-of-frame packets from the host. After those packets have been present for about **500 ms**, a drop that lasts about **250 ms** disarms and stops every motor. Attitude mode is left as well. After a replug the board stays disarmed; type `arm` again.

The cut follows the USB cable. The host keeps sending frames while the cable is plugged in, including when the serial monitor is closed. Unplug the cable to trip the cut.

Once a **WiFi/CRTP radio commander session is live**, unplugging USB does **not** cut the motors — the radio watchdog owns link-loss failsafe instead. While the USB cable is out and radio is idle, serial `arm` is still refused (`ERR USB disconnected`).

Wokwi may never emit those USB frames. The guard then stays idle, so simulator `arm` still works. The Elegoo image uses a CP2102 UART, which has no USB host-frame detect, so that board has no USB-unplug cut.

## WiFi / CRTP remote and radio watchdog

The firmware starts a WiFi SoftAP on Core 0 (`ESP-DRONE_<MAC>`, password `12345678`, AP IP `192.168.43.42`, UDP port `2390` in / replies to peer port `2399`). If WiFi fails to initialize (for example in a simulator), the firmware logs a warning and keeps the serial REPL running.

- **Thrust lock & arming:** Radio thrust starts locked until a zero-thrust RPYT packet (`port 3, ch 0`) arrives. The first non-zero thrust after unlock checks the battery guard, arms the motors (M1→M4 chirp on a side thread so CRTP keeps running), and enables attitude mode. Roll and pitch are clamped to **±30°**; yaw rate integrates into the held yaw setpoint. Thrust `0` stops the motors and leaves the craft armed and ready. After attitude enable the stabilizer waits up to 300 ms for a fresh IMU sample before cutting.
- **Radio link-loss watchdog (failsafe):** While radio-armed, if no commander packet arrives for **500 ms**, or if the WiFi station disconnects from the AP (`ApStaDisconnected`, 0 clients left), or if the UDP peer is gone, the firmware immediately disarms (`DisarmReason::LinkLost`), disables attitude mode, cuts all motors, re-locks thrust, and logs `OK disarmed — radio link lost (500 ms watchdog)` (or `WiFi client disconnected`).
- **Explicit disarm:**
  - **Dashboard (`--link wifi`):** Click the **Disarm** (or **Stop**) button — stops RPYT streaming and sends the standard CRTP Generic Commander Stop packet (`port 7, ch 0, [0x00]`), which immediately disarms, cuts motors, and re-locks thrust. `metaNotifySetpointsStop(0)` (`port 7, ch 1, [0x00, 0, 0, 0, 0]`) also disarms immediately.
  - **Serial REPL:** `disarm` or `stop` always works and re-locks radio thrust so the next non-zero radio packet cannot bypass the disarm.
  - **Stock ESP-Drone phone app:** The stock app UI has no dedicated disarm button — lowering throttle to 0 stops the motors and leaves the craft ready; disconnecting from WiFi or closing the app trips the **500 ms watchdog** disarm automatically.
- **Telemetry & PID params:** Exposes CRTP protocol v4 (Port 13), link echo/source (Port 15), empty mem TOC (Port 4), Param TOC V2 (Port 2: `pid_attitude.*`, `pid_rate.*`, `flightmode.stabModeRoll/Pitch/Yaw`, `pid_store.save/restore/factory`), and Log TOC V2 (Port 5: `stabilizer.roll/pitch/yaw/thrust`, `acc.x/y/z`, `gyro.x/y/z`, `imu.temp`, `pm.vbat`, `pm.state`, `motor.m1..m4`, `sys.armed`).

## Attitude mode (`att on`)

Closed-loop angle mode. The 250 Hz stabilizer reads Mahony attitude (same axes as the IMU stream; positive yaw is nose right) and mixes corrections onto the POC X layout: **M1** front-right, **M2** back-right, **M3** back-left, **M4** front-left.

- **`att on`** requires **armed**. It zeros thrust, sets roll and pitch to 0, and holds the yaw at the moment you enabled it.
- Motors stay at 0 until **`att thrust`**. Thrust is collective percent; roll, pitch, and yaw are added around it.
- **`att off`** stops the motors and leaves the board armed. **`disarm`** / **`stop`** leave attitude mode as well.
- While attitude mode is on, `motor` and `joy on` are rejected — the stabilizer owns the PWM.
- If the IMU sample is missing or older than about **100 ms**, the firmware disarms and prints `OK disarmed — IMU sample lost, attitude mode off`. `imu cal` pauses sampling for about a second, so it also trips that disarm. A brief I2C glitch clears the bus and keeps attitude mode running if a fresh sample arrives inside that window.
- About 10 times a second, while attitude mode is on:

```text
att thr 20% sp=+0.0/+0.0/+12.3 meas=+1.2/-0.4/+12.1 | M1=22 M2=22 M3=18 M4=18
```

`sp` is the setpoint (roll/pitch/yaw) and `meas` is the fused attitude. The low side spins up: a right-side-down tilt (`meas` roll positive, setpoint 0) raises **M1/M2**, and a nose-up tilt raises **M2/M3**.

**Bench check, props off:** `arm`, then `att on`, then `att thrust 15`. Tilt the board and watch the low side come up. `att off` or `disarm` before putting it down and walking away. Yaw has no magnetometer and will drift. Positive yaw is nose right. Roll and pitch still follow the MPU-6050 chip axes.

## PID gains (`pid`)

The attitude cascade is an angle loop into a rate loop, for roll, pitch, and yaw. Boot gains are the last `pid save` set, or the firmware factory numbers if nothing has been saved: angle roll/pitch `5.9 2.9 0`, yaw `6 1 0.35`, roll-rate/pitch-rate `1000 350 10`, yaw-rate `120 16.7 0`. `pid <loop> …` and the dashboard **apply** button change the live gains only. `pid save` (dashboard **save default**) writes the applied set to NVS so the next boot uses it. Gains can be changed while disarmed or while attitude mode is running. The stabilizer copies them on its next tick. Changing a loop clears that loop's integrator so a new Ki does not dump the old accumulated error. Integrator limits stay at the firmware defaults. Each gain must be **0–5000**.

```text
> pid
OK pid roll 5.9 2.9 0
OK pid pitch 5.9 2.9 0
OK pid yaw 6 1 0.35
OK pid roll-rate 1000 350 10
OK pid pitch-rate 1000 350 10
OK pid yaw-rate 120 16.7 0
> pid roll 6 2.9 0
OK pid roll 6 2.9 0
> pid save
OK pid roll 6 2.9 0
…
OK pid saved
> pid defaults
```

`pid defaults` restores the saved boot set and prints the six lines again. `pid factory` puts the firmware factory numbers back in RAM without touching flash. The IMU dashboard has **apply** (runtime only), **save default**, and **defaults**. A normal firmware flash keeps NVS; a chip erase returns boot gains to the firmware factory set.

**Echo:** command mode echoes typed characters over serial (helps Wokwi). Joystick mode does not. If letters appear **twice** on a USB serial monitor, disable local echo in that app.

### Examples

```text
> motor 2 30
ERR disarmed — type 'arm' first
> arm
OK armed — motor output enabled
> motor 2 30
OK M2 duty 30%
> motor all 20
OK all motors duty 20%
> joy on
OK joystick mode — E/C throttle, WASD tilt, Space stop, Q disarm
> disarm
OK disarmed — all motors off
```

## Joystick mode (`joy on`)

Requires **armed** state. Command mode is **suspended** — keys are not typed into the `>` line.

| Key | Action |
|-----|--------|
| **E** / **C** | Throttle up / down (**±5%** per keypress) |
| **W** / **S** | Pitch forward / back |
| **A** / **D** | Roll left / right |
| **Space** | Reset stick axes, motors off (**stay armed**) |
| **Q** | Quit joystick and **disarm** |
| **?** | Show joystick help |

Each change applies an **X-quad mix** (M1 front-right, M2 back-right, M3 back-left, M4 front-left) and prints per-motor duties, e.g.:

```text
thr 30% pitch +10 roll -5 | M1=35 M2=35 M3=25 M4=15
```

**Safety:** hold the frame down on hardware; use low throttle with props attached.

## Optional sequential bench tests

[`drivers/motors/bench.rs`](../../Firmware/esp-drone-rs/src/drivers/motors/bench.rs) provides longer `run_bench_test` sequences (LED or spin) for wiring checks — not run on boot. The **`arm` chirp** reuses the same per-motor stepping at shorter timing. See [motor-led-flash-test.md](./motor-led-flash-test.md).

## Implementation

| File | Role |
|------|------|
| [`safety/motor_gate.rs`](../../Firmware/esp-drone-rs/src/safety/motor_gate.rs) | Arming gate — all PWM paths |
| [`safety/arming.rs`](../../Firmware/esp-drone-rs/src/safety/arming.rs) | Armed / disarmed state and `DisarmReason` |
| [`safety/cores.rs`](../../Firmware/esp-drone-rs/src/safety/cores.rs) | Dual-core affinity (`RADIO_CORE` Core 0, `FLIGHT_CORE` Core 1) |
| [`safety/usb_link.rs`](../../Firmware/esp-drone-rs/src/safety/usb_link.rs) | SuperMini USB host drop (`RadioHold` yields to active radio) |
| [`comm/serial.rs`](../../Firmware/esp-drone-rs/src/comm/serial.rs) | Input loop, command vs joystick modes (Core 0) |
| [`comm/serial/commands.rs`](../../Firmware/esp-drone-rs/src/comm/serial/commands.rs) | Text command parser |
| [`comm/serial/joystick.rs`](../../Firmware/esp-drone-rs/src/comm/serial/joystick.rs) | E/C + WASD stick and X-quad mixer |
| [`comm/crtp.rs`](../../Firmware/esp-drone-rs/src/comm/crtp.rs) | CRTP framing, RPYT/stop decode, param/log TOCs, watchdog state machine |
| [`comm/wifi.rs`](../../Firmware/esp-drone-rs/src/comm/wifi.rs) | WiFi SoftAP (`ESP-DRONE_<MAC>`, `192.168.43.42`) + UDP 2390/2399 |
| [`comm/radio.rs`](../../Firmware/esp-drone-rs/src/comm/radio.rs) | Core 0 CRTP task — commander, 500 ms watchdog, telemetry logs |
