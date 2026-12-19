//! Persist the six PID loops in NVS so a saved tune becomes the boot default.
//!
//! The blob is a small versioned record of the 18 Kp/Ki/Kd terms. Boot uses
//! firmware Crazyflie defaults when the key is missing or the record fails
//! validation. `pid save` overwrites this record with the currently applied set.

use esp_idf_svc::nvs::{EspDefaultNvs, EspDefaultNvsPartition};

use super::attitude::{CascadeGains, PidAxis, PID_GAIN_MAX};

const NAMESPACE: &str = "pid";
const KEY: &str = "gains";
const MAGIC: [u8; 4] = *b"PID1";
const VERSION: u8 = 1;
/// magic + version + 3 reserved + 18 little-endian f32s.
pub const BLOB_LEN: usize = 8 + 18 * 4;

/// Open NVS handle for the saved cascade.
pub struct PidStore {
    nvs: EspDefaultNvs,
    last: Option<[u8; BLOB_LEN]>,
}

impl PidStore {
    pub fn open(partition: EspDefaultNvsPartition) -> anyhow::Result<Self> {
        let nvs = EspDefaultNvs::new(partition, NAMESPACE, true)?;
        Ok(Self { nvs, last: None })
    }

    /// Saved gains, or `None` when nothing valid is stored.
    pub fn load(&mut self) -> anyhow::Result<Option<CascadeGains>> {
        let mut buf = [0u8; BLOB_LEN];
        let Some(bytes) = self.nvs.get_blob(KEY, &mut buf)? else {
            return Ok(None);
        };
        match decode_gains(bytes) {
            Some(gains) => {
                if bytes.len() == BLOB_LEN {
                    let mut saved = [0u8; BLOB_LEN];
                    saved.copy_from_slice(bytes);
                    self.last = Some(saved);
                }
                Ok(Some(gains))
            }
            None => {
                log::warn!("PID NVS blob is invalid — using firmware defaults");
                Ok(None)
            }
        }
    }

    /// Write the cascade. Skips the flash commit when the blob is unchanged.
    pub fn save(&mut self, gains: &CascadeGains) -> anyhow::Result<()> {
        let blob = encode_gains(gains);
        if self.last == Some(blob) {
            return Ok(());
        }
        self.nvs.set_blob(KEY, &blob)?;
        self.last = Some(blob);
        Ok(())
    }
}

pub fn encode_gains(gains: &CascadeGains) -> [u8; BLOB_LEN] {
    let mut buf = [0u8; BLOB_LEN];
    buf[0..4].copy_from_slice(&MAGIC);
    buf[4] = VERSION;
    let mut offset = 8;
    for axis in PidAxis::ALL {
        let loop_gains = gains.get(axis);
        for value in [loop_gains.kp, loop_gains.ki, loop_gains.kd] {
            buf[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
            offset += 4;
        }
    }
    buf
}

pub fn decode_gains(buf: &[u8]) -> Option<CascadeGains> {
    if buf.len() != BLOB_LEN || buf[0..4] != MAGIC || buf[4] != VERSION {
        return None;
    }
    let mut gains = CascadeGains::defaults();
    let mut offset = 8;
    for axis in PidAxis::ALL {
        let mut terms = [0.0f32; 3];
        for term in &mut terms {
            let mut bytes = [0u8; 4];
            bytes.copy_from_slice(&buf[offset..offset + 4]);
            let value = f32::from_le_bytes(bytes);
            if !gain_ok(value) {
                return None;
            }
            *term = value;
            offset += 4;
        }
        gains.set(
            axis,
            super::pid::PidGains {
                kp: terms[0],
                ki: terms[1],
                kd: terms[2],
            },
        );
    }
    Some(gains)
}

fn gain_ok(value: f32) -> bool {
    value.is_finite() && (0.0..=PID_GAIN_MAX).contains(&value)
}

#[cfg(test)]
mod tests {
    use super::super::attitude::CascadeGains;
    use super::super::pid::PidGains;
    use super::{decode_gains, encode_gains, BLOB_LEN};

    #[test]
    fn round_trip_defaults() {
        let gains = CascadeGains::defaults();
        let blob = encode_gains(&gains);
        assert_eq!(blob.len(), BLOB_LEN);
        assert_eq!(decode_gains(&blob), Some(gains));
    }

    #[test]
    fn round_trip_tuned_set() {
        let mut gains = CascadeGains::defaults();
        gains.roll_rate = PidGains {
            kp: 180.0,
            ki: 300.0,
            kd: 2.0,
        };
        let blob = encode_gains(&gains);
        assert_eq!(decode_gains(&blob), Some(gains));
    }

    #[test]
    fn rejects_bad_magic_and_out_of_range() {
        let mut blob = encode_gains(&CascadeGains::defaults());
        blob[0] = b'X';
        assert_eq!(decode_gains(&blob), None);

        let mut blob = encode_gains(&CascadeGains::defaults());
        blob[8..12].copy_from_slice(&(-1.0f32).to_le_bytes());
        assert_eq!(decode_gains(&blob), None);
    }
}
