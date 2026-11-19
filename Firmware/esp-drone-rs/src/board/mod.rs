//! Board-specific GPIO and peripheral pin assignments.
//!
//! Select exactly one profile via Cargo features:
//!
//! - `board-elegoo-poc` (default) — Elegoo ESP32-WROOM-32 devkit, left-header POC
//! - `board-esplane-v1` — production ESPLANE PCB (not yet implemented)
//!
//! A new pin layout on the same chip is a new file that implements [`BoardProfile`]
//! and a `board-*` feature. Motor PWM goes through [`crate::drivers::motors::wire_ledc_motors`].
//! `main` does not change. Switching chip, such as the ESP32-S3 SuperMini, is the
//! Cargo target and `MCU` in `.cargo/config.toml`, which selects `sdkconfig.defaults.<mcu>`.
//! One image cannot boot on both chips.
//!
//! Each board file implements [`BoardProfile`] with typed pin bundles and a single
//! claim entry point ([`BoardProfile::take`]).

mod profile;

#[cfg(feature = "board-elegoo-poc")]
mod elegoo_esp32_wroom32;

#[cfg(feature = "board-esplane-v1")]
mod esplane_v1;

#[cfg(all(feature = "board-elegoo-poc", feature = "board-esplane-v1"))]
compile_error!("Enable only one board-* feature at a time");

#[cfg(not(any(feature = "board-elegoo-poc", feature = "board-esplane-v1")))]
compile_error!("Select a board profile: board-elegoo-poc (default) or board-esplane-v1");

#[cfg(feature = "board-elegoo-poc")]
pub use elegoo_esp32_wroom32::ElegooPoc as ActiveBoard;

#[cfg(feature = "board-esplane-v1")]
pub use esplane_v1::EsplaneV1 as ActiveBoard;

pub use profile::{BoardProfile, PeripheralPins};

/// Claimed pin bundle for the active board profile.
#[allow(dead_code)] // convenience alias for board-specific modules and tests
pub type ActivePins = <ActiveBoard as BoardProfile>::Pins;

/// IMU pin bundle for the active board profile.
#[allow(dead_code)] // convenience alias for board-specific modules and tests
pub type ActiveImuPins = <ActivePins as PeripheralPins>::ImuPins;
