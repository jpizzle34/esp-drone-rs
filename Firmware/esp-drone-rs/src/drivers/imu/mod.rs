//! MPU-6050 I2C driver — Phase 1a.
//!
//! Low-level register access only; sample scheduling lives in [`crate::sensors`].
//!
//! Reference C: `Firmware/esp-drone/components/drivers/i2c_devices/mpu6050/`

mod mpu6050;
mod ready;
mod wiring;

use std::time::Duration;

use esp_idf_hal::gpio::{InputPin, OutputPin};
use esp_idf_hal::i2c::{I2c, I2cConfig, I2cDriver};
use esp_idf_hal::units::Hertz;

pub use mpu6050::{ImuSample, Mpu6050, DEFAULT_ADDR};
pub use ready::DataReady;
pub use wiring::{ImuWiring, WiredImu};

/// Wire I2C at 400 kHz with internal pull-ups (breakout boards usually have external ones too).
pub(crate) fn wire_i2c_bus<'d, I2C, SDA, SCL>(
    i2c: I2C,
    sda: SDA,
    scl: SCL,
) -> anyhow::Result<I2cDriver<'d>>
where
    I2C: I2c + 'd,
    SDA: InputPin + OutputPin + 'd,
    SCL: InputPin + OutputPin + 'd,
{
    let config = I2cConfig::new()
        .baudrate(Hertz(400_000))
        .sda_enable_pullup(true)
        .scl_enable_pullup(true)
        // Bound a stuck SCL. Without this, a wedged bus parks the sample task
        // inside a blocking transaction and the fault never clears.
        .timeout(Duration::from_millis(5).into());
    Ok(I2cDriver::new(i2c, sda, scl, &config)?)
}
