//! Pack-voltage guard for one 1S LiPo behind a 2:1 divider.
//!
//! The ADC task pushes one sample per [`SAMPLE_PERIOD_MS`]. Counts below are
//! samples, so 50 critical samples is 5 s at 10 Hz. A floating pin does not
//! arm the guard: a pack counts only after one second of readings inside the
//! 1S present window whose peak-to-peak stays within about 1.0 V.

/// Task period. [`CRITICAL_SAMPLES`] and [`GONE_SAMPLES`] assume this rate.
pub const SAMPLE_PERIOD_MS: u32 = 100;

/// Pin millivolts → pack volts. Two equal resistors: pack = pin × 2.
pub const DIVIDER: f32 = 2.0;

/// Below this for [`CRITICAL_SAMPLES`], cut the motors.
pub const CRITICAL_V: f32 = 3.00;
/// Operator warning. Does not disarm.
pub const LOW_V: f32 = 3.20;
/// Clear a low or critical latch only after the pack climbs back here.
pub const RECOVER_V: f32 = 3.30;

const PRESENT_MIN_V: f32 = 2.90;
/// High enough for a full 1S cell plus ADC / sim overshoot (Wokwi pot wander).
const PRESENT_MAX_V: f32 = 4.70;
const SANE_MIN_V: f32 = 2.50;
/// Past this, treat the pack as gone. Keeps headroom above [`PRESENT_MAX_V`].
const SANE_MAX_V: f32 = 5.20;
/// Peak-to-peak over the 1 s latch window. Tight 0.10 V rejected Wokwi ADC
/// wander (~0.5–1.0 V) while a floating pin near 0 V still fails [`PRESENT_MIN_V`].
const STABLE_SPAN_V: f32 = 1.00;

