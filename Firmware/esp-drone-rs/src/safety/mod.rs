//! Cross-cutting safety — arming gate, core affinity, and USB host failsafe.
//! The stabilizer, the battery monitor, the USB link, and the radio watchdog
//! cut motors through [`MotorGate`].
//!
//! ```text
//! safety/
//!   mod.rs       — this file
//!   arming.rs    — disarmed-by-default; explicit arm/disarm semantics
//!   cores.rs     — core 0 (radio/IO) vs core 1 (IMU/stabilizer) pinning
//!   motor_gate.rs — gated PWM
//!   usb_link.rs  — SuperMini USB host drop cuts motors (yields to active radio)
//! ```
//!
//! All motor output paths should pass through the arming gate before reaching [`crate::drivers::motors::Motors`].

mod arming;
mod cores;
mod motor_gate;
mod usb_link;

pub use arming::DisarmReason;
pub use cores::{log_here, pin_next_thread, FLIGHT_CORE, RADIO_CORE};
pub use motor_gate::MotorGate;
pub use usb_link::{spawn as spawn_usb_link, RadioHold, UsbLink};
