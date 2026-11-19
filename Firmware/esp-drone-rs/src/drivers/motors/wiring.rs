//! Board-specific GPIO → LEDC wiring.
//!
//! Each board implements [`MotorWiring`] for its typed motor-pin bundle.
//! A new layout calls [`wire_ledc_motors`] with its four pins in M1→M4 order.
//! GPIO types stay in the board file.

use esp_idf_hal::gpio::OutputPin;
use esp_idf_hal::ledc::config::TimerConfig;
use esp_idf_hal::ledc::{LedcDriver, LedcTimerDriver, LEDC};

use super::Motors;

/// Wire a board's motor GPIO bundle to LEDC channels (M1→ch0 … M4→ch3).
pub trait MotorWiring {
    /// GPIO numbers for M1→M4 in the same order as LEDC ch0→ch3 wiring.
    const GPIO_ORDER: [u8; 4];

    fn wire(self, ledc: LEDC) -> anyhow::Result<Motors>;
}

/// One 15 kHz timer and four channels. Pins are M1, M2, M3, M4.
///
/// Boards only supply the pins. Channel order is fixed so every layout shares
/// the same mixer index.
pub fn wire_ledc_motors<P1, P2, P3, P4>(
    ledc: LEDC,
    pins: (P1, P2, P3, P4),
) -> anyhow::Result<Motors>
where
    P1: OutputPin + 'static,
    P2: OutputPin + 'static,
    P3: OutputPin + 'static,
    P4: OutputPin + 'static,
{
    let timer_config = TimerConfig::default().frequency(Motors::pwm_frequency());
    let timer = LedcTimerDriver::new(ledc.timer0, &timer_config)?;
    let drivers = [
        LedcDriver::new(ledc.channel0, &timer, pins.0)?,
        LedcDriver::new(ledc.channel1, &timer, pins.1)?,
        LedcDriver::new(ledc.channel2, &timer, pins.2)?,
        LedcDriver::new(ledc.channel3, &timer, pins.3)?,
    ];
    Motors::from_drivers(timer, drivers)
}
