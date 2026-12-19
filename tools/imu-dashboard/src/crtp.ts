/**
 * CRTP-over-UDP codec for ESP-Drone (`192.168.43.42:2390`, local port `2399`).
 *
 * Wire format: `[header, payload..., checksum]` where checksum is the 8-bit
 * wrapping sum of `header` + `payload`.
 */

import type { BatteryState } from "./parseBattery.ts";
import type { PidLoop, PidTerms } from "./parsePid.ts";

export const PORT_PARAM = 0x02;
export const PORT_SETPOINT = 0x03;
export const PORT_MEM = 0x04;
export const PORT_LOG = 0x05;
export const PORT_SETPOINT_GENERIC = 0x07;
export const PORT_PLATFORM = 0x0d;
export const PORT_LINK = 0x0f;

export const LINK_CH_ECHO = 0;
export const PLATFORM_CH_VERSION = 1;
export const VERSION_GET_PROTOCOL = 0;

export const PARAM_CH_TOC = 0;
export const PARAM_CH_READ = 1;
export const PARAM_CH_WRITE = 2;

export const LOG_CH_TOC = 0;
export const LOG_CH_CONTROL = 1;
export const LOG_CH_DATA = 2;

export const TOC_CMD_GET_ITEM = 0;
export const TOC_CMD_GET_INFO = 1;
export const TOC_CMD_GET_ITEM_V2 = 2;
export const TOC_CMD_GET_INFO_V2 = 3;

export const LOG_CTRL_CREATE_BLOCK_V2 = 6;
export const LOG_CTRL_START_BLOCK = 3;
export const LOG_CTRL_STOP_BLOCK = 4;
export const LOG_CTRL_RESET = 5;

export const LOG_UINT8 = 1;
export const LOG_UINT16 = 2;
export const LOG_UINT32 = 3;
export const LOG_INT8 = 4;
export const LOG_INT16 = 5;
export const LOG_INT32 = 6;
export const LOG_FLOAT = 7;

export const PARAM_FLOAT = 0x06;
export const PARAM_UINT8 = 0x08;

export type CrtpPacket = {
  port: number;
  channel: number;
  data: Uint8Array;
};

export type TocItem = {
  id: number;
  type: number;
  group: string;
  name: string;
};

export function crtpHeader(port: number, channel: number): number {
  return ((port & 0x0f) << 4) | (channel & 0x03);
}

export function crtpChecksum(bytes: Uint8Array): number {
  let sum = 0;
  for (let i = 0; i < bytes.length; i++) {
    sum = (sum + bytes[i]) & 0xff;
  }
  return sum;
}

export function encodeCrtpUdp(
  port: number,
  channel: number,
  data: Uint8Array = new Uint8Array(0),
): Buffer {
  const out = Buffer.allocUnsafe(data.length + 2);
  out[0] = crtpHeader(port, channel);
  out.set(data, 1);
  out[data.length + 1] = crtpChecksum(out.subarray(0, data.length + 1));
  return out;
}

export function decodeCrtpUdp(buf: Uint8Array): CrtpPacket | null {
  if (buf.length < 2 || buf.length > 32) return null;
  const body = buf.subarray(0, buf.length - 1);
  const expected = buf[buf.length - 1];
  if (crtpChecksum(body) !== expected) return null;
  const header = body[0];
  return {
    port: (header >> 4) & 0x0f,
    channel: header & 0x03,
    data: body.subarray(1),
  };
}

/** Map 0..100 duty percent to Crazyflie uint16 thrust 0..65535. */
export function thrustPercentToRaw(percent: number): number {
  const clamped = Math.max(0, Math.min(100, Math.round(percent)));
  if (clamped === 0) return 0;
  return Math.round((clamped * 65535) / 100);
}

/** Encode Port 3 Ch 0 legacy RPYT commander packet. */
export function encodeRpyt(
  rollDeg: number,
  pitchDeg: number,
  yawRateDps: number,
  thrustPct: number,
): Buffer {
  const payload = Buffer.allocUnsafe(14);
  payload.writeFloatLE(rollDeg, 0);
  payload.writeFloatLE(pitchDeg, 4);
  payload.writeFloatLE(yawRateDps, 8);
  payload.writeUInt16LE(thrustPercentToRaw(thrustPct), 12);
  return encodeCrtpUdp(PORT_SETPOINT, 0, payload);
}

