//! 1S pack voltage on ADC1, and the low-battery cut.
//!
//! Hardware is a 10 kΩ / 10 kΩ divider on the board's battery pin (D34 on the
//! POC) plus 100 nF to ground. The guard does nothing until the reading sits
//! still inside the 1S window, so an unwired pin does not disarm the bench.

mod monitor;

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};

use anyhow::Context;
use esp_idf_hal::adc::attenuation::DB_12;
use esp_idf_hal::adc::oneshot::config::{AdcChannelConfig, Calibration, Resolution};
use esp_idf_hal::adc::oneshot::{AdcChannelDriver, AdcDriver};
use esp_idf_hal::adc::{AdcChannel, ADC1, ADCU1};
use esp_idf_hal::delay::FreeRtos;
use esp_idf_hal::gpio::ADCPin;

use crate::safety::{log_here, pin_next_thread, DisarmReason, MotorGate, RADIO_CORE};

pub use monitor::PackState;
use monitor::{pack_volts, Cut, Monitor, Step, SAMPLE_PERIOD_MS};

/// 10 Hz task, so ten passes is the 1 Hz dashboard line when telemetry is on.
const TELEMETRY_EVERY: u32 = 1_000 / SAMPLE_PERIOD_MS;

const READS_PER_SAMPLE: usize = 4;

#[derive(Clone, Copy)]
struct Reading {
    volts: f32,
    state: PackState,
    have_sample: bool,
    blocks_arm: bool,
}

impl Reading {
    fn waiting() -> Self {
        Self {
            volts: 0.0,
            state: PackState::Unwired,
            have_sample: false,
            blocks_arm: false,
        }
    }
}

/// Latest pack reading. Shared by the ADC task and the serial REPL.
/// 1 Hz `bat …V …` telemetry is **off** until [`BatteryService::set_telemetry`].
#[derive(Clone)]
pub struct BatteryService {
    inner: Arc<Mutex<Reading>>,
    telemetry: Arc<AtomicBool>,
}

impl BatteryService {
    pub fn format_status(&self, header: &str) -> String {
        let reading = self.snapshot();
        if !reading.have_sample {
            return format!("OK battery waiting for first sample ({header})");
        }
        match reading.state {
            PackState::Unwired => {
                format!("OK battery {:.2} V — no pack ({header})", reading.volts)
            }
            PackState::Ok => format!("OK battery {:.2} V", reading.volts),
            PackState::Low => format!("OK battery {:.2} V — low", reading.volts),
            PackState::Critical => {
                format!(
                    "OK battery {:.2} V — critical, arming blocked",
                    reading.volts
                )
            }
        }
    }

    /// Enable or disable the 1 Hz `bat 3.92V ok` serial line (dashboard).
    pub fn set_telemetry(&self, enabled: bool) {
        self.telemetry.store(enabled, Ordering::Relaxed);
    }

    pub fn telemetry_enabled(&self) -> bool {
        self.telemetry.load(Ordering::Relaxed)
    }

    /// `Err` when a detected pack is under the critical voltage.
    pub fn blocks_arm(&self) -> Result<(), String> {
        let reading = self
            .inner
            .lock()
            .map_err(|_| "battery mutex poisoned".to_string())?;
        if reading.blocks_arm {
            Err(format!("battery {:.2} V — too low to arm", reading.volts))
        } else {
            Ok(())
        }
    }

    /// Latest pack reading (`volts`, `state`, `have_sample`) for telemetry logs.
    pub fn reading(&self) -> (f32, PackState, bool) {
        let r = self.snapshot();
        (r.volts, r.state, r.have_sample)
    }

    fn snapshot(&self) -> Reading {
        self.inner
            .lock()
            .map(|guard| *guard)
            .unwrap_or_else(|_| Reading::waiting())
    }

    fn publish(&self, monitor: &Monitor) {
        if let Ok(mut slot) = self.inner.lock() {
            *slot = Reading {
                volts: monitor.volts(),
                state: monitor.state(),
                have_sample: monitor.have_sample(),
                blocks_arm: monitor.blocks_arm(),
            };
        }
    }
}

/// Start the 10 Hz monitor. `stop_attitude` disables angle mode and reports
/// whether it was on, so the cut line can say so.
pub fn spawn<P, F>(
    pin: P,
    adc: ADC1<'static>,
    gate: Arc<MotorGate>,
    stop_attitude: F,
) -> anyhow::Result<(BatteryService, JoinHandle<()>)>
where
    P: ADCPin + Send + 'static,
    P::AdcChannel: AdcChannel<AdcUnit = ADCU1>,
    F: Fn() -> bool + Send + 'static,
{
    let driver = Arc::new(AdcDriver::new(adc).context("battery ADC init")?);
    let config = pack_adc_config();
    let channel =
        AdcChannelDriver::new(Arc::clone(&driver), pin, &config).context("battery ADC channel")?;

    let service = BatteryService {
        inner: Arc::new(Mutex::new(Reading::waiting())),
        telemetry: Arc::new(AtomicBool::new(false)),
    };
    let published = service.clone();

    pin_next_thread(RADIO_CORE);
    let task = thread::Builder::new()
        .name("battery".into())
        .stack_size(8192)
        .spawn(move || {
            log_here("battery");
            let _driver = driver;
            run(channel, published, gate, stop_attitude);
        })
        .map_err(|err| anyhow::anyhow!("failed to spawn battery task: {err}"))?;

    Ok((service, task))
}

