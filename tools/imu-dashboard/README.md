# IMU live dashboard

Graphs attitude, accel, and gyro from the ESP32 IMU stream in a browser — over **USB serial** (default) or **WiFi/CRTP UDP** (`--link wifi`).

For serial mode, free the serial port first (stop `cargo`, `espflash`, or any other monitor holding `/dev/ttyACM0` or `/dev/ttyUSB0`). For WiFi mode, connect your laptop to the drone SoftAP (`ESP-DRONE_<MAC>`, password `12345678`).

## Run

Serial (default):

```bash
cd tools/imu-dashboard
npm install
npm start
```

WiFi/CRTP (`192.168.43.42:2390`, local UDP `2399`):

```bash
npm start -- --link wifi --host 0.0.0.0
```

Open [http://127.0.0.1:8765](http://127.0.0.1:8765) (or your LAN IP if using `--host 0.0.0.0`).

- **Serial mode:** builds `public/app.js`, opens the serial port, sends `imu on`, `bat on`, and `pid`, and exposes full bench REPL controls (`arm`, `disarm`, per-motor duty/pulse, `joy on`, attitude setpoints, PID gains). **apply** changes the live gains only. **save default** writes the applied set to the board so the next boot uses it.
- **WiFi mode (`--link wifi`):** connects over CRTP UDP, fetches Param TOC V2 (reads/writes `pid_attitude.*` and `pid_rate.*`; `pid_store.save` persists the applied set), subscribes to Log TOC V2 blocks at `--hz` (default 25 Hz / 40 ms) for attitude, accel, gyro, temp, battery, motors, and arming state. Click **arm** (or **att on**) to unlock the 20 Hz RPYT commander stream, set **Attitude** thrust/roll/pitch, and click the red **disarm** (or **stop**) button at any time to send CRTP Generic Commander Stop (`port 7, ch 0, [0]`) and immediately disarm/cut motors.
- **Session logs:** from startup the server records IMU samples, battery, motor/bench state, dashboard commands, and every serial/WiFi line to `logs/session-YYYYMMDD-HHMMSS.jsonl`. The **Logs** panel exports that run as CSV (time series for tuning) or JSONL (full event record). **clear** starts a new file. The on-screen serial pane still shows only the last 200 non-telemetry lines.

## Options

Pass flags after `--`:

```bash
npm start -- --port /dev/ttyACM0 --hz 50 --no-reset
npm start -- --link wifi --drone-ip 192.168.43.42 --hz 25 --host 0.0.0.0
```

| Flag | Default | Meaning |
|------|---------|---------|
| `--link MODE` | `serial` | Transport: `serial` or `wifi` |
| `--port PATH` | first of `/dev/ttyACM0`, `/dev/ttyUSB0` that exists | Serial device (serial mode) |
| `--baud N` | `115200` | Baud rate (serial mode) |
| `--drone-ip ADDR` | `192.168.43.42` | Drone AP IP (WiFi mode) |
| `--drone-port N` | `2390` | Drone CRTP UDP port (WiFi mode) |
| `--local-port N` | `2399` | Local UDP bind port (WiFi mode) |
| `--hz N` | `25` | Telemetry stream rate (1-100) |
| `--host ADDR` | `127.0.0.1` | HTTP bind address (`0.0.0.0` for LAN access) |
| `--http-port N` | `8765` | Dashboard HTTP port |
| `--log-dir PATH` | `tools/imu-dashboard/logs` | Directory for persisted session JSONL files |
| `--no-reset` | off | Skip RTS/DTR toggle (serial mode) |

Direct downloads while the dashboard is running: [http://127.0.0.1:8765/export.csv](http://127.0.0.1:8765/export.csv) and [http://127.0.0.1:8765/export.jsonl](http://127.0.0.1:8765/export.jsonl).

## Checks

```bash
npm run typecheck
npm run test:parse
npm run build:client
```

## Firmware format

With `imu on`, the board prints lines like:

```text
IMU accel=(+0.05,-0.08,+0.92)g gyro=(+0,+0,+0)°/s roll=-4.6° pitch=+3.2° yaw=+1.4° temp=29.1°C
```

See [serial-commands.md](../../docs/hardware/serial-commands.md).

CSV columns are one row per event. Sample rows carry last-known motor duties, attitude thrust/setpoints (from `att thr …` lines), battery, and PID gains so a plot of roll/pitch vs `M1`–`M4` does not need a join. JSONL keeps the original event objects.
