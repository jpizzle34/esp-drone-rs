//! Dual-core affinity for firmware threads.
//!
//! Core 0 runs radio, serial, USB, and battery. Core 1 runs the IMU sample
//! task and the 250 Hz stabilizer so the flight loop does not share a CPU
//! with WiFi.

use esp_idf_hal::cpu::Core;
use esp_idf_hal::task::thread::ThreadSpawnConfiguration;

/// Radio, CRTP, serial REPL, USB failsafe, battery monitor.
pub const RADIO_CORE: Core = Core::Core0;

/// IMU sampling and the stabilizer.
pub const FLIGHT_CORE: Core = Core::Core1;

/// Pin the next `std::thread` spawn to `core`. Later spawns keep this until
/// another call changes it.
pub fn pin_next_thread(core: Core) {
    let mut conf = ThreadSpawnConfiguration::get().unwrap_or_default();
    conf.pin_to_core = Some(core);
    if let Err(err) = conf.set() {
        log::warn!("could not pin next thread to {core:?}: {err}");
    }
}

/// Log which core this task actually landed on.
pub fn log_here(task: &str) {
    log::info!("{task} running on {:?}", esp_idf_hal::cpu::core());
}
