//! CRTP packet framing, RPYT commander, param/log TOCs, and radio watchdog logic.
//!
//! Pure protocol and state-machine code (no ESP-IDF dependency) so it can be
//! unit-tested on the host as well as linked into the firmware.
//!
//! Reference C: `wifilink.c`, `crtpservice.c`, `platformservice.c`, `param.c`,
//! `log.c`, `mem.c`, `crtp_commander.c`, `crtp_commander_rpyt.c`,
//! `crtp_commander_generic.c`, `commander.c`.

/// Maximum CRTP payload bytes after the 1-byte header.
pub const CRTP_MAX_DATA_SIZE: usize = 30;

/// Maximum UDP datagram bytes: 1 header + 30 payload + 1 additive checksum.
pub const UDP_MAX_PACKET_SIZE: usize = CRTP_MAX_DATA_SIZE + 2;

/// Crazyflie / ESP-Drone CRTP protocol version (`config.h`).
pub const PROTOCOL_VERSION: u32 = 4;

/// CRTP ports (`crtp.h`).
pub const PORT_PARAM: u8 = 0x02;
pub const PORT_SETPOINT: u8 = 0x03;
pub const PORT_MEM: u8 = 0x04;
pub const PORT_LOG: u8 = 0x05;
pub const PORT_SETPOINT_GENERIC: u8 = 0x07;
pub const PORT_PLATFORM: u8 = 0x0D;
pub const PORT_LINK: u8 = 0x0F;

/// Link port channels (`crtpservice.c`).
pub const LINK_CH_ECHO: u8 = 0;
pub const LINK_CH_SOURCE: u8 = 1;
pub const LINK_CH_SINK: u8 = 2;

/// Platform port channels and version commands (`platformservice.c`).
pub const PLATFORM_CH_COMMAND: u8 = 0;
pub const PLATFORM_CH_VERSION: u8 = 1;
pub const VERSION_GET_PROTOCOL: u8 = 0;
pub const VERSION_GET_FIRMWARE: u8 = 1;
pub const VERSION_GET_DEVICE_TYPE: u8 = 2;

/// Mem port (`mem.c`).
pub const MEM_CH_SETTINGS: u8 = 0;
pub const MEM_CMD_GET_NBR: u8 = 1;
pub const MEM_CMD_GET_INFO: u8 = 2;

/// Param port channels and commands (`param.c`).
pub const PARAM_CH_TOC: u8 = 0;
pub const PARAM_CH_READ: u8 = 1;
pub const PARAM_CH_WRITE: u8 = 2;
pub const PARAM_CH_MISC: u8 = 3;

pub const TOC_CMD_GET_ITEM: u8 = 0;
pub const TOC_CMD_GET_INFO: u8 = 1;
pub const TOC_CMD_GET_ITEM_V2: u8 = 2;
pub const TOC_CMD_GET_INFO_V2: u8 = 3;

pub const PARAM_MISC_SETBYNAME: u8 = 0;

/// Param type codes (`param.h`).
pub const PARAM_FLOAT: u8 = 0x06;
pub const PARAM_UINT8: u8 = 0x08;

/// Log port channels and commands (`log.c`).
pub const LOG_CH_TOC: u8 = 0;
pub const LOG_CH_CONTROL: u8 = 1;
pub const LOG_CH_DATA: u8 = 2;

pub const LOG_CTRL_CREATE_BLOCK: u8 = 0;
pub const LOG_CTRL_APPEND_BLOCK: u8 = 1;
pub const LOG_CTRL_DELETE_BLOCK: u8 = 2;
pub const LOG_CTRL_START_BLOCK: u8 = 3;
pub const LOG_CTRL_STOP_BLOCK: u8 = 4;
pub const LOG_CTRL_RESET: u8 = 5;
pub const LOG_CTRL_CREATE_BLOCK_V2: u8 = 6;
pub const LOG_CTRL_APPEND_BLOCK_V2: u8 = 7;

/// Log type codes (`log.h`).
pub const LOG_UINT8: u8 = 1;
pub const LOG_UINT16: u8 = 2;
pub const LOG_UINT32: u8 = 3;
pub const LOG_INT8: u8 = 4;
pub const LOG_INT16: u8 = 5;
pub const LOG_INT32: u8 = 6;
pub const LOG_FLOAT: u8 = 7;

pub const LOG_MAX_PAYLOAD: usize = 26;
pub const LOG_MAX_BLOCKS: usize = 16;
pub const LOG_MAX_OPS: usize = 128;

/// POSIX errno values returned by Crazyflie log/param control replies.
pub const ERR_OK: u8 = 0;
pub const ERR_ENOENT: u8 = 2;
pub const ERR_E2BIG: u8 = 7;
pub const ERR_ENOEXEC: u8 = 8;
pub const ERR_ENOMEM: u8 = 12;
pub const ERR_EEXIST: u8 = 17;
pub const ERR_EINVAL: u8 = 22;

/// Default radio commander watchdog timeout (ms).
pub const COMMANDER_WATCHDOG_MS: u64 = 500;

/// Pack a CRTP header byte: bits 7..4 = port, bits 1..0 = channel.
#[inline]
pub const fn crtp_header(port: u8, channel: u8) -> u8 {
    ((port & 0x0F) << 4) | (channel & 0x03)
}

