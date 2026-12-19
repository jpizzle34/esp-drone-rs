//! Core 0 WiFi/CRTP radio task — commander, watchdog failsafe, param/log telemetry.
//!
//! Runs on [`RADIO_CORE`] (Core 0) alongside WiFi, serial, USB failsafe, and
//! battery so the Core 1 IMU + 250 Hz stabilizer loop stays isolated.

use std::sync::Arc;
use std::thread::{self, JoinHandle};
use std::time::Instant;

use esp_idf_hal::modem::Modem;
use esp_idf_svc::eventloop::EspSystemEventLoop;
use esp_idf_svc::nvs::EspDefaultNvsPartition;

use crate::board::{ActiveBoard, BoardProfile};
use crate::drivers::power::{BatteryService, PackState};
use crate::flight::{AttitudeService, PidAxis, PidTerm, MAX_TILT_DEG};
use crate::safety::{log_here, pin_next_thread, DisarmReason, MotorGate, RadioHold, RADIO_CORE};
use crate::sensors::ImuService;

use super::crtp::{
    decode_generic_commander, decode_rpyt, find_param_id, handle_link_packet, handle_mem_packet,
    handle_param_toc, handle_platform_packet, CommanderGuard, CommanderStep, CrtpPacket,
    GenericCommanderAction, LinkLossCause, LogEngine, LogValue, WatchdogAction,
    COMMANDER_WATCHDOG_MS, ERR_EINVAL, ERR_ENOENT, ERR_OK, LOG_CH_CONTROL, LOG_CH_TOC,
    PARAM_CH_MISC, PARAM_CH_READ, PARAM_CH_TOC, PARAM_CH_WRITE, PARAM_FLOAT, PARAM_MISC_SETBYNAME,
    PARAM_TOC, PARAM_UINT8, PORT_LINK, PORT_LOG, PORT_MEM, PORT_PARAM, PORT_PLATFORM,
    PORT_SETPOINT, PORT_SETPOINT_GENERIC,
};
use super::wifi::WifiUdpLink;

/// Spawn the WiFi AP + CRTP radio task on Core 0.
///
/// WiFi init runs inside this call; if it returns `Err`, the caller logs a
/// warning and keeps serial bench mode running.
#[allow(clippy::too_many_arguments)]
pub fn spawn(
    modem: Modem<'static>,
    sysloop: EspSystemEventLoop,
    nvs: EspDefaultNvsPartition,
    gate: Arc<MotorGate>,
    imu: Option<ImuService>,
    attitude: AttitudeService,
    battery: BatteryService,
    radio_hold: RadioHold,
) -> anyhow::Result<JoinHandle<()>> {
    let link = WifiUdpLink::start(modem, sysloop, nvs)?;
    pin_next_thread(RADIO_CORE);
    let task = thread::Builder::new()
        .name("radio_crtp".into())
        .stack_size(12288)
        .spawn(move || {
            log_here("radio CRTP");
            run(link, gate, imu, attitude, battery, radio_hold);
        })
        .map_err(|err| anyhow::anyhow!("failed to spawn radio CRTP task: {err}"))?;
    Ok(task)
}

struct RadioParams {
    use_v2: bool,
    stab_mode_roll: u8,
    stab_mode_pitch: u8,
    stab_mode_yaw: u8,
}

impl RadioParams {
    fn new() -> Self {
        Self {
            use_v2: true,
            stab_mode_roll: 1,  // ANGLE
            stab_mode_pitch: 1, // ANGLE
            stab_mode_yaw: 0,   // RATE
        }
    }
}

