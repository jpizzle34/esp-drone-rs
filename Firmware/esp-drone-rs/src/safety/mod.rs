//! Cross-cutting safety — arming gate and USB host failsafe.
//! The stabilizer, the battery monitor, and the USB link cut motors through [`MotorGate`].
//!
//! ```text
//! safety/
//!   mod.rs       — this file
//!   arming.rs    — disarmed-by-default; explicit arm/disarm semantics
//!   motor_gate.rs — gated PWM
//!   usb_link.rs  — SuperMini USB host drop cuts motors
//! ```
//!
//! All motor output paths should pass through the arming gate before reaching [`crate::drivers::motors::Motors`].

mod arming;
mod motor_gate;
mod usb_link;

pub use arming::DisarmReason;
pub use motor_gate::MotorGate;
pub use usb_link::{spawn as spawn_usb_link, UsbLink};
