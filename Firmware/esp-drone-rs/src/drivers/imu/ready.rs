//! MPU-6050 data-ready GPIO interrupt.
//!
//! The sample task creates this on its own thread so the FreeRTOS notification
//! wakes that task. The ISR only notifies; the task re-enables the pin IRQ.

use core::num::NonZeroU32;

use anyhow::Context;
use esp_idf_hal::delay::TickType;
use esp_idf_hal::gpio::{Input, InputPin, InterruptType, PinDriver, Pull};
use esp_idf_hal::task::notification::Notification;

/// Rising-edge waiter for the MPU INT pin.
pub struct DataReady {
    pin: PinDriver<'static, Input>,
    notification: Notification,
}

impl DataReady {
    /// Arm the INT pin. Call from the IMU sample thread.
    pub fn new(pin: impl InputPin + 'static, pull: Pull) -> anyhow::Result<Self> {
        let mut pin = PinDriver::input(pin, pull).context("IMU INT pin input")?;
        let notification = Notification::new();
        let notifier = notification.notifier();
        unsafe {
            pin.subscribe(move || {
                // ISR: wake the sample task. No logging, no I2C.
                let _ = notifier.notify(NonZeroU32::new(1).unwrap());
            })
            .context("IMU INT subscribe")?;
        }
        pin.set_interrupt_type(InterruptType::PosEdge)
            .context("IMU INT edge")?;
        pin.enable_interrupt().context("IMU INT enable")?;
        Ok(Self { pin, notification })
    }

    /// Block until INT is high or `timeout_ms` elapses.
    ///
    /// Latched INT stays high until the MPU register read, so a sample that
    /// arrived before this wait still returns immediately.
    pub fn wait(&mut self, timeout_ms: u32) -> anyhow::Result<()> {
        if self.pin.is_high() {
            self.rearm()?;
            return Ok(());
        }

        let ticks = TickType::new_millis(timeout_ms as u64).ticks();
        let woke = self.notification.wait(ticks);
        self.rearm()?;
        if woke.is_some() || self.pin.is_high() {
            Ok(())
        } else {
            anyhow::bail!("IMU data-ready interrupt timed out")
        }
    }

    fn rearm(&mut self) -> anyhow::Result<()> {
        self.pin.enable_interrupt().context("IMU INT re-enable")?;
        Ok(())
    }
}