fn run(
    mut link: WifiUdpLink,
    gate: Arc<MotorGate>,
    imu: Option<ImuService>,
    attitude: AttitudeService,
    battery: BatteryService,
    radio_hold: RadioHold,
) {
    let boot = Instant::now();
    let mut guard = CommanderGuard::new(COMMANDER_WATCHDOG_MS);
    let mut logs = LogEngine::new();
    let mut params = RadioParams::new();

    log::info!(
        "Radio CRTP ready on {} — commander watchdog {} ms, thrust locked until zero packet",
        link.ssid(),
        guard.timeout_ms()
    );

    let mut pending_arm: Option<PendingRadioArm> = None;

    loop {
        if let Some(pkt) = link.recv_crtp() {
            let now_ms = boot.elapsed().as_millis() as u64;
            dispatch_packet(
                &pkt,
                now_ms,
                &boot,
                &link,
                &gate,
                imu.as_ref(),
                &attitude,
                &battery,
                &radio_hold,
                &mut guard,
                &mut logs,
                &mut params,
                &mut pending_arm,
            );
        }

        let now_ms = boot.elapsed().as_millis() as u64;

        if let Some(err) = gate.take_arm_error() {
            pending_arm = None;
            if err != "arm cancelled" {
                log::error!("radio arm failed: {err}");
                guard.on_explicit_stop();
                radio_hold.set_active(false);
            }
        } else if let Some(pending) = pending_arm {
            if gate.is_armed() {
                pending_arm = None;
                finish_radio_arm(
                    pending,
                    &boot,
                    &gate,
                    imu.as_ref(),
                    &attitude,
                    &radio_hold,
                    &mut guard,
                );
            } else if !gate.is_arming() {
                pending_arm = None;
                log::error!("radio arm chirp ended without arming");
                guard.on_explicit_stop();
                radio_hold.set_active(false);
            }
        }

        // If serial, battery, or stabilizer disarmed externally, clear radio
        // armed state and re-lock thrust so the next RPYT cannot bypass disarm.
        if guard.is_radio_armed() && !gate.is_armed() {
            pending_arm = None;
            guard.on_external_disarm();
            log::info!("radio commander noted external disarm — thrust re-locked");
        }

        // Check WiFi station disconnect events and the 500 ms commander watchdog.
        let sta_left = link.stations().take_disconnect();
        let all_stations_gone = sta_left && link.stations().connected_count() == 0;
        if all_stations_gone {
            link.clear_peer();
            logs.reset();
        }

        match guard.check_watchdog(now_ms, all_stations_gone, link.has_peer()) {
            WatchdogAction::None => {}
            WatchdogAction::SessionIdle => {
                pending_arm = None;
                gate.cancel_arm();
                radio_hold.set_active(false);
                log::info!("radio commander session idle — USB failsafe re-enabled");
            }
            WatchdogAction::Disarm(cause) => {
                pending_arm = None;
                disarm_radio(&gate, &attitude, &radio_hold, cause);
            }
        }

        // Emit any due CRTP log telemetry blocks.
        if link.has_peer() {
            let due = logs.poll_due(now_ms, |var_id| {
                read_log_var(var_id, imu.as_ref(), &attitude, &battery, &gate)
            });
            for pkt in due {
                link.send_crtp(&pkt);
            }
        }
    }
}

#[derive(Clone, Copy)]
struct PendingRadioArm {
    roll_deg: f32,
    pitch_deg: f32,
    yaw_deg: f32,
    thrust_pct: u32,
}

