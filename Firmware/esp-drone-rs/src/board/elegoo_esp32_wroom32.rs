//! Pin map for the Elegoo ESP32-WROOM-32 devkit (30-pin headers, CP2102 USB).
//!
//! **Profile: `POC_LEFT_HEADER`** — all drone signals on the left header
//! (USB at bottom, VIN at bottom-left). See `docs/hardware/` for diagrams.
//!
//! GPIO numbers match ESP32-DevKitC and other WROOM-32 clones; silkscreen `D32` = GPIO 32.

use esp_idf_hal::gpio::{
    Gpio13, Gpio14, Gpio25, Gpio26, Gpio27, Gpio32, Gpio33, Gpio34, Gpio35, Pins, Pull,
};
use esp_idf_hal::ledc::LEDC;

use crate::board::profile::{BoardPin, BoardProfile, PeripheralPins};
use crate::drivers::imu::{wire_i2c_bus, ImuWiring, Mpu6050, WiredImu, DEFAULT_ADDR};
use crate::drivers::motors::{
    assert_gpio_order, assert_slot_order, assert_table_gpio_order, build_table, wire_ledc_motors,
    MotorMeta, MotorPinMeta, MotorWiring, Motors,
};

/// Board profile marker — implements [`BoardProfile`] for the Elegoo POC wiring.
pub struct ElegooPoc;

// ---------------------------------------------------------------------------
// Metadata — GPIO + devkit silkscreen (no HAL types, no domain enums)
// ---------------------------------------------------------------------------

const STATUS_LED: BoardPin = BoardPin {
    gpio: 27,
    header: "D27",
};
const IMU_SDA: BoardPin = BoardPin {
    gpio: 14,
    header: "D14",
};
const IMU_SCL: BoardPin = BoardPin {
    gpio: 13,
    header: "D13",
};
/// Input-only. Classic ESP32 GPIO 34–39 have no internal pulls.
const IMU_INT: BoardPin = BoardPin {
    gpio: 35,
    header: "D35",
};
/// 1S pack sense. Input-only ADC1 pin. 10 kΩ / 10 kΩ divider, not the cell itself.
const BATTERY_SENSE: BoardPin = BoardPin {
    gpio: 34,
    header: "D34",
};

/// M1→M4 for `POC_LEFT_HEADER`. Index order = LEDC ch0→ch3.
const MOTOR_PIN_META: [MotorPinMeta; 4] = [
    MotorPinMeta {
        gpio: 32,
        header: "D32",
        corner: "front-right",
    },
    MotorPinMeta {
        gpio: 33,
        header: "D33",
        corner: "back-right",
    },
    MotorPinMeta {
        gpio: 25,
        header: "D25",
        corner: "back-left",
    },
    MotorPinMeta {
        gpio: 26,
        header: "D26",
        corner: "front-left",
    },
];

const MOTOR_TABLE: [MotorMeta; 4] = build_table(&MOTOR_PIN_META);

// ---------------------------------------------------------------------------
// Typed pin bundles — HAL ownership, grouped by role
// ---------------------------------------------------------------------------

/// Brushed motor PWM lines for `POC_LEFT_HEADER` (Crazyflie X-quad corners).
pub struct MotorPins {
    pub m1: Gpio32<'static>,
    pub m2: Gpio33<'static>,
    pub m3: Gpio25<'static>,
    pub m4: Gpio26<'static>,
}

impl MotorWiring for MotorPins {
    const GPIO_ORDER: [u8; 4] = ElegooPoc::MOTOR_GPIO_ORDER;

    fn wire(self, ledc: LEDC) -> anyhow::Result<Motors> {
        wire_ledc_motors(ledc, (self.m1, self.m2, self.m3, self.m4))
    }
}

/// MPU-6050 I2C on D14 (SDA) / D13 (SCL), data-ready INT on D35.
pub struct ImuPins {
    pub sda: Gpio14<'static>,
    pub scl: Gpio13<'static>,
    pub int: Gpio35<'static>,
}

/// All drone peripherals for `POC_LEFT_HEADER`, claimed from HAL [`Pins`].
pub struct DronePins {
    /// External status LED + resistor on D27 / GPIO27 (onboard LED is GPIO2).
    pub status_led: Gpio27<'static>,
    pub motors: MotorPins,
    pub imu: ImuPins,
    /// D34 / GPIO34. ADC1, input-only.
    pub battery: Gpio34<'static>,
}