/// 8-bit additive checksum used by ESP-Drone UDP transport (`wifi_esp32.c`).
#[inline]
pub fn udp_checksum(bytes: &[u8]) -> u8 {
    bytes.iter().fold(0u8, |acc, &b| acc.wrapping_add(b))
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CrtpPacket {
    pub header: u8,
    pub data: [u8; CRTP_MAX_DATA_SIZE],
    pub len: usize,
}

impl CrtpPacket {
    pub const fn new(port: u8, channel: u8) -> Self {
        Self {
            header: crtp_header(port, channel),
            data: [0; CRTP_MAX_DATA_SIZE],
            len: 0,
        }
    }

    pub const fn with_header(header: u8) -> Self {
        Self {
            header,
            data: [0; CRTP_MAX_DATA_SIZE],
            len: 0,
        }
    }

    #[inline]
    pub const fn port(&self) -> u8 {
        (self.header >> 4) & 0x0F
    }

    #[inline]
    pub const fn channel(&self) -> u8 {
        self.header & 0x03
    }

    #[inline]
    pub fn payload(&self) -> &[u8] {
        &self.data[..self.len]
    }

    pub fn push_u8(&mut self, byte: u8) -> bool {
        if self.len >= CRTP_MAX_DATA_SIZE {
            return false;
        }
        self.data[self.len] = byte;
        self.len += 1;
        true
    }

    pub fn push(&mut self, bytes: &[u8]) -> bool {
        if self.len + bytes.len() > CRTP_MAX_DATA_SIZE {
            return false;
        }
        self.data[self.len..self.len + bytes.len()].copy_from_slice(bytes);
        self.len += bytes.len();
        true
    }

    pub fn push_cstr(&mut self, text: &str) -> bool {
        let raw = text.as_bytes();
        if self.len + raw.len() + 1 > CRTP_MAX_DATA_SIZE {
            return false;
        }
        self.push(raw) && self.push_u8(0)
    }

    /// Decode a UDP datagram `[header, data..., cksum]` after verifying checksum.
    pub fn from_udp(raw: &[u8]) -> Option<Self> {
        if raw.len() < 2 || raw.len() > UDP_MAX_PACKET_SIZE {
            return None;
        }
        let body = &raw[..raw.len() - 1];
        let expected = raw[raw.len() - 1];
        if udp_checksum(body) != expected {
            return None;
        }
        let mut pkt = Self::with_header(body[0]);
        let payload = &body[1..];
        pkt.data[..payload.len()].copy_from_slice(payload);
        pkt.len = payload.len();
        Some(pkt)
    }

    /// Encode to UDP datagram `[header, data..., cksum]`, returning total length.
    pub fn to_udp(&self, out: &mut [u8; UDP_MAX_PACKET_SIZE]) -> usize {
        out[0] = self.header;
        out[1..1 + self.len].copy_from_slice(&self.data[..self.len]);
        let body_len = 1 + self.len;
        out[body_len] = udp_checksum(&out[..body_len]);
        body_len + 1
    }
}

/// Decoded Port 3 Channel 0 legacy RPYT commander packet.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RpytSetpoint {
    pub roll_deg: f32,
    pub pitch_deg: f32,
    pub yaw_rate_dps: f32,
    pub thrust_raw: u16,
}

/// Decode 14-byte packed `float roll, float pitch, float yaw, uint16 thrust` (LE).
pub fn decode_rpyt(payload: &[u8]) -> Option<RpytSetpoint> {
    if payload.len() < 14 {
        return None;
    }
    let roll_deg = f32::from_le_bytes([payload[0], payload[1], payload[2], payload[3]]);
    let pitch_deg = f32::from_le_bytes([payload[4], payload[5], payload[6], payload[7]]);
    let yaw_rate_dps = f32::from_le_bytes([payload[8], payload[9], payload[10], payload[11]]);
    let thrust_raw = u16::from_le_bytes([payload[12], payload[13]]);
    if !roll_deg.is_finite() || !pitch_deg.is_finite() || !yaw_rate_dps.is_finite() {
        return None;
    }
    Some(RpytSetpoint {
        roll_deg,
        pitch_deg,
        yaw_rate_dps,
        thrust_raw,
    })
}

/// Map Crazyflie thrust `0..=65535` to `0..=100` duty percent.
pub fn thrust_raw_to_percent(raw: u16) -> u32 {
    if raw == 0 {
        return 0;
    }
    ((u32::from(raw) * 100 + 32_767) / 65_535).min(100)
}

/// Action decoded from Port 7 (`CRTP_PORT_SETPOINT_GENERIC`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GenericCommanderAction {
    /// Immediate disarm and motor cut (`stopType = 0` or `metaNotifySetpointsStop(0)`).
    Stop,
    /// Client announced setpoints will stop after `remain_ms`.
    NotifyStop { remain_ms: u32 },
}

pub fn decode_generic_commander(channel: u8, payload: &[u8]) -> Option<GenericCommanderAction> {
    match channel {
        0 => {
            if payload.first() == Some(&0) {
                Some(GenericCommanderAction::Stop)
            } else {
                None
            }
        }
        1 => {
            if payload.first() != Some(&0) {
                return None;
            }
            let remain_ms = if payload.len() >= 5 {
                u32::from_le_bytes([payload[1], payload[2], payload[3], payload[4]])
            } else {
                0
            };
            if remain_ms == 0 {
                Some(GenericCommanderAction::Stop)
            } else {
                Some(GenericCommanderAction::NotifyStop { remain_ms })
            }
        }
        _ => None,
    }
}

/// Wrap an angle in degrees into `(-180, 180]`.
fn wrap_deg(angle: f32) -> f32 {
    if !angle.is_finite() {
        return 0.0;
    }
    let mut wrapped = angle % 360.0;
    if wrapped > 180.0 {
        wrapped -= 360.0;
    } else if wrapped <= -180.0 {
        wrapped += 360.0;
    }
    wrapped
}

