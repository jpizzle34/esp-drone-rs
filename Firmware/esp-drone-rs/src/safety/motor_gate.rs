//! Gated motor output — all PWM paths check [`Arming`] before writing duty.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;

use esp_idf_hal::delay::FreeRtos;

use crate::drivers::motors::{Motor, MotorMeta, Motors};

use super::arming::{Arming, DisarmReason};
use super::cores::{pin_next_thread, RADIO_CORE};

pub const DISARMED_MSG: &str = "disarmed — type 'arm' first";

/// Arm chirp: ~30 % PWM, 150 ms on / 100 ms gap, M1 → M4.
const CHIRP_DUTY_NUM: u32 = 3;
const CHIRP_DUTY_DEN: u32 = 10;
const CHIRP_ON_MS: u32 = 150;
const CHIRP_GAP_MS: u32 = 100;
const CHIRP_SLICE_MS: u32 = 10;

/// Shared motors + arming state for every control path (serial, joystick, stabilizer).
pub struct MotorGate {
    motors: Arc<Mutex<Motors>>,
    arming: Arming,
    chirp_busy: AtomicBool,
    chirp_abort: AtomicBool,
    chirp_error: Mutex<Option<String>>,
}

impl MotorGate {
    pub fn new(motors: Arc<Mutex<Motors>>) -> Arc<Self> {
        Arc::new(Self {
            motors,
            arming: Arming::new(),
            chirp_busy: AtomicBool::new(false),
            chirp_abort: AtomicBool::new(false),
            chirp_error: Mutex::new(None),
        })
    }

    pub fn is_armed(&self) -> bool {
        self.arming.is_armed()
    }

    pub fn is_arming(&self) -> bool {
        self.chirp_busy.load(Ordering::Acquire)
    }

    /// Last async radio-arm failure, if any. Clears the stored error.
    pub fn take_arm_error(&self) -> Option<String> {
        self.chirp_error
            .lock()
            .ok()
            .and_then(|mut slot| slot.take())
    }

    /// Arm after a short per-motor chirp (M1 → M4) to confirm wiring.
    /// Blocks the caller for the chirp (~1 s). Serial `arm` uses this.
    pub fn arm(&self, motor_table: &[MotorMeta]) -> Result<(), String> {
        if self.is_armed() {
            return Ok(());
        }
        if self
            .chirp_busy
            .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
            .is_err()
        {
            return Err("arm already in progress".to_string());
        }
        self.chirp_abort.store(false, Ordering::Release);
        let result = self.run_chirp_and_arm(motor_table);
        self.chirp_busy.store(false, Ordering::Release);
        result
    }

    /// Start the arm chirp on a Core 0 side thread so CRTP can keep running.
    /// No-op if already armed or a chirp is already running.
    pub fn begin_arm(self: &Arc<Self>, motor_table: &'static [MotorMeta]) -> Result<(), String> {
        if self.is_armed() || self.is_arming() {
            return Ok(());
        }
        if self
            .chirp_busy
            .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
            .is_err()
        {
            return Ok(());
        }
        self.chirp_abort.store(false, Ordering::Release);
        if let Ok(mut slot) = self.chirp_error.lock() {
            *slot = None;
        }
        let gate = Arc::clone(self);
        pin_next_thread(RADIO_CORE);
        thread::Builder::new()
            .name("arm_chirp".into())
            .stack_size(4096)
            .spawn(move || {
                let result = gate.run_chirp_and_arm(motor_table);
                if let Err(err) = result {
                    log::error!("radio arm chirp failed: {err}");
                    if let Ok(mut slot) = gate.chirp_error.lock() {
                        *slot = Some(err);
                    }
                }
                gate.chirp_busy.store(false, Ordering::Release);
            })
            .map_err(|err| {
                self.chirp_busy.store(false, Ordering::Release);
                format!("failed to spawn arm chirp: {err}")
            })?;
        Ok(())
    }

    /// Ask an in-flight chirp to stop. `disarm` also sets this.
    pub fn cancel_arm(&self) {
        self.chirp_abort.store(true, Ordering::Release);
    }

    /// Cut PWM immediately and clear armed state.
    pub fn disarm(&self, reason: DisarmReason) -> Result<(), String> {
        self.cancel_arm();
        self.arming.disarm(reason);
        let mut motors = self
            .motors
            .lock()
            .map_err(|_| "motor mutex poisoned".to_string())?;
        motors
            .all_off()
            .map_err(|err| format!("disarm stop failed: {err:#}"))?;
        Ok(())
    }