#[allow(clippy::too_many_arguments)]
fn dispatch_packet(
    pkt: &CrtpPacket,
    now_ms: u64,
    boot: &Instant,
    link: &WifiUdpLink,
    gate: &Arc<MotorGate>,
    imu: Option<&ImuService>,
    attitude: &AttitudeService,
    battery: &BatteryService,
    radio_hold: &RadioHold,
    guard: &mut CommanderGuard,
    logs: &mut LogEngine,
    params: &mut RadioParams,
    pending_arm: &mut Option<PendingRadioArm>,
) {
    match pkt.port() {
        PORT_LINK => {
            if let Some(reply) = handle_link_packet(pkt) {
                link.send_crtp(&reply);
            }
        }
        PORT_PLATFORM => {
            if let Some(reply) = handle_platform_packet(pkt) {
                link.send_crtp(&reply);
            }
        }
        PORT_MEM => {
            if let Some(reply) = handle_mem_packet(pkt) {
                link.send_crtp(&reply);
            }
        }
        PORT_PARAM => {
            if let Some(reply) = handle_param_packet(pkt, attitude, params) {
                link.send_crtp(&reply);
            }
        }
        PORT_LOG => match pkt.channel() {
            LOG_CH_TOC => {
                if let Some(reply) = LogEngine::handle_toc(pkt.payload()) {
                    link.send_crtp(&reply);
                }
            }
            LOG_CH_CONTROL => {
                let (reply, oneshot) = logs.handle_control(pkt.payload(), now_ms);
                link.send_crtp(&reply);
                if let Some(block_id) = oneshot {
                    if let Some(data_pkt) = logs.build_block_packet(block_id, now_ms, |var_id| {
                        read_log_var(var_id, imu, attitude, battery, gate)
                    }) {
                        link.send_crtp(&data_pkt);
                    }
                }
            }
            _ => {}
        },
        PORT_SETPOINT if pkt.channel() == 0 => {
            handle_rpyt_commander(
                pkt.payload(),
                now_ms,
                boot,
                gate,
                imu,
                attitude,
                battery,
                radio_hold,
                guard,
                pending_arm,
            );
        }
        PORT_SETPOINT_GENERIC => {
            if let Some(action) = decode_generic_commander(pkt.channel(), pkt.payload()) {
                match action {
                    GenericCommanderAction::Stop => {
                        *pending_arm = None;
                        guard.on_explicit_stop();
                        radio_hold.set_active(false);
                        let was_on = attitude.is_enabled();
                        attitude.disable();
                        let _ = gate.disarm(DisarmReason::Stop);
                        log::info!("radio explicit stop packet received — disarmed");
                        if was_on {
                            println!("OK disarmed — radio stop, attitude mode off");
                        } else {
                            println!("OK disarmed — radio stop");
                        }
                    }
                    GenericCommanderAction::NotifyStop { remain_ms } => {
                        guard.on_notify_stop(now_ms, remain_ms);
                        log::info!("radio notifySetpointsStop ({remain_ms} ms)");
                    }
                }
            }
        }
        _ => {}
    }
}

#[allow(clippy::too_many_arguments)]
fn handle_rpyt_commander(
    payload: &[u8],
    now_ms: u64,
    boot: &Instant,
    gate: &Arc<MotorGate>,
    imu: Option<&ImuService>,
    attitude: &AttitudeService,
    battery: &BatteryService,
    radio_hold: &RadioHold,
    guard: &mut CommanderGuard,
    pending_arm: &mut Option<PendingRadioArm>,
) {
    let Some(sp) = decode_rpyt(payload) else {
        return;
    };
    let current_yaw = imu
        .and_then(|s| s.latest())
        .map(|s| s.attitude.yaw)
        .filter(|y| y.is_finite())
        .unwrap_or(0.0);

    match guard.on_rpyt(sp, now_ms, current_yaw, MAX_TILT_DEG) {
        CommanderStep::Locked => {
            radio_hold.set_active(guard.is_session_live());
        }
        CommanderStep::HoldZero {
            radio_armed,
            yaw_deg,
        } => {
            radio_hold.set_active(guard.is_session_live());
            if pending_arm.is_some() {
                // Thrust dropped during the chirp — stay disarmed until the
                // next non-zero packet, and do not finish a stale arm.
                *pending_arm = None;
                gate.cancel_arm();
            }
            if radio_armed && gate.is_armed() {
                if attitude.is_enabled() {
                    let _ = attitude.set_radio_target(0.0, 0.0, yaw_deg, 0);
                } else {
                    let _ = gate.stop_output();
                }
            }
        }
        CommanderStep::Drive {
            need_arm,
            roll_deg,
            pitch_deg,
            yaw_deg,
            thrust_pct,
        } => {
            radio_hold.set_active(true);
            if need_arm {
                if let Err(reason) = battery.blocks_arm() {
                    log::warn!("radio arm refused: {reason}");
                    *pending_arm = None;
                    gate.cancel_arm();
                    guard.on_explicit_stop();
                    radio_hold.set_active(false);
                    return;
                }
                if !attitude.imu_ready() {
                    log::warn!("radio arm refused: IMU not available");
                    *pending_arm = None;
                    gate.cancel_arm();
                    guard.on_explicit_stop();
                    radio_hold.set_active(false);
                    return;
                }
                *pending_arm = Some(PendingRadioArm {
                    roll_deg,
                    pitch_deg,
                    yaw_deg,
                    thrust_pct,
                });
                if !gate.is_armed() {
                    if !gate.is_arming() {
                        log::info!("radio commander arming (M1–M4 chirp)");
                    }
                    if let Err(err) = gate.begin_arm(ActiveBoard::motor_table()) {
                        log::error!("radio arm failed: {err}");
                        *pending_arm = None;
                        guard.on_explicit_stop();
                        radio_hold.set_active(false);
                        return;
                    }
                }
                if gate.is_armed() {
                    if let Some(pending) = pending_arm.take() {
                        finish_radio_arm(pending, boot, gate, imu, attitude, radio_hold, guard);
                    }
                }
            } else if gate.is_armed() {
                if !attitude.is_enabled() {
                    let _ = attitude.ensure_on(yaw_deg);
                }
                let _ = attitude.set_radio_target(roll_deg, pitch_deg, yaw_deg, thrust_pct);
            }
        }
    }
}

