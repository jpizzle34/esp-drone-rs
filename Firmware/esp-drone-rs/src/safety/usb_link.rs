//! USB host failsafe for tethered hover.
//!
//! The SuperMini console is USB Serial/JTAG. A host sends a start-of-frame
//! packet every 1 ms while the cable is enumerated. When those packets stop,
//! the control link is gone and motors must cut.
//!
//! The guard stays idle until USB has been seen connected for [`LATCH_MS`],
//! so a simulator that never emits SOF does not disarm the bench. The Elegoo
//! image talks over a CP2102 UART and cannot see host SOF, so this guard
//! stays idle there.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread::{self, JoinHandle};

use esp_idf_hal::delay::FreeRtos;

use crate::safety::{log_here, pin_next_thread, DisarmReason, MotorGate, RADIO_CORE};

/// Poll period. [`LATCH_MS`] and [`LOST_MS`] are counted in these steps.
pub const POLL_MS: u32 = 20;

/// Continuous host presence before the failsafe arms.
pub const LATCH_MS: u32 = 500;

/// Host absence before motors cut. Longer than a brief SOF miss.
pub const LOST_MS: u32 = 250;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum Phase {
    /// Waiting to see a stable host. Failsafe is idle.
    Waiting,
    /// Host has been present. A drop will cut.
    Watching,
    /// Host gone, debounce running.
    Dropping,
    /// Confirmed gone. Motors already cut.
    Lost,
}

/// What the USB task should do after one poll.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Step {
    None,
    Cut,
    Restored,
}

/// Debounced USB host presence. Times are milliseconds of poll steps.
pub struct LinkMonitor {
    phase: Phase,
    connected_ms: u32,
    lost_ms: u32,
}

impl LinkMonitor {
    pub fn new() -> Self {
        Self {
            phase: Phase::Waiting,
            connected_ms: 0,
            lost_ms: 0,
        }
    }

    /// True after a drop is pending or confirmed. `arm` is refused then.
    pub fn blocks_arm(&self) -> bool {
        matches!(self.phase, Phase::Dropping | Phase::Lost)
    }

    pub fn push(&mut self, connected: bool, dt_ms: u32) -> Step {
        match self.phase {
            Phase::Waiting => {
                if connected {
                    self.connected_ms = self.connected_ms.saturating_add(dt_ms);
                    if self.connected_ms >= LATCH_MS {
                        self.phase = Phase::Watching;
                    }
                } else {
                    self.connected_ms = 0;
                }
                Step::None
            }
            Phase::Watching => {
                if connected {
                    Step::None
                } else {
                    self.lost_ms = dt_ms;
                    if self.lost_ms >= LOST_MS {
                        self.phase = Phase::Lost;
                        Step::Cut
                    } else {
                        self.phase = Phase::Dropping;
                        Step::None
                    }
                }
            }
            Phase::Dropping => {
                if connected {
                    self.phase = Phase::Watching;
                    self.lost_ms = 0;
                    Step::None
                } else {
                    self.lost_ms = self.lost_ms.saturating_add(dt_ms);
                    if self.lost_ms >= LOST_MS {
                        self.phase = Phase::Lost;
                        Step::Cut
                    } else {
                        Step::None
                    }
                }
            }
            Phase::Lost => {
                if connected {
                    self.phase = Phase::Watching;
                    self.lost_ms = 0;
                    Step::Restored
                } else {
                    Step::None
                }
            }
        }
    }
}

/// Shared flag indicating a live WiFi/CRTP commander session.
///
/// While active, unplugging the SuperMini USB cable does not cut motors
/// (the radio watchdog owns link-loss failsafe instead).
#[derive(Clone, Default)]
pub struct RadioHold {
    active: Arc<AtomicBool>,
}

impl RadioHold {
    pub fn new() -> Self {
        Self {
            active: Arc::new(AtomicBool::new(false)),
        }
    }

    pub fn set_active(&self, active: bool) {
        self.active.store(active, Ordering::Release);
    }

    pub fn is_active(&self) -> bool {
        self.active.load(Ordering::Acquire)
    }
}

/// Shared with the serial REPL so `arm` can refuse a dead USB link.
#[derive(Clone)]
pub struct UsbLink {
    blocks_arm: Arc<AtomicBool>,
    radio_hold: RadioHold,
}

impl UsbLink {
    fn new(radio_hold: RadioHold) -> Self {
        Self {
            blocks_arm: Arc::new(AtomicBool::new(false)),
            radio_hold,
        }
    }

    /// `Err` when the USB host has dropped after the failsafe latched and radio is idle.
    pub fn blocks_arm(&self) -> Result<(), String> {
        if self.blocks_arm.load(Ordering::Acquire) && !self.radio_hold.is_active() {
            Err("USB disconnected".to_string())
        } else {
            Ok(())
        }
    }