impl DronePins {
    fn take(pins: Pins) -> Self {
        Self {
            status_led: pins.gpio27,
            motors: MotorPins {
                m1: pins.gpio32,
                m2: pins.gpio33,
                m3: pins.gpio25,
                m4: pins.gpio26,
            },
            imu: ImuPins {
                sda: pins.gpio14,
                scl: pins.gpio13,
                int: pins.gpio35,
            },
            battery: pins.gpio34,
        }
    }
}

impl ImuWiring for ImuPins {
    type IntPin = Gpio35<'static>;
    // GPIO35 has no internal pull-up or pull-down.
    const INT_PULL: Pull = Pull::Floating;

    fn wire<I2C: esp_idf_hal::i2c::I2c + 'static>(
        self,
        i2c: I2C,
    ) -> anyhow::Result<WiredImu<Self::IntPin>> {
        let i2c = wire_i2c_bus(i2c, self.sda, self.scl)?;
        Ok(WiredImu {
            mpu: Mpu6050::new(i2c, DEFAULT_ADDR),
            int_pin: self.int,
        })
    }
}

impl PeripheralPins for DronePins {
    type MotorPins = MotorPins;
    type StatusLedPin = Gpio27<'static>;
    type ImuPins = ImuPins;
    type BatteryPin = Gpio34<'static>;

    fn split(self) -> (Gpio27<'static>, MotorPins, ImuPins, Gpio34<'static>) {
        (self.status_led, self.motors, self.imu, self.battery)
    }
}

impl BoardProfile for ElegooPoc {
    type Pins = DronePins;

    const BOARD_NAME: &'static str = "Elegoo ESP32-WROOM-32";
    const PIN_PROFILE: &'static str = "POC_LEFT_HEADER";
    const MOTOR_GPIO_ORDER: [u8; 4] = [32, 33, 25, 26];

    fn take(pins: Pins) -> DronePins {
        DronePins::take(pins)
    }

    fn status_led() -> BoardPin {
        STATUS_LED
    }

    fn imu_i2c() -> (BoardPin, BoardPin) {
        (IMU_SDA, IMU_SCL)
    }

    fn imu_int() -> BoardPin {
        IMU_INT
    }

    fn battery_sense() -> BoardPin {
        BATTERY_SENSE
    }

    fn motor_pin_meta() -> &'static [MotorPinMeta; 4] {
        &MOTOR_PIN_META
    }

    fn motor_table() -> &'static [MotorMeta; 4] {
        &MOTOR_TABLE
    }

    fn log_pinout() {
        let (imu_sda, imu_scl) = Self::imu_i2c();
        let imu_int = Self::imu_int();
        let status = Self::status_led();

        log::info!("Board: {} ({})", Self::BOARD_NAME, Self::PIN_PROFILE);
        let battery = Self::battery_sense();
        log::info!(
            "Status LED: GPIO{} ({}, external) | IMU: SDA=GPIO{} ({}), SCL=GPIO{} ({}), INT=GPIO{} ({})",
            status.gpio,
            status.header,
            imu_sda.gpio,
            imu_sda.header,
            imu_scl.gpio,
            imu_scl.header,
            imu_int.gpio,
            imu_int.header,
        );
        log::info!(
            "Battery: GPIO{} ({}) — 1S divider ×2, ADC1",
            battery.gpio,
            battery.header,
        );
        for meta in Self::motor_table() {
            log::info!(
                "Motor {}: GPIO{} ({}, {}) — LEDC PWM",
                meta.motor.name(),
                meta.gpio,
                meta.header,
                meta.corner,
            );
        }
    }
}

// ---------------------------------------------------------------------------
// Compile-time glue: metadata ↔ slot order ↔ LEDC wiring order
// ---------------------------------------------------------------------------

const _: () = {
    assert!(STATUS_LED.gpio == 27);
    assert!(IMU_SDA.gpio == 14);
    assert!(IMU_SCL.gpio == 13);
    assert!(IMU_INT.gpio == 35);
    assert!(BATTERY_SENSE.gpio == 34);
    assert_slot_order(&MOTOR_TABLE);
    assert_gpio_order(&ElegooPoc::MOTOR_GPIO_ORDER, &MOTOR_PIN_META);
    assert_table_gpio_order(&MOTOR_TABLE, &ElegooPoc::MOTOR_GPIO_ORDER);
    assert_gpio_order(&MotorPins::GPIO_ORDER, &MOTOR_PIN_META);
};