fn finish_radio_arm(
    pending: PendingRadioArm,
    boot: &Instant,
    gate: &Arc<MotorGate>,
    imu: Option<&ImuService>,
    attitude: &AttitudeService,
    radio_hold: &RadioHold,
    guard: &mut CommanderGuard,
) {
    println!("OK armed — radio commander");
    let post_yaw = imu
        .and_then(|s| s.latest())
        .map(|s| s.attitude.yaw)
        .filter(|y| y.is_finite())
        .unwrap_or(pending.yaw_deg);
    if let Err(err) = attitude.ensure_on(post_yaw) {
        log::error!("radio attitude enable failed: {err}");
        let _ = gate.disarm(DisarmReason::AttitudeFault);
        guard.on_explicit_stop();
        radio_hold.set_active(false);
        return;
    }
    let after_ms = boot.elapsed().as_millis() as u64;
    guard.on_arm_completed(after_ms, post_yaw);
    let _ = attitude.set_radio_target(
        pending.roll_deg,
        pending.pitch_deg,
        post_yaw,
        pending.thrust_pct,
    );
}

fn disarm_radio(
    gate: &Arc<MotorGate>,
    attitude: &AttitudeService,
    radio_hold: &RadioHold,
    cause: LinkLossCause,
) {
    radio_hold.set_active(false);
    let was_on = attitude.is_enabled();
    attitude.disable();
    let armed = gate.is_armed();
    if armed {
        let _ = gate.disarm(DisarmReason::LinkLost);
    }
    let desc = match cause {
        LinkLossCause::Timeout => "radio link lost (500 ms watchdog)",
        LinkLossCause::StationDisconnected => "WiFi client disconnected",
        LinkLossCause::NoPeer => "UDP peer lost",
    };
    log::warn!("radio watchdog fired ({cause:?}) — disarmed and cut motors");
    if armed || was_on {
        if was_on {
            println!("OK disarmed — {desc}, attitude mode off");
        } else {
            println!("OK disarmed — {desc}");
        }
    }
}

fn param_pid_mapping(id: u16) -> Option<(PidAxis, PidTerm)> {
    match id {
        0 => Some((PidAxis::Roll, PidTerm::Kp)),
        1 => Some((PidAxis::Roll, PidTerm::Ki)),
        2 => Some((PidAxis::Roll, PidTerm::Kd)),
        3 => Some((PidAxis::Pitch, PidTerm::Kp)),
        4 => Some((PidAxis::Pitch, PidTerm::Ki)),
        5 => Some((PidAxis::Pitch, PidTerm::Kd)),
        6 => Some((PidAxis::Yaw, PidTerm::Kp)),
        7 => Some((PidAxis::Yaw, PidTerm::Ki)),
        8 => Some((PidAxis::Yaw, PidTerm::Kd)),
        9 => Some((PidAxis::RollRate, PidTerm::Kp)),
        10 => Some((PidAxis::RollRate, PidTerm::Ki)),
        11 => Some((PidAxis::RollRate, PidTerm::Kd)),
        12 => Some((PidAxis::PitchRate, PidTerm::Kp)),
        13 => Some((PidAxis::PitchRate, PidTerm::Ki)),
        14 => Some((PidAxis::PitchRate, PidTerm::Kd)),
        15 => Some((PidAxis::YawRate, PidTerm::Kp)),
        16 => Some((PidAxis::YawRate, PidTerm::Ki)),
        17 => Some((PidAxis::YawRate, PidTerm::Kd)),
        _ => None,
    }
}