const WINDOW: usize = 1_000 / SAMPLE_PERIOD_MS as usize;
pub const CRITICAL_SAMPLES: u32 = 5_000 / SAMPLE_PERIOD_MS;
pub const GONE_SAMPLES: u32 = 500 / SAMPLE_PERIOD_MS;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PackState {
    Unwired,
    Ok,
    Low,
    Critical,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Cut {
    Critical,
    Unplugged,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Step {
    None,
    PackSeen,
    WarnLow,
    Disarm(Cut),
}

pub struct Monitor {
    window: [f32; WINDOW],
    filled: usize,
    cursor: usize,
    latched: bool,
    critical_run: u32,
    gone_run: u32,
    low_latched: bool,
    critical_latched: bool,
    have_sample: bool,
    volts: f32,
}

impl Monitor {
    pub fn new() -> Self {
        Self {
            window: [0.0; WINDOW],
            filled: 0,
            cursor: 0,
            latched: false,
            critical_run: 0,
            gone_run: 0,
            low_latched: false,
            critical_latched: false,
            have_sample: false,
            volts: 0.0,
        }
    }

    pub fn volts(&self) -> f32 {
        self.volts
    }

    pub fn have_sample(&self) -> bool {
        self.have_sample
    }

    /// Block `arm` while a detected pack is under [`CRITICAL_V`], including the
    /// 5 s it takes to actually cut motors that are already spinning.
    pub fn blocks_arm(&self) -> bool {
        self.latched && (self.critical_latched || self.volts < CRITICAL_V)
    }

    pub fn state(&self) -> PackState {
        if !self.latched {
            PackState::Unwired
        } else if self.blocks_arm() {
            PackState::Critical
        } else if self.volts < LOW_V {
            PackState::Low
        } else {
            PackState::Ok
        }
    }

    pub fn push(&mut self, volts: f32) -> Step {
        if !volts.is_finite() {
            return Step::None;
        }
        self.have_sample = true;
        self.volts = volts;
        if !self.latched {
            self.window[self.cursor] = volts;
            self.cursor = (self.cursor + 1) % WINDOW;
            if self.filled < WINDOW {
                self.filled += 1;
            }
            if self.filled < WINDOW {
                return Step::None;
            }
            return self.try_latch();
        }
        self.evaluate(volts)
    }

    /// A failed conversion counts toward "pack gone" once a pack was latched.
    pub fn push_error(&mut self) -> Step {
        if !self.latched {
            return Step::None;
        }
        self.note_gone()
    }

    fn try_latch(&mut self) -> Step {
        let mut min_v = f32::MAX;
        let mut max_v = f32::MIN;
        let mut sum = 0.0f32;
        for volts in self.window {
            min_v = min_v.min(volts);
            max_v = max_v.max(volts);
            sum += volts;
        }
        let mean = sum / WINDOW as f32;
        if max_v - min_v > STABLE_SPAN_V || !(PRESENT_MIN_V..=PRESENT_MAX_V).contains(&mean) {
            return Step::None;
        }
        self.latched = true;
        self.volts = mean;
        if mean < CRITICAL_V {
            self.critical_latched = true;
            self.low_latched = true;
            return Step::Disarm(Cut::Critical);
        }
        Step::PackSeen
    }

    fn evaluate(&mut self, volts: f32) -> Step {
        if !(SANE_MIN_V..=SANE_MAX_V).contains(&volts) {
            return self.note_gone();
        }
        self.gone_run = 0;
        if volts < CRITICAL_V {
            self.critical_run = self.critical_run.saturating_add(1);
            if self.critical_run >= CRITICAL_SAMPLES && !self.critical_latched {
                self.critical_latched = true;
                self.low_latched = true;
                return Step::Disarm(Cut::Critical);
            }
            return Step::None;
        }
        if volts >= RECOVER_V {
            self.critical_run = 0;
            self.critical_latched = false;
            self.low_latched = false;
            return Step::None;
        }
        self.critical_run = 0;
        if volts < LOW_V && !self.low_latched && !self.critical_latched {
            self.low_latched = true;
            return Step::WarnLow;
        }
        Step::None
    }

    fn note_gone(&mut self) -> Step {
        self.critical_run = 0;
        self.gone_run = self.gone_run.saturating_add(1);
        if self.gone_run >= GONE_SAMPLES {
            self.unlatch();
            return Step::Disarm(Cut::Unplugged);
        }
        Step::None
    }

    fn unlatch(&mut self) {
        self.latched = false;
        self.filled = 0;
        self.cursor = 0;
        self.critical_run = 0;
        self.gone_run = 0;
        self.low_latched = false;
        self.critical_latched = false;
    }
}

pub fn pack_volts(pin_mv: u16) -> f32 {
    pin_mv as f32 * DIVIDER / 1000.0
}

#[cfg(test)]
mod tests {
    use super::*;

    fn push_n(monitor: &mut Monitor, volts: f32, n: u32) -> Vec<Step> {
        (0..n).map(|_| monitor.push(volts)).collect()
    }

    #[test]
    fn divider_scales_pin_millivolts() {
        assert_eq!(pack_volts(2_000), 4.0);
        assert_eq!(pack_volts(0), 0.0);
    }

    #[test]
    fn stable_pack_latches_once() {
        let mut monitor = Monitor::new();
        let steps = push_n(&mut monitor, 4.0, WINDOW as u32 - 1);
        assert!(steps.iter().all(|step| *step == Step::None));
        assert_eq!(monitor.state(), PackState::Unwired);
        assert!(monitor.have_sample());
        assert_eq!(monitor.push(4.0), Step::PackSeen);
        assert_eq!(monitor.state(), PackState::Ok);
        assert!(!monitor.blocks_arm());
        assert_eq!(monitor.push(4.0), Step::None);
    }

    #[test]
    fn noisy_pin_does_not_latch() {
        let mut monitor = Monitor::new();
        for i in 0..WINDOW * 2 {
            // Span 1.2 V — past STABLE_SPAN_V. A mid-pack Wokwi pot is quieter.
            let volts = if i % 2 == 0 { 3.2 } else { 4.4 };
            assert_eq!(monitor.push(volts), Step::None);
        }
        assert_eq!(monitor.state(), PackState::Unwired);
        assert!(!monitor.blocks_arm());
    }

    #[test]
    fn wokwi_like_mid_pack_jitter_latches() {
        let mut monitor = Monitor::new();
        let mut last = Step::None;
        for i in 0..WINDOW {
            let volts = if i % 2 == 0 { 3.76 } else { 4.55 };
            last = monitor.push(volts);
        }
        assert_eq!(last, Step::PackSeen);
        assert_eq!(monitor.state(), PackState::Ok);
        assert_eq!(monitor.push(4.72), Step::None);
        assert_eq!(monitor.state(), PackState::Ok);
    }

    #[test]
    fn floating_near_zero_stays_unwired() {
        let mut monitor = Monitor::new();
        let _ = push_n(&mut monitor, 0.05, WINDOW as u32 * 2);
        assert_eq!(monitor.state(), PackState::Unwired);
        assert!(!monitor.blocks_arm());
    }

    #[test]
    fn resting_dead_pack_blocks_immediately() {
        let mut monitor = Monitor::new();
        let steps = push_n(&mut monitor, 2.95, WINDOW as u32);
        assert_eq!(steps.last().copied(), Some(Step::Disarm(Cut::Critical)));
        assert!(monitor.blocks_arm());
        assert_eq!(monitor.state(), PackState::Critical);
    }

    #[test]
    fn sag_disarms_after_five_seconds() {
        let mut monitor = Monitor::new();
        assert_eq!(monitor.push_n_last(4.0, WINDOW as u32), Step::PackSeen);
        let early = push_n(&mut monitor, 2.8, CRITICAL_SAMPLES - 1);
        assert!(early.iter().all(|step| *step == Step::None));
        assert!(monitor.blocks_arm());
        assert_eq!(monitor.push(2.8), Step::Disarm(Cut::Critical));
        assert_eq!(monitor.push(2.8), Step::None);
        assert_eq!(monitor.push(3.1), Step::None);
        assert!(monitor.blocks_arm());
        assert_eq!(monitor.push(3.4), Step::None);
        assert!(!monitor.blocks_arm());
        assert_eq!(monitor.state(), PackState::Ok);
    }

    #[test]
    fn low_warns_once_until_recovery() {
        let mut monitor = Monitor::new();
        assert_eq!(monitor.push_n_last(4.0, WINDOW as u32), Step::PackSeen);
        assert_eq!(monitor.push(3.1), Step::WarnLow);
        assert_eq!(monitor.state(), PackState::Low);
        assert!(!monitor.blocks_arm());
        assert_eq!(monitor.push(3.1), Step::None);
        assert_eq!(monitor.push(3.4), Step::None);
        assert_eq!(monitor.state(), PackState::Ok);
        assert_eq!(monitor.push(3.1), Step::WarnLow);
    }

    #[test]
    fn unplug_cuts_and_releases_the_guard() {
        let mut monitor = Monitor::new();
        assert_eq!(monitor.push_n_last(4.0, WINDOW as u32), Step::PackSeen);
        let early = push_n(&mut monitor, 0.0, GONE_SAMPLES - 1);
        assert!(early.iter().all(|step| *step == Step::None));
        assert_eq!(monitor.push(0.0), Step::Disarm(Cut::Unplugged));
        assert_eq!(monitor.state(), PackState::Unwired);
        assert!(!monitor.blocks_arm());
    }

    #[test]
    fn brief_dropout_does_not_unlatch() {
        let mut monitor = Monitor::new();
        assert_eq!(monitor.push_n_last(4.0, WINDOW as u32), Step::PackSeen);
        let _ = push_n(&mut monitor, 0.0, GONE_SAMPLES - 1);
        assert_eq!(monitor.push(4.0), Step::None);
        assert_eq!(monitor.state(), PackState::Ok);
        let early = push_n(&mut monitor, 0.0, GONE_SAMPLES - 1);
        assert!(early.iter().all(|step| *step == Step::None));
        assert_eq!(monitor.push(0.0), Step::Disarm(Cut::Unplugged));
    }

    #[test]
    fn read_errors_count_as_unplugged() {
        let mut monitor = Monitor::new();
        assert_eq!(monitor.push_n_last(4.0, WINDOW as u32), Step::PackSeen);
        for _ in 0..GONE_SAMPLES - 1 {
            assert_eq!(monitor.push_error(), Step::None);
        }
        assert_eq!(monitor.push_error(), Step::Disarm(Cut::Unplugged));
    }

    #[test]
    fn non_finite_samples_do_not_fill_the_window() {
        let mut monitor = Monitor::new();
        for _ in 0..WINDOW {
            assert_eq!(monitor.push(f32::NAN), Step::None);
        }
        assert!(!monitor.have_sample());
        assert_eq!(monitor.state(), PackState::Unwired);
    }

    impl Monitor {
        fn push_n_last(&mut self, volts: f32, n: u32) -> Step {
            let mut last = Step::None;
            for _ in 0..n {
                last = self.push(volts);
            }
            last
        }
    }
}
