//! Arming state — disarmed by default; explicit arm required for motor output.

use std::sync::atomic::{AtomicBool, Ordering};

/// Why the vehicle left the armed state.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum DisarmReason {
    Command,
    Stop,
    JoyQuit,
    /// Attitude mode cut output because the IMU sample was stale or the mix could not be applied.
    AttitudeFault,
    /// Pack voltage fell through the critical threshold, or the divider reading dropped out.
    Battery,
    /// USB host disappeared after the SuperMini Serial/JTAG link had been seen.
    UsbLost,
    /// Radio commander packets stopped while the craft was radio-armed.
    LinkLost,
}

pub struct Arming {
    armed: AtomicBool,
}

impl Arming {
    pub fn new() -> Self {
        Self {
            armed: AtomicBool::new(false),
        }
    }

    pub fn is_armed(&self) -> bool {
        self.armed.load(Ordering::Acquire)
    }

    pub fn arm(&self) {
        self.armed.store(true, Ordering::Release);
        log::info!("armed — motor output enabled");
    }

    pub fn disarm(&self, reason: DisarmReason) {
        if self.armed.swap(false, Ordering::AcqRel) {
            log::info!("disarmed ({reason:?})");
        }
    }
}