    fn set_blocks_arm(&self, blocked: bool) {
        self.blocks_arm.store(blocked, Ordering::Release);
    }
}

/// Start the USB host monitor on Core 0. `stop_attitude` leaves angle mode and
/// reports whether it was on, so the cut line can say so.
pub fn spawn<F>(
    gate: Arc<MotorGate>,
    radio_hold: RadioHold,
    stop_attitude: F,
) -> anyhow::Result<(UsbLink, JoinHandle<()>)>
where
    F: Fn() -> bool + Send + 'static,
{
    let link = UsbLink::new(radio_hold.clone());
    let published = link.clone();
    pin_next_thread(RADIO_CORE);
    let task = thread::Builder::new()
        .name("usb_link".into())
        .stack_size(4096)
        .spawn(move || {
            log_here("USB link");
            run(published, gate, radio_hold, stop_attitude);
        })
        .map_err(|err| anyhow::anyhow!("failed to spawn USB link task: {err}"))?;
    Ok((link, task))
}

fn run<F: Fn() -> bool>(
    link: UsbLink,
    gate: Arc<MotorGate>,
    radio_hold: RadioHold,
    stop_attitude: F,
) {
    let mut monitor = LinkMonitor::new();
    if cfg!(esp32s3) {
        log::info!("USB failsafe — motors cut if the host drops while radio is idle");
    } else {
        log::info!("USB failsafe idle — this image has no USB Serial/JTAG host detect");
    }

    loop {
        let step = monitor.push(host_connected(), POLL_MS);
        link.set_blocks_arm(monitor.blocks_arm());
        apply_step(step, &gate, &radio_hold, &stop_attitude);
        FreeRtos::delay_ms(POLL_MS);
    }
}

fn apply_step<F: Fn() -> bool>(
    step: Step,
    gate: &MotorGate,
    radio_hold: &RadioHold,
    stop_attitude: &F,
) {
    match step {
        Step::None => {}
        Step::Cut => {
            if radio_hold.is_active() {
                log::info!("USB disconnected — radio commander session active, motors kept");
                return;
            }
            let was_on = stop_attitude();
            let armed = gate.is_armed();
            if armed {
                let _ = gate.disarm(DisarmReason::UsbLost);
            }
            if armed || was_on {
                if was_on {
                    println!("OK disarmed — USB disconnected, attitude mode off");
                } else {
                    println!("OK disarmed — USB disconnected");
                }
            }
        }
        Step::Restored => {
            if radio_hold.is_active() {
                log::info!("USB reconnected — radio session still active");
            } else {
                println!("USB reconnected — still disarmed");
            }
        }
    }
}

/// SuperMini: SOF from the USB host. Other chips: treat as always present.
fn host_connected() -> bool {
    #[cfg(esp32s3)]
    {
        unsafe { esp_idf_hal::sys::usb_serial_jtag_is_connected() }
    }
    #[cfg(not(esp32s3))]
    {
        true
    }
}

#[cfg(test)]
mod tests {
    use super::{LinkMonitor, Step, LATCH_MS, LOST_MS, POLL_MS};

    fn hold(monitor: &mut LinkMonitor, connected: bool, ms: u32) -> Step {
        let mut last = Step::None;
        let mut left = ms;
        while left > 0 {
            let dt = left.min(POLL_MS);
            last = monitor.push(connected, dt);
            left -= dt;
        }
        last
    }

    #[test]
    fn idle_until_usb_has_been_seen() {
        let mut monitor = LinkMonitor::new();
        assert_eq!(hold(&mut monitor, false, LATCH_MS * 2), Step::None);
        assert!(!monitor.blocks_arm());
        assert_eq!(hold(&mut monitor, true, LATCH_MS - POLL_MS), Step::None);
        assert_eq!(monitor.push(true, POLL_MS), Step::None);
        assert!(!monitor.blocks_arm());
    }

    #[test]
    fn brief_drop_does_not_cut() {
        let mut monitor = LinkMonitor::new();
        hold(&mut monitor, true, LATCH_MS);
        assert_eq!(hold(&mut monitor, false, LOST_MS - POLL_MS), Step::None);
        assert!(monitor.blocks_arm());
        assert_eq!(monitor.push(true, POLL_MS), Step::None);
        assert!(!monitor.blocks_arm());
    }

    #[test]
    fn confirmed_drop_cuts_once() {
        let mut monitor = LinkMonitor::new();
        hold(&mut monitor, true, LATCH_MS);
        assert_eq!(hold(&mut monitor, false, LOST_MS), Step::Cut);
        assert!(monitor.blocks_arm());
        assert_eq!(hold(&mut monitor, false, LOST_MS), Step::None);
        assert_eq!(monitor.push(true, POLL_MS), Step::Restored);
        assert!(!monitor.blocks_arm());
    }
}