fn read_param_bytes(id: u16, attitude: &AttitudeService, params: &RadioParams) -> Option<Vec<u8>> {
    if let Some((axis, term)) = param_pid_mapping(id) {
        return Some(attitude.get_pid_term(axis, term).to_le_bytes().to_vec());
    }
    match id {
        18 => Some(vec![params.stab_mode_roll]),
        19 => Some(vec![params.stab_mode_pitch]),
        20 => Some(vec![params.stab_mode_yaw]),
        21 | 22 | 23 => Some(vec![0]),
        _ => None,
    }
}

fn write_param_bytes(
    id: u16,
    bytes: &[u8],
    attitude: &AttitudeService,
    params: &mut RadioParams,
) -> Result<Vec<u8>, u8> {
    if let Some((axis, term)) = param_pid_mapping(id) {
        if bytes.len() < 4 {
            return Err(ERR_EINVAL);
        }
        let val = f32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]);
        let stored = attitude
            .set_pid_term(axis, term, val)
            .map_err(|_| ERR_EINVAL)?;
        return Ok(stored.to_le_bytes().to_vec());
    }
    match id {
        18 => {
            let v = *bytes.first().ok_or(ERR_EINVAL)?;
            params.stab_mode_roll = v;
            Ok(vec![v])
        }
        19 => {
            let v = *bytes.first().ok_or(ERR_EINVAL)?;
            params.stab_mode_pitch = v;
            Ok(vec![v])
        }
        20 => {
            let v = *bytes.first().ok_or(ERR_EINVAL)?;
            params.stab_mode_yaw = v;
            Ok(vec![v])
        }
        21 => {
            let v = *bytes.first().ok_or(ERR_EINVAL)?;
            if v != 1 {
                return Err(ERR_EINVAL);
            }
            attitude.save_pid().map_err(|_| ERR_EINVAL)?;
            Ok(vec![0])
        }
        22 => {
            let v = *bytes.first().ok_or(ERR_EINVAL)?;
            if v != 1 {
                return Err(ERR_EINVAL);
            }
            attitude.reset_pid().map_err(|_| ERR_EINVAL)?;
            Ok(vec![0])
        }
        23 => {
            let v = *bytes.first().ok_or(ERR_EINVAL)?;
            if v != 1 {
                return Err(ERR_EINVAL);
            }
            attitude.factory_pid().map_err(|_| ERR_EINVAL)?;
            Ok(vec![0])
        }
        _ => Err(ERR_ENOENT),
    }
}

