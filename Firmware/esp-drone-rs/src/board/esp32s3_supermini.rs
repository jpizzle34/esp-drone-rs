//! Pin map for an ESP32-S3 Type-C SuperMini.
//!
//! Profile: `SUPERMINI`. Left motors are GPIO 1–7, right motors are GPIO 8–13,
//! and the MPU-6050 is on GPIO 1–13. GPIO 3 is left unused (strapping). USB-C
//! is GPIO 19/20 and is not used as a signal.

use esp_idf_hal::gpio::{Gpio10, Gpio11, Gpio12, Gpio13, Gpio4, Gpio5, Gpio8, Gpio9, Pins};
use esp_idf_hal::ledc::LEDC;

use crate::board::profile::{BoardPin, BoardProfile, PeripheralPins};
use crate::drivers::imu::{wire_i2c_bus, ImuWiring, Mpu6050, DEFAULT_ADDR};
use crate::drivers::motors::{
    assert_gpio_order, assert_slot_order, assert_table_gpio_order, build_table, wire_ledc_motors,
    MotorMeta, MotorPinMeta, MotorWiring, Motors,
};

/// Board profile marker — implements [`BoardProfile`] for the SuperMini wiring.
pub struct Esp32s3SuperMini;

const STATUS_LED: BoardPin = BoardPin {
    gpio: 13,
    header: "IO13",
};
const IMU_SDA: BoardPin = BoardPin {
    gpio: 11,
    header: "IO11",
};
const IMU_SCL: BoardPin = BoardPin {
    gpio: 12,
    header: "IO12",
};
/// 1S pack sense. ADC1 on the S3 is GPIO 1–10. 10 kΩ / 10 kΩ divider, not the cell itself.
const BATTERY_SENSE: BoardPin = BoardPin {
    gpio: 10,
    header: "IO10",
};

/// M1→M4. Index order = LEDC ch0→ch3.
/// Right side (GPIO 8–13): M1 front-right, M2 back-right.
/// Left side (GPIO 1–7): M3 back-left, M4 front-left.
const MOTOR_PIN_META: [MotorPinMeta; 4] = [
    MotorPinMeta {
        gpio: 8,
        header: "IO8",
        corner: "front-right",
    },
    MotorPinMeta {
        gpio: 9,
        header: "IO9",
        corner: "back-right",
    },
    MotorPinMeta {
        gpio: 5,
        header: "IO5",
        corner: "back-left",
    },
    MotorPinMeta {
        gpio: 4,
        header: "IO4",
        corner: "front-left",
    },
];

const MOTOR_TABLE: [MotorMeta; 4] = build_table(&MOTOR_PIN_META);

/// Brushed motor PWM lines. M1 and M2 are the right side. M3 and M4 are the left side.
pub struct MotorPins {
    pub m1: Gpio8<'static>,
    pub m2: Gpio9<'static>,
    pub m3: Gpio5<'static>,
    pub m4: Gpio4<'static>,
}

impl MotorWiring for MotorPins {
    const GPIO_ORDER: [u8; 4] = Esp32s3SuperMini::MOTOR_GPIO_ORDER;

    fn wire(self, ledc: LEDC) -> anyhow::Result<Motors> {
        wire_ledc_motors(ledc, (self.m1, self.m2, self.m3, self.m4))
    }
}

/// MPU-6050 I2C on IO11 (SDA) / IO12 (SCL).
pub struct ImuPins {
    pub sda: Gpio11<'static>,
    pub scl: Gpio12<'static>,
}

/// All drone peripherals for `SUPERMINI`, claimed from HAL [`Pins`].
pub struct DronePins {
    /// External status LED on IO13. Cathode to GND.
    pub status_led: Gpio13<'static>,
    pub motors: MotorPins,
    pub imu: ImuPins,
    /// IO10 / GPIO10. ADC1.
    pub battery: Gpio10<'static>,
}

