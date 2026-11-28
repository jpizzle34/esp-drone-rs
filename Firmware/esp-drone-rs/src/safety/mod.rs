//! Cross-cutting safety — arming gate. The stabilizer and the battery monitor disarm through [`MotorGate`].
//!
//! ```text
//! safety/
//!   mod.rs     — this file
//!   arming.rs  — disarmed-by-default; explicit arm/disarm semantics
//! ```
//!
//! All motor output paths should pass through the arming gate before reaching [`crate::drivers::motors::Motors`].

mod arming;
mod motor_gate;

pub use arming::DisarmReason;
pub use motor_gate::MotorGate;