fn handle_param_packet(
    pkt: &CrtpPacket,
    attitude: &AttitudeService,
    params: &mut RadioParams,
) -> Option<CrtpPacket> {
    let payload = pkt.payload();
    match pkt.channel() {
        PARAM_CH_TOC => handle_param_toc(payload, &mut params.use_v2),
        PARAM_CH_READ => {
            let mut reply = CrtpPacket::new(PORT_PARAM, PARAM_CH_READ);
            if params.use_v2 {
                if payload.len() < 2 {
                    return None;
                }
                let id = u16::from_le_bytes([payload[0], payload[1]]);
                reply.push(&id.to_le_bytes());
                match read_param_bytes(id, attitude, params) {
                    Some(bytes) => {
                        reply.push_u8(ERR_OK);
                        reply.push(&bytes);
                    }
                    None => {
                        reply.push_u8(ERR_ENOENT);
                    }
                }
            } else {
                let id = *payload.first()?;
                match read_param_bytes(u16::from(id), attitude, params) {
                    Some(bytes) => {
                        reply.push_u8(id);
                        reply.push(&bytes);
                    }
                    None => {
                        reply.push_u8(0xFF);
                        reply.push_u8(id);
                        reply.push_u8(ERR_ENOENT);
                    }
                }
            }
            Some(reply)
        }
        PARAM_CH_WRITE => {
            let mut reply = CrtpPacket::new(PORT_PARAM, PARAM_CH_WRITE);
            if params.use_v2 {
                if payload.len() < 2 {
                    return None;
                }
                let id = u16::from_le_bytes([payload[0], payload[1]]);
                reply.push(&id.to_le_bytes());
                match write_param_bytes(id, &payload[2..], attitude, params) {
                    Ok(bytes) => {
                        reply.push(&bytes);
                    }
                    Err(code) => {
                        reply.push_u8(code);
                    }
                }
            } else {
                let id = *payload.first()?;
                match write_param_bytes(u16::from(id), &payload[1..], attitude, params) {
                    Ok(bytes) => {
                        reply.push_u8(id);
                        reply.push(&bytes);
                    }
                    Err(code) => {
                        reply.push_u8(0xFF);
                        reply.push_u8(id);
                        reply.push_u8(code);
                    }
                }
            }
            Some(reply)
        }
        PARAM_CH_MISC => {
            if payload.first() != Some(&PARAM_MISC_SETBYNAME) {
                return None;
            }
            let rest = &payload[1..];
            let g_end = rest.iter().position(|&b| b == 0)?;
            let group = core::str::from_utf8(&rest[..g_end]).ok()?;
            let after_g = &rest[g_end + 1..];
            let n_end = after_g.iter().position(|&b| b == 0)?;
            let name = core::str::from_utf8(&after_g[..n_end]).ok()?;
            let after_n = &after_g[n_end + 1..];
            let ptype = *after_n.first()?;
            let val_bytes = &after_n[1..];

            let err = match find_param_id(group, name) {
                None => ERR_ENOENT,
                Some(id) => {
                    let expected = PARAM_TOC[id as usize].ptype;
                    if ptype != expected || (ptype != PARAM_FLOAT && ptype != PARAM_UINT8) {
                        ERR_EINVAL
                    } else {
                        match write_param_bytes(id, val_bytes, attitude, params) {
                            Ok(_) => ERR_OK,
                            Err(code) => code,
                        }
                    }
                }
            };

            let mut reply = CrtpPacket::new(PORT_PARAM, PARAM_CH_MISC);
            reply.push_u8(PARAM_MISC_SETBYNAME);
            reply.push_cstr(group);
            reply.push_cstr(name);
            reply.push_u8(err);
            Some(reply)
        }
        _ => None,
    }
}

fn read_log_var(
    var_id: u16,
    imu: Option<&ImuService>,
    attitude: &AttitudeService,
    battery: &BatteryService,
    gate: &MotorGate,
) -> Option<LogValue> {
    match var_id {
        0..=10 => {
            let snap = imu.and_then(|s| s.latest());
            let v = match (var_id, snap) {
                (0, Some(s)) => s.attitude.roll,
                (1, Some(s)) => s.attitude.pitch,
                (2, Some(s)) => s.attitude.yaw,
                (3, _) => attitude.last_thrust_pct() as f32 * 655.35,
                (4, Some(s)) => s.accel_g[0],
                (5, Some(s)) => s.accel_g[1],
                (6, Some(s)) => s.accel_g[2],
                (7, Some(s)) => s.gyro_dps[0],
                (8, Some(s)) => s.gyro_dps[1],
                (9, Some(s)) => s.gyro_dps[2],
                (10, Some(s)) => s.temp_c,
                _ => 0.0,
            };
            Some(LogValue::Float(v))
        }
        11 => Some(LogValue::Float(battery.reading().0)),
        12 => {
            let code: i8 = match battery.reading().1 {
                PackState::Unwired => 0,
                PackState::Ok => 1,
                PackState::Low => 2,
                PackState::Critical => 3,
            };
            Some(LogValue::I8(code))
        }
        13..=16 => {
            let duties = if gate.is_armed() {
                attitude.last_duties()
            } else {
                [0; 4]
            };
            Some(LogValue::U32(duties[(var_id - 13) as usize]))
        }
        17 => {
            let code = if !gate.is_armed() {
                0
            } else if attitude.is_enabled() {
                2
            } else {
                1
            };
            Some(LogValue::U8(code))
        }
        _ => None,
    }
}
