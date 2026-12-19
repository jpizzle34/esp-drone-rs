//! Board-specific GPIO → I2C + INT wiring.
//!
//! Each board implements [`ImuWiring`] for its typed [`ImuPins`] bundle.
//! The driver crate defines the trait; the board crate provides the impl,
//! keeping GPIO types out of generic driver code.

use esp_idf_hal::gpio::{InputPin, Pull};
use esp_idf_hal::i2c::I2c;

use super::Mpu6050;

/// MPU plus the data-ready INT pin claimed by the board.
pub struct WiredImu<INT> {
    pub mpu: Mpu6050<'static>,
    pub int_pin: INT,
}

/// Wire a board's IMU I2C pin bundle to an I2C controller.
pub trait ImuWiring {
    type IntPin: InputPin + 'static;

    /// Pull for the INT input. GPIO 34–39 on the classic ESP32 have no internal pulls.
    const INT_PULL: Pull;

    fn wire<I2C: I2c + 'static>(self, i2c: I2C) -> anyhow::Result<WiredImu<Self::IntPin>>;
}