/// Result of feeding one RPYT packet into [`CommanderGuard`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum CommanderStep {
    /// Thrust lock is active (waiting for a zero-thrust packet).
    Locked,
    /// Unlocked and thrust is 0. If `radio_armed`, stop motors but stay armed.
    HoldZero { radio_armed: bool, yaw_deg: f32 },
    /// Non-zero thrust after unlock. Arm (with chirp) if `need_arm` is true.
    Drive {
        need_arm: bool,
        roll_deg: f32,
        pitch_deg: f32,
        yaw_deg: f32,
        thrust_pct: u32,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LinkLossCause {
    Timeout,
    StationDisconnected,
    NoPeer,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WatchdogAction {
    None,
    /// Radio was not armed, but commander packets stopped so USB failsafe can resume.
    SessionIdle,
    /// Radio was armed and link was lost — disarm and cut motors immediately.
    Disarm(LinkLossCause),
}

/// Stateful thrust-lock, yaw-rate integrator, and 500 ms link-loss watchdog.
pub struct CommanderGuard {
    thrust_locked: bool,
    radio_armed: bool,
    session_live: bool,
    yaw_setpoint_deg: f32,
    last_cmd_ms: Option<u64>,
    deadline_ms: Option<u64>,
    timeout_ms: u64,
}

impl CommanderGuard {
    pub fn new(timeout_ms: u64) -> Self {
        Self {
            thrust_locked: true,
            radio_armed: false,
            session_live: false,
            yaw_setpoint_deg: 0.0,
            last_cmd_ms: None,
            deadline_ms: None,
            timeout_ms: timeout_ms.max(50),
        }
    }

    pub fn is_radio_armed(&self) -> bool {
        self.radio_armed
    }

    pub fn is_session_live(&self) -> bool {
        self.session_live
    }

    #[cfg(test)]
    pub fn is_thrust_locked(&self) -> bool {
        self.thrust_locked
    }

    pub fn timeout_ms(&self) -> u64 {
        self.timeout_ms
    }

    /// Handle one decoded RPYT setpoint packet.
    pub fn on_rpyt(
        &mut self,
        sp: RpytSetpoint,
        now_ms: u64,
        current_yaw_deg: f32,
        max_tilt_deg: f32,
    ) -> CommanderStep {
        let dt_s = self
            .last_cmd_ms
            .map(|prev| now_ms.saturating_sub(prev) as f32 / 1000.0)
            .unwrap_or(0.0)
            .clamp(0.0, 0.2);
        self.last_cmd_ms = Some(now_ms);
        self.deadline_ms = Some(now_ms.saturating_add(self.timeout_ms));
        self.session_live = true;

        if sp.thrust_raw == 0 {
            self.thrust_locked = false;
            self.yaw_setpoint_deg = wrap_deg(current_yaw_deg);
            return CommanderStep::HoldZero {
                radio_armed: self.radio_armed,
                yaw_deg: self.yaw_setpoint_deg,
            };
        }

        if self.thrust_locked {
            return CommanderStep::Locked;
        }

        let thrust_pct = thrust_raw_to_percent(sp.thrust_raw);
        if thrust_pct == 0 {
            self.yaw_setpoint_deg = wrap_deg(current_yaw_deg);
            return CommanderStep::HoldZero {
                radio_armed: self.radio_armed,
                yaw_deg: self.yaw_setpoint_deg,
            };
        }

        let need_arm = !self.radio_armed;
        if need_arm {
            self.yaw_setpoint_deg = wrap_deg(current_yaw_deg);
        } else {
            self.yaw_setpoint_deg = wrap_deg(self.yaw_setpoint_deg + sp.yaw_rate_dps * dt_s);
        }

        CommanderStep::Drive {
            need_arm,
            roll_deg: sp.roll_deg.clamp(-max_tilt_deg, max_tilt_deg),
            pitch_deg: sp.pitch_deg.clamp(-max_tilt_deg, max_tilt_deg),
            yaw_deg: self.yaw_setpoint_deg,
            thrust_pct,
        }
    }

    /// Call after `MotorGate::arm()` and `AttitudeService::ensure_on()` succeed.
    /// Refreshes the watchdog deadline so the M1–M4 arm chirp does not trip it.
    pub fn on_arm_completed(&mut self, now_ms: u64, current_yaw_deg: f32) {
        self.radio_armed = true;
        self.session_live = true;
        self.yaw_setpoint_deg = wrap_deg(current_yaw_deg);
        self.last_cmd_ms = Some(now_ms);
        self.deadline_ms = Some(now_ms.saturating_add(self.timeout_ms));
    }

    /// Explicit remote stop (`stopType` or `notifySetpointsStop(0)`).
    pub fn on_explicit_stop(&mut self) {
        self.radio_armed = false;
        self.session_live = false;
        self.thrust_locked = true;
        self.last_cmd_ms = None;
        self.deadline_ms = None;
    }

    /// Shorten remaining watchdog window on `metaNotifySetpointsStop(remain_ms)`.
    pub fn on_notify_stop(&mut self, now_ms: u64, remain_ms: u32) {
        let next = now_ms.saturating_add(u64::from(remain_ms));
        self.deadline_ms = Some(match self.deadline_ms {
            Some(cur) => cur.min(next),
            None => next,
        });
    }

    /// Sync when `MotorGate` was disarmed externally (serial `disarm`, battery, stabilizer).
    /// Re-locks thrust so the next non-zero RPYT packet cannot bypass the disarm.
    pub fn on_external_disarm(&mut self) {
        if self.radio_armed {
            self.radio_armed = false;
            self.thrust_locked = true;
        }
    }

    /// Poll watchdog. Must be called periodically (e.g. every 10 ms).
    pub fn check_watchdog(
        &mut self,
        now_ms: u64,
        sta_disconnected: bool,
        has_peer: bool,
    ) -> WatchdogAction {
        if self.radio_armed {
            if sta_disconnected {
                self.on_explicit_stop();
                return WatchdogAction::Disarm(LinkLossCause::StationDisconnected);
            }
            if !has_peer {
                self.on_explicit_stop();
                return WatchdogAction::Disarm(LinkLossCause::NoPeer);
            }
            if let Some(deadline) = self.deadline_ms {
                if now_ms >= deadline {
                    self.on_explicit_stop();
                    return WatchdogAction::Disarm(LinkLossCause::Timeout);
                }
            }
            return WatchdogAction::None;
        }

        if self.session_live {
            let expired = self
                .deadline_ms
                .map(|deadline| now_ms >= deadline)
                .unwrap_or(false);
            if sta_disconnected || !has_peer || expired {
                self.session_live = false;
                self.thrust_locked = true;
                self.last_cmd_ms = None;
                self.deadline_ms = None;
                return WatchdogAction::SessionIdle;
            }
        }

        WatchdogAction::None
    }
}

/// Static description of a CRTP parameter TOC entry.
#[derive(Clone, Copy, Debug)]
pub struct ParamDesc {
    pub group: &'static str,
    pub name: &'static str,
    pub ptype: u8,
}

/// Static description of a CRTP log TOC entry.
#[derive(Clone, Copy, Debug)]
pub struct LogDesc {
    pub group: &'static str,
    pub name: &'static str,
    pub ltype: u8,
}

/// Parameter TOC exposed over Port 2 (24 entries).
pub const PARAM_TOC: &[ParamDesc] = &[
    ParamDesc {
        group: "pid_attitude",
        name: "roll_kp",
        ptype: PARAM_FLOAT,
    },
    ParamDesc {
        group: "pid_attitude",
        name: "roll_ki",
        ptype: PARAM_FLOAT,
    },
    ParamDesc {
        group: "pid_attitude",
        name: "roll_kd",
        ptype: PARAM_FLOAT,
    },
    ParamDesc {
        group: "pid_attitude",
        name: "pitch_kp",
        ptype: PARAM_FLOAT,
    },
    ParamDesc {
        group: "pid_attitude",
        name: "pitch_ki",
        ptype: PARAM_FLOAT,
    },
    ParamDesc {
        group: "pid_attitude",
        name: "pitch_kd",
        ptype: PARAM_FLOAT,
    },
    ParamDesc {
        group: "pid_attitude",
        name: "yaw_kp",
        ptype: PARAM_FLOAT,
    },
    ParamDesc {
        group: "pid_attitude",
        name: "yaw_ki",
        ptype: PARAM_FLOAT,
    },
    ParamDesc {
        group: "pid_attitude",
        name: "yaw_kd",
        ptype: PARAM_FLOAT,
    },
    ParamDesc {
        group: "pid_rate",
        name: "roll_kp",
        ptype: PARAM_FLOAT,
    },
    ParamDesc {
        group: "pid_rate",
        name: "roll_ki",
        ptype: PARAM_FLOAT,
    },
    ParamDesc {
        group: "pid_rate",
        name: "roll_kd",
        ptype: PARAM_FLOAT,
    },
    ParamDesc {
        group: "pid_rate",
        name: "pitch_kp",
        ptype: PARAM_FLOAT,
    },
    ParamDesc {
        group: "pid_rate",
        name: "pitch_ki",
        ptype: PARAM_FLOAT,
    },
    ParamDesc {
        group: "pid_rate",
        name: "pitch_kd",
        ptype: PARAM_FLOAT,
    },
    ParamDesc {
        group: "pid_rate",
        name: "yaw_kp",
        ptype: PARAM_FLOAT,
    },
    ParamDesc {
        group: "pid_rate",
        name: "yaw_ki",
        ptype: PARAM_FLOAT,
    },
    ParamDesc {
        group: "pid_rate",
        name: "yaw_kd",
        ptype: PARAM_FLOAT,
    },
    ParamDesc {
        group: "flightmode",
        name: "stabModeRoll",
        ptype: PARAM_UINT8,
    },
    ParamDesc {
        group: "flightmode",
        name: "stabModePitch",
        ptype: PARAM_UINT8,
    },
    ParamDesc {
        group: "flightmode",
        name: "stabModeYaw",
        ptype: PARAM_UINT8,
    },
    ParamDesc {
        group: "pid_store",
        name: "save",
        ptype: PARAM_UINT8,
    },
    ParamDesc {
        group: "pid_store",
        name: "restore",
        ptype: PARAM_UINT8,
    },
    ParamDesc {
        group: "pid_store",
        name: "factory",
        ptype: PARAM_UINT8,
    },
];

/// Log TOC exposed over Port 5 (18 entries).
pub const LOG_TOC: &[LogDesc] = &[
    LogDesc {
        group: "stabilizer",
        name: "roll",
        ltype: LOG_FLOAT,
    },
    LogDesc {
        group: "stabilizer",
        name: "pitch",
        ltype: LOG_FLOAT,
    },
    LogDesc {
        group: "stabilizer",
        name: "yaw",
        ltype: LOG_FLOAT,
    },
    LogDesc {
        group: "stabilizer",
        name: "thrust",
        ltype: LOG_FLOAT,
    },
    LogDesc {
        group: "acc",
        name: "x",
        ltype: LOG_FLOAT,
    },
    LogDesc {
        group: "acc",
        name: "y",
        ltype: LOG_FLOAT,
    },
    LogDesc {
        group: "acc",
        name: "z",
        ltype: LOG_FLOAT,
    },
    LogDesc {
        group: "gyro",
        name: "x",
        ltype: LOG_FLOAT,
    },
    LogDesc {
        group: "gyro",
        name: "y",
        ltype: LOG_FLOAT,
    },
    LogDesc {
        group: "gyro",
        name: "z",
        ltype: LOG_FLOAT,
    },
    LogDesc {
        group: "imu",
        name: "temp",
        ltype: LOG_FLOAT,
    },
    LogDesc {
        group: "pm",
        name: "vbat",
        ltype: LOG_FLOAT,
    },
    LogDesc {
        group: "pm",
        name: "state",
        ltype: LOG_INT8,
    },
    LogDesc {
        group: "motor",
        name: "m1",
        ltype: LOG_UINT32,
    },
    LogDesc {
        group: "motor",
        name: "m2",
        ltype: LOG_UINT32,
    },
    LogDesc {
        group: "motor",
        name: "m3",
        ltype: LOG_UINT32,
    },
    LogDesc {
        group: "motor",
        name: "m4",
        ltype: LOG_UINT32,
    },
    LogDesc {
        group: "sys",
        name: "armed",
        ltype: LOG_UINT8,
    },
];

pub fn param_toc_crc() -> u32 {
    let mut crc = 0xFFFF_FFFFu32;
    for entry in PARAM_TOC {
        crc = crc32_update(crc, &[entry.ptype]);
        crc = crc32_update(crc, entry.group.as_bytes());
        crc = crc32_update(crc, &[0]);
        crc = crc32_update(crc, entry.name.as_bytes());
        crc = crc32_update(crc, &[0]);
    }
    !crc
}

pub fn log_toc_crc() -> u32 {
    let mut crc = 0xFFFF_FFFFu32;
    for entry in LOG_TOC {
        crc = crc32_update(crc, &[entry.ltype]);
        crc = crc32_update(crc, entry.group.as_bytes());
        crc = crc32_update(crc, &[0]);
        crc = crc32_update(crc, entry.name.as_bytes());
        crc = crc32_update(crc, &[0]);
    }
    !crc
}

fn crc32_update(mut crc: u32, bytes: &[u8]) -> u32 {
    for &b in bytes {
        crc ^= u32::from(b);
        for _ in 0..8 {
            if (crc & 1) != 0 {
                crc = (crc >> 1) ^ 0xEDB8_8320;
            } else {
                crc >>= 1;
            }
        }
    }
    crc
}

/// Byte size of one CRTP log wire type.
pub fn log_type_size(log_type: u8) -> Option<usize> {
    match log_type & 0x0F {
        LOG_UINT8 | LOG_INT8 => Some(1),
        LOG_UINT16 | LOG_INT16 => Some(2),
        LOG_UINT32 | LOG_INT32 | LOG_FLOAT => Some(4),
        _ => None,
    }
}

/// Typed value returned by the firmware log reader for a [`LOG_TOC`] index.
#[derive(Clone, Copy, Debug)]
pub enum LogValue {
    Float(f32),
    U32(u32),
    U8(u8),
    I8(i8),
}

impl LogValue {
    fn as_f32(self) -> f32 {
        match self {
            Self::Float(v) => v,
            Self::U32(v) => v as f32,
            Self::U8(v) => f32::from(v),
            Self::I8(v) => f32::from(v),
        }
    }

    fn as_i32(self) -> i32 {
        match self {
            Self::Float(v) => v as i32,
            Self::U32(v) => v as i32,
            Self::U8(v) => i32::from(v),
            Self::I8(v) => i32::from(v),
        }
    }

    fn as_u32(self) -> u32 {
        match self {
            Self::Float(v) => v.max(0.0) as u32,
            Self::U32(v) => v,
            Self::U8(v) => u32::from(v),
            Self::I8(v) => v.max(0) as u32,
        }
    }

    pub fn append_as(self, log_type: u8, pkt: &mut CrtpPacket) -> bool {
        match log_type & 0x0F {
            LOG_UINT8 => pkt.push_u8(self.as_u32().min(u32::from(u8::MAX)) as u8),
            LOG_INT8 => pkt
                .push_u8((self.as_i32().clamp(i32::from(i8::MIN), i32::from(i8::MAX)) as i8) as u8),
            LOG_UINT16 => pkt.push(&(self.as_u32().min(u32::from(u16::MAX)) as u16).to_le_bytes()),
            LOG_INT16 => pkt.push(
                &(self
                    .as_i32()
                    .clamp(i32::from(i16::MIN), i32::from(i16::MAX)) as i16)
                    .to_le_bytes(),
            ),
            LOG_UINT32 => pkt.push(&self.as_u32().to_le_bytes()),
            LOG_INT32 => pkt.push(&self.as_i32().to_le_bytes()),
            LOG_FLOAT => pkt.push(&self.as_f32().to_le_bytes()),
            _ => false,
        }
    }
}

#[derive(Clone, Copy, Debug)]
struct LogOp {
    var_id: u16,
    log_type: u8,
}

#[derive(Clone, Debug)]
struct LogBlock {
    id: u8,
    ops: Vec<LogOp>,
    payload_len: usize,
    running: bool,
    period_ms: u64,
    next_due_ms: u64,
}

/// Manages CRTP Port 5 dynamic log blocks (V1 and V2).
pub struct LogEngine {
    blocks: Vec<LogBlock>,
    total_ops: usize,
}

impl LogEngine {
    pub fn new() -> Self {
        Self {
            blocks: Vec::new(),
            total_ops: 0,
        }
    }

    pub fn reset(&mut self) {
        self.blocks.clear();
        self.total_ops = 0;
    }

    /// Handle a Port 5 Channel 0 (TOC) request.
    pub fn handle_toc(payload: &[u8]) -> Option<CrtpPacket> {
        let cmd = *payload.first()?;
        let count = LOG_TOC.len() as u16;
        let crc = log_toc_crc();
        let mut reply = CrtpPacket::new(PORT_LOG, LOG_CH_TOC);
        match cmd {
            TOC_CMD_GET_INFO => {
                reply.push_u8(TOC_CMD_GET_INFO);
                reply.push_u8(count.min(255) as u8);
                reply.push(&crc.to_le_bytes());
                reply.push_u8(LOG_MAX_BLOCKS as u8);
                reply.push_u8(LOG_MAX_OPS as u8);
                Some(reply)
            }
            TOC_CMD_GET_ITEM => {
                let id = *payload.get(1).unwrap_or(&0) as usize;
                reply.push_u8(TOC_CMD_GET_ITEM);
                if let Some(entry) = LOG_TOC.get(id) {
                    reply.push_u8(id as u8);
                    reply.push_u8(entry.ltype);
                    reply.push_cstr(entry.group);
                    reply.push_cstr(entry.name);
                }
                Some(reply)
            }
            TOC_CMD_GET_INFO_V2 => {
                reply.push_u8(TOC_CMD_GET_INFO_V2);
                reply.push(&count.to_le_bytes());
                reply.push(&crc.to_le_bytes());
                reply.push_u8(LOG_MAX_BLOCKS as u8);
                reply.push_u8(LOG_MAX_OPS as u8);
                Some(reply)
            }
            TOC_CMD_GET_ITEM_V2 => {
                if payload.len() < 3 {
                    return None;
                }
                let id = u16::from_le_bytes([payload[1], payload[2]]);
                reply.push_u8(TOC_CMD_GET_ITEM_V2);
                if let Some(entry) = LOG_TOC.get(id as usize) {
                    reply.push(&id.to_le_bytes());
                    reply.push_u8(entry.ltype);
                    reply.push_cstr(entry.group);
                    reply.push_cstr(entry.name);
                }
                Some(reply)
            }
            _ => None,
        }
    }

    /// Handle a Port 5 Channel 1 (CONTROL) request. Returns reply + optional one-shot block id.
    pub fn handle_control(&mut self, payload: &[u8], now_ms: u64) -> (CrtpPacket, Option<u8>) {
        let cmd = payload.first().copied().unwrap_or(0xFF);
        let block_id = payload.get(1).copied().unwrap_or(0);
        let mut oneshot = None;

        let err = match cmd {
            LOG_CTRL_CREATE_BLOCK => {
                let ops = parse_ops_v1(&payload[2.min(payload.len())..]);
                self.create_block(block_id, &ops)
            }
            LOG_CTRL_APPEND_BLOCK => {
                let ops = parse_ops_v1(&payload[2.min(payload.len())..]);
                self.append_block(block_id, &ops)
            }
            LOG_CTRL_CREATE_BLOCK_V2 => {
                let ops = parse_ops_v2(&payload[2.min(payload.len())..]);
                self.create_block(block_id, &ops)
            }
            LOG_CTRL_APPEND_BLOCK_V2 => {
                let ops = parse_ops_v2(&payload[2.min(payload.len())..]);
                self.append_block(block_id, &ops)
            }
            LOG_CTRL_DELETE_BLOCK => self.delete_block(block_id),
            LOG_CTRL_START_BLOCK => {
                let period_10ms = payload.get(2).copied().unwrap_or(0);
                let period_ms = u64::from(period_10ms) * 10;
                if period_ms == 0 {
                    if self.blocks.iter().any(|b| b.id == block_id) {
                        oneshot = Some(block_id);
                        ERR_OK
                    } else {
                        ERR_ENOENT
                    }
                } else {
                    self.start_block(block_id, period_ms, now_ms)
                }
            }
            LOG_CTRL_STOP_BLOCK => self.stop_block(block_id),
            LOG_CTRL_RESET => {
                self.reset();
                ERR_OK
            }
            _ => ERR_ENOEXEC,
        };

        let mut reply = CrtpPacket::new(PORT_LOG, LOG_CH_CONTROL);
        reply.push_u8(cmd);
        reply.push_u8(block_id);
        reply.push_u8(err);
        (reply, oneshot)
    }

    /// Build one log data packet for `block_id`.
    pub fn build_block_packet<F>(
        &self,
        block_id: u8,
        now_ms: u64,
        mut read_var: F,
    ) -> Option<CrtpPacket>
    where
        F: FnMut(u16) -> Option<LogValue>,
    {
        let block = self.blocks.iter().find(|b| b.id == block_id)?;
        Some(encode_block_packet(block, now_ms, &mut read_var))
    }

    /// Emit packets for all running blocks due at or before `now_ms`.
    pub fn poll_due<F>(&mut self, now_ms: u64, mut read_var: F) -> Vec<CrtpPacket>
    where
        F: FnMut(u16) -> Option<LogValue>,
    {
        let mut out = Vec::new();
        for block in &mut self.blocks {
            if !block.running || now_ms < block.next_due_ms {
                continue;
            }
            out.push(encode_block_packet(block, now_ms, &mut read_var));
            block.next_due_ms = now_ms.saturating_add(block.period_ms);
        }
        out
    }

    fn create_block(&mut self, id: u8, ops: &[LogOp]) -> u8 {
        if self.blocks.iter().any(|b| b.id == id) {
            return ERR_EEXIST;
        }
        if self.blocks.len() >= LOG_MAX_BLOCKS {
            return ERR_ENOMEM;
        }
        self.blocks.push(LogBlock {
            id,
            ops: Vec::new(),
            payload_len: 0,
            running: false,
            period_ms: 1000,
            next_due_ms: 0,
        });
        let err = self.append_block(id, ops);
        if err != ERR_OK {
            let _ = self.delete_block(id);
        }
        err
    }

    fn append_block(&mut self, id: u8, ops: &[LogOp]) -> u8 {
        let Some(idx) = self.blocks.iter().position(|b| b.id == id) else {
            return ERR_ENOENT;
        };
        for &op in ops {
            let Some(size) = log_type_size(op.log_type) else {
                return ERR_EINVAL;
            };
            if self.blocks[idx].payload_len + size > LOG_MAX_PAYLOAD {
                return ERR_E2BIG;
            }
            if self.total_ops >= LOG_MAX_OPS {
                return ERR_ENOMEM;
            }
            if (op.var_id as usize) >= LOG_TOC.len() {
                return ERR_ENOENT;
            }
            self.blocks[idx].ops.push(op);
            self.blocks[idx].payload_len += size;
            self.total_ops += 1;
        }
        ERR_OK
    }

    fn delete_block(&mut self, id: u8) -> u8 {
        let Some(idx) = self.blocks.iter().position(|b| b.id == id) else {
            return ERR_ENOENT;
        };
        let removed = self.blocks.remove(idx);
        self.total_ops = self.total_ops.saturating_sub(removed.ops.len());
        ERR_OK
    }

    fn start_block(&mut self, id: u8, period_ms: u64, now_ms: u64) -> u8 {
        let Some(block) = self.blocks.iter_mut().find(|b| b.id == id) else {
            return ERR_ENOENT;
        };
        block.period_ms = period_ms.max(10);
        block.running = true;
        block.next_due_ms = now_ms;
        ERR_OK
    }

    fn stop_block(&mut self, id: u8) -> u8 {
        let Some(block) = self.blocks.iter_mut().find(|b| b.id == id) else {
            return ERR_ENOENT;
        };
        block.running = false;
        ERR_OK
    }
}

fn parse_ops_v1(bytes: &[u8]) -> Vec<LogOp> {
    bytes
        .chunks_exact(2)
        .map(|chunk| LogOp {
            log_type: chunk[0] & 0x0F,
            var_id: u16::from(chunk[1]),
        })
        .collect()
}

fn parse_ops_v2(bytes: &[u8]) -> Vec<LogOp> {
    bytes
        .chunks_exact(3)
        .map(|chunk| LogOp {
            log_type: chunk[0] & 0x0F,
            var_id: u16::from_le_bytes([chunk[1], chunk[2]]),
        })
        .collect()
}

fn encode_block_packet<F>(block: &LogBlock, now_ms: u64, read_var: &mut F) -> CrtpPacket
where
    F: FnMut(u16) -> Option<LogValue>,
{
    let mut pkt = CrtpPacket::new(PORT_LOG, LOG_CH_DATA);
    pkt.push_u8(block.id);
    pkt.push_u8((now_ms & 0xFF) as u8);
    pkt.push_u8(((now_ms >> 8) & 0xFF) as u8);
    pkt.push_u8(((now_ms >> 16) & 0xFF) as u8);
    for op in &block.ops {
        let val = read_var(op.var_id).unwrap_or(LogValue::Float(0.0));
        if !val.append_as(op.log_type, &mut pkt) {
            break;
        }
    }
    pkt
}

/// Handle Port 15 (`CRTP_PORT_LINK`) packets.
pub fn handle_link_packet(pkt: &CrtpPacket) -> Option<CrtpPacket> {
    match pkt.channel() {
        LINK_CH_ECHO => Some(pkt.clone()),
        LINK_CH_SOURCE => {
            let mut reply = CrtpPacket::new(PORT_LINK, LINK_CH_SOURCE);
            reply.len = CRTP_MAX_DATA_SIZE;
            let text = b"Bitcraze Crazyflie";
            reply.data[..text.len()].copy_from_slice(text);
            Some(reply)
        }
        LINK_CH_SINK => None,
        _ => None,
    }
}

/// Handle Port 13 (`CRTP_PORT_PLATFORM`) packets.
pub fn handle_platform_packet(pkt: &CrtpPacket) -> Option<CrtpPacket> {
    match pkt.channel() {
        PLATFORM_CH_COMMAND => Some(pkt.clone()),
        PLATFORM_CH_VERSION => {
            let cmd = *pkt.payload().first()?;
            let mut reply = CrtpPacket::new(PORT_PLATFORM, PLATFORM_CH_VERSION);
            reply.push_u8(cmd);
            match cmd {
                VERSION_GET_PROTOCOL => {
                    reply.push(&PROTOCOL_VERSION.to_le_bytes());
                    Some(reply)
                }
                VERSION_GET_FIRMWARE => {
                    reply.push(b"esp-drone-rs");
                    Some(reply)
                }
                VERSION_GET_DEVICE_TYPE => {
                    reply.push(b"ESP-Drone");
                    Some(reply)
                }
                _ => None,
            }
        }
        _ => None,
    }
}

/// Handle Port 4 (`CRTP_PORT_MEM`) packets — empty memory TOC.
pub fn handle_mem_packet(pkt: &CrtpPacket) -> Option<CrtpPacket> {
    if pkt.channel() != MEM_CH_SETTINGS {
        return None;
    }
    let cmd = *pkt.payload().first()?;
    let mut reply = CrtpPacket::new(PORT_MEM, MEM_CH_SETTINGS);
    match cmd {
        MEM_CMD_GET_NBR => {
            reply.push_u8(MEM_CMD_GET_NBR);
            reply.push_u8(0);
            Some(reply)
        }
        MEM_CMD_GET_INFO => {
            let mem_id = *pkt.payload().get(1).unwrap_or(&0);
            reply.push_u8(MEM_CMD_GET_INFO);
            reply.push_u8(mem_id);
            Some(reply)
        }
        _ => None,
    }
}

/// Build a Port 2 Channel 0 (Param TOC) reply and report whether V2 was selected.
pub fn handle_param_toc(payload: &[u8], use_v2: &mut bool) -> Option<CrtpPacket> {
    let cmd = *payload.first()?;
    let count = PARAM_TOC.len() as u16;
    let crc = param_toc_crc();
    let mut reply = CrtpPacket::new(PORT_PARAM, PARAM_CH_TOC);
    match cmd {
        TOC_CMD_GET_INFO => {
            *use_v2 = false;
            reply.push_u8(TOC_CMD_GET_INFO);
            reply.push_u8(count.min(255) as u8);
            reply.push(&crc.to_le_bytes());
            Some(reply)
        }
        TOC_CMD_GET_ITEM => {
            let id = *payload.get(1).unwrap_or(&0) as usize;
            reply.push_u8(TOC_CMD_GET_ITEM);
            if let Some(entry) = PARAM_TOC.get(id) {
                reply.push_u8(id as u8);
                reply.push_u8(entry.ptype);
                reply.push_cstr(entry.group);
                reply.push_cstr(entry.name);
            }
            Some(reply)
        }
        TOC_CMD_GET_INFO_V2 => {
            *use_v2 = true;
            reply.push_u8(TOC_CMD_GET_INFO_V2);
            reply.push(&count.to_le_bytes());
            reply.push(&crc.to_le_bytes());
            Some(reply)
        }
        TOC_CMD_GET_ITEM_V2 => {
            if payload.len() < 3 {
                return None;
            }
            *use_v2 = true;
            let id = u16::from_le_bytes([payload[1], payload[2]]);
            reply.push_u8(TOC_CMD_GET_ITEM_V2);
            if let Some(entry) = PARAM_TOC.get(id as usize) {
                reply.push(&id.to_le_bytes());
                reply.push_u8(entry.ptype);
                reply.push_cstr(entry.group);
                reply.push_cstr(entry.name);
            }
            Some(reply)
        }
        _ => None,
    }
}

/// Find a parameter index by `(group, name)`.
pub fn find_param_id(group: &str, name: &str) -> Option<u16> {
    PARAM_TOC
        .iter()
        .position(|p| p.group == group && p.name == name)
        .map(|i| i as u16)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn udp_checksum_roundtrip_and_rejection() {
        let mut pkt = CrtpPacket::new(PORT_PLATFORM, PLATFORM_CH_VERSION);
        pkt.push_u8(VERSION_GET_PROTOCOL);
        let mut buf = [0u8; UDP_MAX_PACKET_SIZE];
        let n = pkt.to_udp(&mut buf);
        assert_eq!(n, 3);
        assert_eq!(buf[0], crtp_header(PORT_PLATFORM, PLATFORM_CH_VERSION));
        assert_eq!(buf[1], 0);
        assert_eq!(buf[2], buf[0].wrapping_add(buf[1]));

        let decoded = CrtpPacket::from_udp(&buf[..n]).expect("valid checksum");
        assert_eq!(decoded, pkt);

        // Corrupt checksum
        buf[n - 1] ^= 0x01;
        assert!(CrtpPacket::from_udp(&buf[..n]).is_none());

        // Too short
        assert!(CrtpPacket::from_udp(&[0x30]).is_none());
    }

    #[test]
    fn decode_rpyt_and_thrust_mapping() {
        let mut payload = [0u8; 14];
        payload[0..4].copy_from_slice(&12.5f32.to_le_bytes());
        payload[4..8].copy_from_slice(&(-7.25f32).to_le_bytes());
        payload[8..12].copy_from_slice(&45.0f32.to_le_bytes());
        payload[12..14].copy_from_slice(&32768u16.to_le_bytes());

        let sp = decode_rpyt(&payload).expect("valid rpyt");
        assert!((sp.roll_deg - 12.5).abs() < 1e-5);
        assert!((sp.pitch_deg + 7.25).abs() < 1e-5);
        assert!((sp.yaw_rate_dps - 45.0).abs() < 1e-5);
        assert_eq!(sp.thrust_raw, 32768);
        assert_eq!(thrust_raw_to_percent(0), 0);
        assert_eq!(thrust_raw_to_percent(655), 1);
        assert_eq!(thrust_raw_to_percent(32768), 50);
        assert_eq!(thrust_raw_to_percent(65535), 100);

        // Reject NaN
        payload[0..4].copy_from_slice(&f32::NAN.to_le_bytes());
        assert!(decode_rpyt(&payload).is_none());
    }

    #[test]
    fn commander_thrust_lock_arm_and_yaw_integration() {
        let mut guard = CommanderGuard::new(500);
        assert!(guard.is_thrust_locked());

        // Non-zero thrust while locked is ignored
        let step = guard.on_rpyt(
            RpytSetpoint {
                roll_deg: 5.0,
                pitch_deg: 0.0,
                yaw_rate_dps: 0.0,
                thrust_raw: 20_000,
            },
            100,
            10.0,
            30.0,
        );
        assert_eq!(step, CommanderStep::Locked);
        assert!(!guard.is_radio_armed());

        // Zero thrust unlocks
        let step = guard.on_rpyt(
            RpytSetpoint {
                roll_deg: 0.0,
                pitch_deg: 0.0,
                yaw_rate_dps: 0.0,
                thrust_raw: 0,
            },
            120,
            15.0,
            30.0,
        );
        assert_eq!(
            step,
            CommanderStep::HoldZero {
                radio_armed: false,
                yaw_deg: 15.0
            }
        );
        assert!(!guard.is_thrust_locked());

        // First non-zero thrust after unlock requests arming and clamps tilt ±30
        let step = guard.on_rpyt(
            RpytSetpoint {
                roll_deg: 45.0,
                pitch_deg: -50.0,
                yaw_rate_dps: 90.0,
                thrust_raw: 13_107,
            },
            140,
            15.0,
            30.0,
        );
        assert_eq!(
            step,
            CommanderStep::Drive {
                need_arm: true,
                roll_deg: 30.0,
                pitch_deg: -30.0,
                yaw_deg: 15.0,
                thrust_pct: 20,
            }
        );

        guard.on_arm_completed(740, 15.0);
        assert!(guard.is_radio_armed());

        // Next packet 100 ms later integrates yaw_rate_dps = 90 °/s → +9°
        let step = guard.on_rpyt(
            RpytSetpoint {
                roll_deg: 0.0,
                pitch_deg: 0.0,
                yaw_rate_dps: 90.0,
                thrust_raw: 13_107,
            },
            840,
            15.0,
            30.0,
        );
        assert_eq!(
            step,
            CommanderStep::Drive {
                need_arm: false,
                roll_deg: 0.0,
                pitch_deg: 0.0,
                yaw_deg: 24.0,
                thrust_pct: 20,
            }
        );
    }

    #[test]
    fn watchdog_triggers_on_timeout_disconnect_and_external_disarm() {
        let mut guard = CommanderGuard::new(500);
        guard.on_rpyt(
            RpytSetpoint {
                roll_deg: 0.0,
                pitch_deg: 0.0,
                yaw_rate_dps: 0.0,
                thrust_raw: 0,
            },
            1000,
            0.0,
            30.0,
        );
        guard.on_arm_completed(1000, 0.0);

        assert_eq!(
            guard.check_watchdog(1499, false, true),
            WatchdogAction::None
        );
        assert_eq!(
            guard.check_watchdog(1500, false, true),
            WatchdogAction::Disarm(LinkLossCause::Timeout)
        );
        assert!(!guard.is_radio_armed());
        assert!(guard.is_thrust_locked());

        // Station disconnect disarms immediately
        guard.on_arm_completed(2000, 0.0);
        assert_eq!(
            guard.check_watchdog(2010, true, true),
            WatchdogAction::Disarm(LinkLossCause::StationDisconnected)
        );

        // External disarm (e.g. serial `disarm`) re-locks thrust
        guard.on_arm_completed(3000, 0.0);
        guard.on_external_disarm();
        assert!(!guard.is_radio_armed());
        assert!(guard.is_thrust_locked());
    }

    #[test]
    fn generic_stop_packets_decode() {
        assert_eq!(
            decode_generic_commander(0, &[0]),
            Some(GenericCommanderAction::Stop)
        );
        assert_eq!(
            decode_generic_commander(1, &[0, 0, 0, 0, 0]),
            Some(GenericCommanderAction::Stop)
        );
        assert_eq!(
            decode_generic_commander(1, &[0, 100, 0, 0, 0]),
            Some(GenericCommanderAction::NotifyStop { remain_ms: 100 })
        );
    }

    #[test]
    fn log_engine_create_start_and_poll() {
        let mut engine = LogEngine::new();
        // Create V2 block 1 with stabilizer.roll (id 0, float) and motor.m1 (id 13, u8)
        let create = [
            LOG_CTRL_CREATE_BLOCK_V2,
            1,
            LOG_FLOAT,
            0,
            0,
            LOG_UINT8,
            13,
            0,
        ];
        let (reply, _) = engine.handle_control(&create, 0);
        assert_eq!(reply.payload(), &[LOG_CTRL_CREATE_BLOCK_V2, 1, ERR_OK]);

        // Start at 40 ms (4 * 10 ms)
        let (reply, _) = engine.handle_control(&[LOG_CTRL_START_BLOCK, 1, 4], 100);
        assert_eq!(reply.payload(), &[LOG_CTRL_START_BLOCK, 1, ERR_OK]);

        let pkts = engine.poll_due(100, |id| match id {
            0 => Some(LogValue::Float(12.5)),
            13 => Some(LogValue::U32(42)),
            _ => None,
        });
        assert_eq!(pkts.len(), 1);
        let p = &pkts[0];
        assert_eq!(p.port(), PORT_LOG);
        assert_eq!(p.channel(), LOG_CH_DATA);
        assert_eq!(p.payload()[0], 1); // block id
        assert_eq!(p.payload().len(), 4 + 4 + 1);
        let roll = f32::from_le_bytes(p.payload()[4..8].try_into().unwrap());
        assert!((roll - 12.5).abs() < 1e-5);
        assert_eq!(p.payload()[8], 42);

        // Not due yet at 139 ms, due again at 140 ms
        assert!(engine.poll_due(139, |_| None).is_empty());
        assert_eq!(engine.poll_due(140, |_| Some(LogValue::U8(0))).len(), 1);
    }

    #[test]
    fn toc_entries_fit_crtp_mtu() {
        let mut use_v2 = false;
        for id in 0..PARAM_TOC.len() as u16 {
            let req = [TOC_CMD_GET_ITEM_V2, (id & 0xFF) as u8, (id >> 8) as u8];
            let reply = handle_param_toc(&req, &mut use_v2).expect("param toc reply");
            assert!(reply.len <= CRTP_MAX_DATA_SIZE);
        }
        for id in 0..LOG_TOC.len() as u16 {
            let req = [TOC_CMD_GET_ITEM_V2, (id & 0xFF) as u8, (id >> 8) as u8];
            let reply = LogEngine::handle_toc(&req).expect("log toc reply");
            assert!(reply.len <= CRTP_MAX_DATA_SIZE);
        }
    }
}