impl DronePins {
    fn take(pins: Pins) -> Self {
        Self {
            status_led: pins.gpio13,
            motors: MotorPins {
                m1: pins.gpio8,
                m2: pins.gpio9,
                m3: pins.gpio5,
                m4: pins.gpio4,
            },
            imu: ImuPins {
                sda: pins.gpio11,
                scl: pins.gpio12,
            },
            battery: pins.gpio10,
        }
    }
}

impl ImuWiring for ImuPins {
    fn wire<I2C: esp_idf_hal::i2c::I2c + 'static>(
        self,
        i2c: I2C,
    ) -> anyhow::Result<Mpu6050<'static>> {
        let i2c = wire_i2c_bus(i2c, self.sda, self.scl)?;
        Ok(Mpu6050::new(i2c, DEFAULT_ADDR))
    }
}

impl PeripheralPins for DronePins {
    type MotorPins = MotorPins;
    type StatusLedPin = Gpio13<'static>;
    type ImuPins = ImuPins;
    type BatteryPin = Gpio10<'static>;

    fn split(self) -> (Gpio13<'static>, MotorPins, ImuPins, Gpio10<'static>) {
        (self.status_led, self.motors, self.imu, self.battery)
    }
}

impl BoardProfile for Esp32s3SuperMini {
    type Pins = DronePins;

    const BOARD_NAME: &'static str = "ESP32-S3 SuperMini";
    const PIN_PROFILE: &'static str = "SUPERMINI";
    const MOTOR_GPIO_ORDER: [u8; 4] = [8, 9, 5, 4];

    fn take(pins: Pins) -> DronePins {
        DronePins::take(pins)
    }

    fn status_led() -> BoardPin {
        STATUS_LED
    }

    fn imu_i2c() -> (BoardPin, BoardPin) {
        (IMU_SDA, IMU_SCL)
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
        let status = Self::status_led();
        let battery = Self::battery_sense();

        log::info!("Board: {} ({})", Self::BOARD_NAME, Self::PIN_PROFILE);
        log::info!(
            "Status LED: GPIO{} ({}, external) | IMU (I2C): SDA=GPIO{} ({}), SCL=GPIO{} ({})",
            status.gpio,
            status.header,
            imu_sda.gpio,
            imu_sda.header,
            imu_scl.gpio,
            imu_scl.header,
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

const _: () = {
    assert!(STATUS_LED.gpio == 13);
    assert!(IMU_SDA.gpio == 11);
    assert!(IMU_SCL.gpio == 12);
    assert!(BATTERY_SENSE.gpio == 10);
    assert_slot_order(&MOTOR_TABLE);
    assert_gpio_order(&Esp32s3SuperMini::MOTOR_GPIO_ORDER, &MOTOR_PIN_META);
    assert_table_gpio_order(&MOTOR_TABLE, &Esp32s3SuperMini::MOTOR_GPIO_ORDER);
    assert_gpio_order(&MotorPins::GPIO_ORDER, &MOTOR_PIN_META);

    // Left side of the frame is GPIO 1–7. Right side is GPIO 8–13.
    assert!(MOTOR_PIN_META[3].gpio >= 1 && MOTOR_PIN_META[3].gpio <= 7);
    assert!(MOTOR_PIN_META[2].gpio >= 1 && MOTOR_PIN_META[2].gpio <= 7);
    assert!(MOTOR_PIN_META[0].gpio >= 8 && MOTOR_PIN_META[0].gpio <= 13);
    assert!(MOTOR_PIN_META[1].gpio >= 8 && MOTOR_PIN_META[1].gpio <= 13);
    assert!(IMU_SDA.gpio >= 1 && IMU_SDA.gpio <= 13);
    assert!(IMU_SCL.gpio >= 1 && IMU_SCL.gpio <= 13);
    assert!(BATTERY_SENSE.gpio >= 1 && BATTERY_SENSE.gpio <= 10);
};
