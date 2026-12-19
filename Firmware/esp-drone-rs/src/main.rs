mod board;
mod comm;
mod drivers;
mod estimation;
mod flight;
mod safety;
mod sensors;

use std::sync::{Arc, Mutex};

use esp_idf_hal::delay::FreeRtos;
use esp_idf_hal::gpio::PinDriver;
use esp_idf_hal::peripherals::Peripherals;
use esp_idf_svc::eventloop::EspSystemEventLoop;
use esp_idf_svc::nvs::EspDefaultNvsPartition;

use board::{ActiveBoard, BoardProfile, PeripheralPins};
use drivers::motors::MotorWiring;
use safety::{spawn_usb_link, MotorGate, RadioHold};

fn main() -> anyhow::Result<()> {
    esp_idf_svc::sys::link_patches();
    esp_idf_svc::log::EspLogger::initialize_default();

    log::info!("ESP-Drone Rust firmware — serial + WiFi/CRTP mode (disarmed)");
    ActiveBoard::log_pinout();

    let nvs = EspDefaultNvsPartition::take()?;
    log::info!("NVS initialized");
    let sysloop = EspSystemEventLoop::take()?;

    // Take only the peripherals we need and drop the rest before LEDC/GPIO/I2C init
    // to keep main-task stack headroom (debug builds with std are stack-hungry).
    let (mut status_led, motors, imu_pins, battery_pin, i2c0, adc1, modem) = {
        let peripherals = Peripherals::take()?;
        log::info!("Peripherals claimed");
        let i2c0 = peripherals.i2c0;
        let adc1 = peripherals.adc1;
        let modem = peripherals.modem;
        let drone_pins = ActiveBoard::take(peripherals.pins);
        let (status_led_pin, motor_pins, imu_pins, battery_pin) = drone_pins.split();
        let status_led = PinDriver::output(status_led_pin)?;
        log::info!("Status LED ready");
        let motors = motor_pins.wire(peripherals.ledc)?;
        log::info!("Motor PWM (4x LEDC) ready");
        (status_led, motors, imu_pins, battery_pin, i2c0, adc1, modem)
    };

    status_led.set_high()?;
    FreeRtos::delay_ms(200);
    status_led.set_low()?;
    FreeRtos::delay_ms(200);

    let motors = Arc::new(Mutex::new(motors));
    let gate = MotorGate::new(motors);
    let radio_hold = RadioHold::new();
    let imu = sensors::init(imu_pins, i2c0)?;
    let attitude = flight::AttitudeService::new(imu.is_some(), nvs.clone());
    let (battery, _battery_task) = drivers::power::spawn(battery_pin, adc1, gate.clone(), {
        let attitude = attitude.clone();
        move || {
            let on = attitude.is_enabled();
            attitude.disable();
            on
        }
    })?;
    let _stabilizer = flight::spawn(gate.clone(), imu.clone(), attitude.clone())?;
    let (usb, _usb_task) = spawn_usb_link(gate.clone(), radio_hold.clone(), {
        let attitude = attitude.clone();
        move || {
            let on = attitude.is_enabled();
            attitude.disable();
            on
        }
    })?;
    let _radio_task = match comm::spawn_radio(
        modem,
        sysloop,
        nvs,
        gate.clone(),
        imu.clone(),
        attitude.clone(),
        battery.clone(),
        radio_hold,
    ) {
        Ok(handle) => Some(handle),
        Err(err) => {
            log::warn!("WiFi/CRTP unavailable ({err:#}) — continuing with serial REPL only");
            None
        }
    };
    let _serial_task = comm::spawn_serial(gate, imu, attitude, battery, usb)?;

    for _ in 0..2 {
        status_led.set_high()?;
        FreeRtos::delay_ms(150);
        status_led.set_low()?;
        FreeRtos::delay_ms(150);
    }

    let status = ActiveBoard::status_led();
    log::info!(
        "Idle — status LED heartbeat on {} / GPIO{}",
        status.header,
        status.gpio
    );

    loop {
        status_led.set_high()?;
        FreeRtos::delay_ms(500);
        status_led.set_low()?;
        FreeRtos::delay_ms(500);
    }
}
