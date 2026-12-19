//! Closed-loop attitude — angle/rate PID, X-quad mix, 250 Hz stabilizer.
//!
//! ```text
//! flight/
//!   mod.rs         — this file
//!   pid.rs         — PID block
//!   attitude.rs    — angle → rate cascade
//!   mixer.rs       — X-quad motor mixing
//!   stabilizer.rs  — control task (APP-side; rate matches the IMU)
//!   pid_store.rs   — NVS persist of the six PID loops
//! ```
//!
//! Reference C: `stabilizer.c`, `controller_pid.c`, `attitude_pid_controller.c`,
//! `power_distribution_stock.c`.

mod attitude;
mod mixer;
mod pid;
mod pid_store;
mod stabilizer;

pub use attitude::{PidAxis, PidTerm, PID_GAIN_MAX};
pub use stabilizer::{spawn, AttitudeService, MAX_TILT_DEG};