/** Encode Port 7 Ch 0 Generic Commander Stop packet (`stopType = 0`) — immediate disarm. */
export function encodeStopSetpoint(): Buffer {
  return encodeCrtpUdp(PORT_SETPOINT_GENERIC, 0, Uint8Array.from([0x00]));
}

export function encodeGetProtocolVersion(): Buffer {
  return encodeCrtpUdp(PORT_PLATFORM, PLATFORM_CH_VERSION, Uint8Array.from([VERSION_GET_PROTOCOL]));
}

export function encodeLinkEcho(tag = 0x42): Buffer {
  return encodeCrtpUdp(PORT_LINK, LINK_CH_ECHO, Uint8Array.from([tag]));
}

export function encodeParamGetInfoV2(): Buffer {
  return encodeCrtpUdp(PORT_PARAM, PARAM_CH_TOC, Uint8Array.from([TOC_CMD_GET_INFO_V2]));
}

export function encodeParamGetItemV2(id: number): Buffer {
  const buf = Buffer.allocUnsafe(3);
  buf[0] = TOC_CMD_GET_ITEM_V2;
  buf.writeUInt16LE(id, 1);
  return encodeCrtpUdp(PORT_PARAM, PARAM_CH_TOC, buf);
}

export function encodeParamReadV2(id: number): Buffer {
  const buf = Buffer.allocUnsafe(2);
  buf.writeUInt16LE(id, 0);
  return encodeCrtpUdp(PORT_PARAM, PARAM_CH_READ, buf);
}

export function encodeParamWriteFloatV2(id: number, value: number): Buffer {
  const buf = Buffer.allocUnsafe(6);
  buf.writeUInt16LE(id, 0);
  buf.writeFloatLE(value, 2);
  return encodeCrtpUdp(PORT_PARAM, PARAM_CH_WRITE, buf);
}

export function encodeParamWriteU8V2(id: number, value: number): Buffer {
  const buf = Buffer.allocUnsafe(3);
  buf.writeUInt16LE(id, 0);
  buf[2] = value & 0xff;
  return encodeCrtpUdp(PORT_PARAM, PARAM_CH_WRITE, buf);
}

export function decodeParamInfoV2(data: Uint8Array): { count: number; crc: number } | null {
  if (data.length < 7 || data[0] !== TOC_CMD_GET_INFO_V2) return null;
  const view = new DataView(data.buffer, data.byteOffset, data.byteLength);
  return { count: view.getUint16(1, true), crc: view.getUint32(3, true) };
}

export function decodeTocItemV2(data: Uint8Array): TocItem | null {
  if (data.length < 6 || data[0] !== TOC_CMD_GET_ITEM_V2) return null;
  const view = new DataView(data.buffer, data.byteOffset, data.byteLength);
  const id = view.getUint16(1, true);
  const type = data[3];
  const rest = data.subarray(4);
  const gEnd = rest.indexOf(0);
  if (gEnd < 0) return null;
  const nStart = gEnd + 1;
  const nEnd = rest.indexOf(0, nStart);
  if (nEnd < 0) return null;
  const group = Buffer.from(rest.subarray(0, gEnd)).toString("utf8");
  const name = Buffer.from(rest.subarray(nStart, nEnd)).toString("utf8");
  return { id, type, group, name };
}

export function decodeParamReadFloatV2(
  data: Uint8Array,
): { id: number; status: number; value: number } | null {
  if (data.length < 7) return null;
  const view = new DataView(data.buffer, data.byteOffset, data.byteLength);
  return {
    id: view.getUint16(0, true),
    status: data[2],
    value: view.getFloat32(3, true),
  };
}

export function encodeLogGetInfoV2(): Buffer {
  return encodeCrtpUdp(PORT_LOG, LOG_CH_TOC, Uint8Array.from([TOC_CMD_GET_INFO_V2]));
}

export function encodeLogGetItemV2(id: number): Buffer {
  const buf = Buffer.allocUnsafe(3);
  buf[0] = TOC_CMD_GET_ITEM_V2;
  buf.writeUInt16LE(id, 1);
  return encodeCrtpUdp(PORT_LOG, LOG_CH_TOC, buf);
}

export function decodeLogInfoV2(data: Uint8Array): { count: number; crc: number } | null {
  if (data.length < 9 || data[0] !== TOC_CMD_GET_INFO_V2) return null;
  const view = new DataView(data.buffer, data.byteOffset, data.byteLength);
  return { count: view.getUint16(1, true), crc: view.getUint32(3, true) };
}