    /// Stop all motors without changing armed state (joystick reset while armed).
    pub fn stop_output(&self) -> Result<(), String> {
        let mut motors = self
            .motors
            .lock()
            .map_err(|_| "motor mutex poisoned".to_string())?;
        motors
            .all_off()
            .map_err(|err| format!("stop failed: {err:#}"))?;
        Ok(())
    }

    pub fn set_duty_percent(&self, motor: Motor, percent: u32) -> Result<(), String> {
        if !self.is_armed() {
            return Err(DISARMED_MSG.to_string());
        }
        let mut motors = self
            .motors
            .lock()
            .map_err(|_| "motor mutex poisoned".to_string())?;
        motors
            .set_duty_percent(motor, percent)
            .map_err(|err| format!("motor set failed: {err:#}"))?;
        Ok(())
    }

    pub fn set_all_duty_percent(&self, percent: u32) -> Result<(), String> {
        if !self.is_armed() {
            return Err(DISARMED_MSG.to_string());
        }
        let mut motors = self
            .motors
            .lock()
            .map_err(|_| "motor mutex poisoned".to_string())?;
        motors
            .set_all_duty_percent(percent)
            .map_err(|err| format!("motor set failed: {err:#}"))?;
        Ok(())
    }

    pub fn apply_duty_percents(&self, duties: [u32; 4]) -> Result<(), String> {
        if !self.is_armed() {
            return Err(DISARMED_MSG.to_string());
        }
        let mut motors = self
            .motors
            .lock()
            .map_err(|_| "motor mutex poisoned".to_string())?;
        for (motor, &duty) in Motor::ALL.iter().zip(duties.iter()) {
            motors
                .set_duty_percent(*motor, duty)
                .map_err(|err| format!("motor set failed: {err:#}"))?;
        }
        Ok(())
    }

    fn run_chirp_and_arm(&self, motor_table: &[MotorMeta]) -> Result<(), String> {
        log::info!("=== Arm chirp M1 → M4 ===");
        self.run_chirp(motor_table)?;
        if self.chirp_abort.load(Ordering::Acquire) {
            self.motors_off()?;
            return Err("arm cancelled".to_string());
        }
        self.arming.arm();
        if self.chirp_abort.load(Ordering::Acquire) {
            self.arming.disarm(DisarmReason::Stop);
            self.motors_off()?;
            return Err("arm cancelled".to_string());
        }
        Ok(())
    }

    fn run_chirp(&self, motor_table: &[MotorMeta]) -> Result<(), String> {
        self.motors_off()?;
        for (step, meta) in motor_table.iter().enumerate() {
            if self.chirp_abort.load(Ordering::Acquire) {
                self.motors_off()?;
                return Err("arm cancelled".to_string());
            }
            log::info!(
                "Arm {}/4: {} GPIO{} ({}) — {}",
                step + 1,
                meta.motor.name(),
                meta.gpio,
                meta.header,
                meta.corner
            );
            {
                let mut motors = self
                    .motors
                    .lock()
                    .map_err(|_| "motor mutex poisoned".to_string())?;
                let duty = motors.duty_percent(CHIRP_DUTY_NUM, CHIRP_DUTY_DEN);
                motors
                    .set_duty(meta.motor, duty)
                    .map_err(|err| format!("arm chirp failed: {err:#}"))?;
            }
            self.delay_chirp(CHIRP_ON_MS)?;
            {
                let mut motors = self
                    .motors
                    .lock()
                    .map_err(|_| "motor mutex poisoned".to_string())?;
                motors
                    .set_duty(meta.motor, 0)
                    .map_err(|err| format!("arm chirp failed: {err:#}"))?;
            }
            self.delay_chirp(CHIRP_GAP_MS)?;
        }
        Ok(())
    }

    fn delay_chirp(&self, total_ms: u32) -> Result<(), String> {
        let mut left = total_ms;
        while left > 0 {
            if self.chirp_abort.load(Ordering::Acquire) {
                self.motors_off()?;
                return Err("arm cancelled".to_string());
            }
            let slice = left.min(CHIRP_SLICE_MS);
            FreeRtos::delay_ms(slice);
            left -= slice;
        }
        Ok(())
    }

    fn motors_off(&self) -> Result<(), String> {
        let mut motors = self
            .motors
            .lock()
            .map_err(|_| "motor mutex poisoned".to_string())?;
        motors
            .all_off()
            .map_err(|err| format!("motor stop failed: {err:#}"))?;
        Ok(())
    }
}
