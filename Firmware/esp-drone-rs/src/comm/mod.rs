//! External command and telemetry — serial REPL and WiFi/CRTP radio.
//!
//! ```text
//! comm/
//!   mod.rs     — this file
//!   serial.rs  — UART REPL (motor duty, joy on stick, IMU stream, attitude mode)
//!   crtp.rs    — CRTP framing, RPYT commander, param/log TOCs, watchdog logic
//!   wifi.rs    — WiFi SoftAP (`ESP-DRONE_<MAC>`) + UDP 2390/2399 transport
//!   radio.rs   — Core 0 CRTP task (commander, 500 ms watchdog, telemetry logs)
//! ```
//!
//! Comms tasks run on Core 0 ([`crate::safety::RADIO_CORE`]) so Core 1 stays
//! dedicated to the IMU sample task and 250 Hz stabilizer.

pub mod crtp;
mod radio;
mod serial;
mod wifi;

pub use radio::spawn as spawn_radio;
pub use serial::spawn as spawn_serial;