fn run<C, M, F>(
    mut channel: AdcChannelDriver<'static, C, M>,
    service: BatteryService,
    gate: Arc<MotorGate>,
    stop_attitude: F,
) where
    C: AdcChannel<AdcUnit = ADCU1>,
    M: std::borrow::Borrow<AdcDriver<'static, ADCU1>> + Send,
    F: Fn() -> bool,
{
    let mut monitor = Monitor::new();
    let mut adc_errors: u32 = 0;
    let mut until_telemetry = TELEMETRY_EVERY;
    log::info!(
        "Battery monitor — 1S, divider ×2, guard waits for a stable pack; telemetry off until 'bat on'"
    );

    loop {
        let step = match read_pin_mv(&mut channel) {
            Ok(pin_mv) => {
                adc_errors = 0;
                monitor.push(pack_volts(pin_mv))
            }
            Err(err) => {
                adc_errors = adc_errors.saturating_add(1);
                if adc_errors == 1 || adc_errors % 50 == 0 {
                    log::warn!("battery ADC read failed: {err}");
                }
                monitor.push_error()
            }
        };
        service.publish(&monitor);
        apply_step(step, &monitor, &gate, &stop_attitude);
        until_telemetry = until_telemetry.saturating_sub(1);
        if until_telemetry == 0 {
            until_telemetry = TELEMETRY_EVERY;
            // Opt-in 1 Hz line for the IMU dashboard. Event lines (pack
            // detected / low / cut) still print regardless.
            if service.telemetry_enabled() && monitor.have_sample() && step == Step::None {
                println!("bat {:.2}V {}", monitor.volts(), pack_word(monitor.state()));
            }
        }
        FreeRtos::delay_ms(SAMPLE_PERIOD_MS);
    }
}

fn pack_word(state: PackState) -> &'static str {
    match state {
        PackState::Unwired => "unwired",
        PackState::Ok => "ok",
        PackState::Low => "low",
        PackState::Critical => "critical",
    }
}

/// ESP32 line-fit. ESP32-S3 uses curve-fit. Selected by the chip cfg so a
/// SuperMini build does not edit this monitor.
fn pack_adc_config() -> AdcChannelConfig {
    AdcChannelConfig {
        attenuation: DB_12,
        resolution: Resolution::Resolution12Bit,
        calibration: pack_adc_calibration(),
    }
}

#[cfg(esp32)]
fn pack_adc_calibration() -> Calibration {
    Calibration::Line
}

#[cfg(esp32s3)]
fn pack_adc_calibration() -> Calibration {
    Calibration::Curve
}

#[cfg(not(any(esp32, esp32s3)))]
compile_error!("battery ADC calibration is set for esp32 and esp32s3 only");

fn read_pin_mv<C, M>(
    channel: &mut AdcChannelDriver<'static, C, M>,
) -> Result<u16, esp_idf_hal::sys::EspError>
where
    C: AdcChannel<AdcUnit = ADCU1>,
    M: std::borrow::Borrow<AdcDriver<'static, ADCU1>>,
{
    let mut sum = 0u32;
    for _ in 0..READS_PER_SAMPLE {
        sum += channel.read()? as u32;
    }
    Ok((sum / READS_PER_SAMPLE as u32) as u16)
}

fn apply_step<F: Fn() -> bool>(step: Step, monitor: &Monitor, gate: &MotorGate, stop_attitude: &F) {
    let volts = monitor.volts();
    match step {
        Step::None => {}
        Step::PackSeen => println!("battery {volts:.2} V — pack detected"),
        Step::WarnLow => println!("battery low — {volts:.2} V"),
        Step::Disarm(kind) => {
            let was_on = stop_attitude();
            let armed = gate.is_armed();
            if armed {
                let _ = gate.disarm(DisarmReason::Battery);
            }
            let reason = match kind {
                Cut::Critical => format!("battery {volts:.2} V"),
                Cut::Unplugged => "battery unplugged".to_string(),
            };
            if armed || was_on {
                if was_on {
                    println!("OK disarmed — {reason}, attitude mode off");
                } else {
                    println!("OK disarmed — {reason}");
                }
            } else if matches!(kind, Cut::Critical) {
                println!("battery {volts:.2} V — too low");
            } else {
                println!("battery unplugged");
            }
        }
    }
}