export function encodeLogReset(): Buffer {
  return encodeCrtpUdp(PORT_LOG, LOG_CH_CONTROL, Uint8Array.from([LOG_CTRL_RESET]));
}

export type LogBlockVar = {
  varId: number;
  logType: number;
  key: string;
};

export function encodeLogCreateBlockV2(blockId: number, vars: LogBlockVar[]): Buffer {
  const buf = Buffer.allocUnsafe(2 + vars.length * 3);
  buf[0] = LOG_CTRL_CREATE_BLOCK_V2;
  buf[1] = blockId & 0xff;
  let off = 2;
  for (const v of vars) {
    buf[off] = v.logType & 0x0f;
    buf.writeUInt16LE(v.varId, off + 1);
    off += 3;
  }
  return encodeCrtpUdp(PORT_LOG, LOG_CH_CONTROL, buf);
}

export function encodeLogStartBlock(blockId: number, periodMs: number): Buffer {
  const period10ms = Math.max(1, Math.min(255, Math.round(periodMs / 10)));
  return encodeCrtpUdp(
    PORT_LOG,
    LOG_CH_CONTROL,
    Uint8Array.from([LOG_CTRL_START_BLOCK, blockId & 0xff, period10ms]),
  );
}

export function encodeLogStopBlock(blockId: number): Buffer {
  return encodeCrtpUdp(
    PORT_LOG,
    LOG_CH_CONTROL,
    Uint8Array.from([LOG_CTRL_STOP_BLOCK, blockId & 0xff]),
  );
}

export function decodeLogData(
  data: Uint8Array,
  vars: LogBlockVar[],
): { blockId: number; timestampMs: number; values: Record<string, number> } | null {
  if (data.length < 4) return null;
  const blockId = data[0];
  const timestampMs = data[1] | (data[2] << 8) | (data[3] << 16);
  const view = new DataView(data.buffer, data.byteOffset, data.byteLength);
  const values: Record<string, number> = {};
  let off = 4;
  for (const v of vars) {
    switch (v.logType) {
      case LOG_UINT8:
        if (off + 1 > data.length) return null;
        values[v.key] = view.getUint8(off);
        off += 1;
        break;
      case LOG_INT8:
        if (off + 1 > data.length) return null;
        values[v.key] = view.getInt8(off);
        off += 1;
        break;
      case LOG_UINT16:
        if (off + 2 > data.length) return null;
        values[v.key] = view.getUint16(off, true);
        off += 2;
        break;
      case LOG_INT16:
        if (off + 2 > data.length) return null;
        values[v.key] = view.getInt16(off, true);
        off += 2;
        break;
      case LOG_UINT32:
        if (off + 4 > data.length) return null;
        values[v.key] = view.getUint32(off, true);
        off += 4;
        break;
      case LOG_INT32:
        if (off + 4 > data.length) return null;
        values[v.key] = view.getInt32(off, true);
        off += 4;
        break;
      case LOG_FLOAT:
        if (off + 4 > data.length) return null;
        values[v.key] = view.getFloat32(off, true);
        off += 4;
        break;
      default:
        return null;
    }
  }
  return { blockId, timestampMs, values };
}

export function decodePackState(code: number): BatteryState {
  switch (code) {
    case 1:
      return "ok";
    case 2:
      return "low";
    case 3:
      return "critical";
    default:
      return "unwired";
  }
}

export const PID_PARAM_NAMES: Record<PidLoop, Record<keyof PidTerms, string>> = {
  roll: { kp: "pid_attitude.roll_kp", ki: "pid_attitude.roll_ki", kd: "pid_attitude.roll_kd" },
  pitch: { kp: "pid_attitude.pitch_kp", ki: "pid_attitude.pitch_ki", kd: "pid_attitude.pitch_kd" },
  yaw: { kp: "pid_attitude.yaw_kp", ki: "pid_attitude.yaw_ki", kd: "pid_attitude.yaw_kd" },
  "roll-rate": { kp: "pid_rate.roll_kp", ki: "pid_rate.roll_ki", kd: "pid_rate.roll_kd" },
  "pitch-rate": { kp: "pid_rate.pitch_kp", ki: "pid_rate.pitch_ki", kd: "pid_rate.pitch_kd" },
  "yaw-rate": { kp: "pid_rate.yaw_kp", ki: "pid_rate.yaw_ki", kd: "pid_rate.yaw_kd" },
};
