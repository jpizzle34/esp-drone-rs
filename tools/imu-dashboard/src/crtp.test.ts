import assert from "node:assert/strict";
import {
  LOG_FLOAT,
  LOG_INT8,
  LOG_UINT8,
  PORT_LOG,
  PORT_PARAM,
  PORT_SETPOINT,
  PORT_SETPOINT_GENERIC,
  TOC_CMD_GET_ITEM_V2,
  crtpChecksum,
  decodeCrtpUdp,
  decodeLogData,
  decodePackState,
  decodeParamReadFloatV2,
  decodeTocItemV2,
  encodeCrtpUdp,
  encodeRpyt,
  encodeStopSetpoint,
  thrustPercentToRaw,
} from "./crtp.ts";

// UDP framing + checksum roundtrip and corruption detection
{
  const raw = encodeCrtpUdp(PORT_PARAM, 1, Uint8Array.from([0x05, 0x00]));
  assert.equal(raw.length, 4);
  assert.equal(raw[3], crtpChecksum(raw.subarray(0, 3)));
  const pkt = decodeCrtpUdp(raw);
  assert.ok(pkt);
  assert.equal(pkt.port, PORT_PARAM);
  assert.equal(pkt.channel, 1);
  assert.deepEqual([...pkt.data], [0x05, 0x00]);

  const bad = Buffer.from(raw);
  bad[bad.length - 1] ^= 0xff;
  assert.equal(decodeCrtpUdp(bad), null);
}

// RPYT encoding & thrust mapping
{
  assert.equal(thrustPercentToRaw(0), 0);
  assert.equal(thrustPercentToRaw(50), 32768);
  assert.equal(thrustPercentToRaw(100), 65535);
  assert.equal(thrustPercentToRaw(150), 65535);

  const pktBuf = encodeRpyt(12.5, -7.25, 30.0, 50);
  const pkt = decodeCrtpUdp(pktBuf);
  assert.ok(pkt);
  assert.equal(pkt.port, PORT_SETPOINT);
  assert.equal(pkt.channel, 0);
  assert.equal(pkt.data.length, 14);
  const view = new DataView(pkt.data.buffer, pkt.data.byteOffset, pkt.data.byteLength);
  assert.ok(Math.abs(view.getFloat32(0, true) - 12.5) < 1e-5);
  assert.ok(Math.abs(view.getFloat32(4, true) + 7.25) < 1e-5);
  assert.ok(Math.abs(view.getFloat32(8, true) - 30.0) < 1e-5);
  assert.equal(view.getUint16(12, true), 32768);
}

// Explicit disarm packet (CRTP Generic Commander stopType = 0)
{
  const pkt = decodeCrtpUdp(encodeStopSetpoint());
  assert.ok(pkt);
  assert.equal(pkt.port, PORT_SETPOINT_GENERIC);
  assert.equal(pkt.channel, 0);
  assert.deepEqual([...pkt.data], [0]);
}

// TOC item V2 + param read V2 decode
{
  const itemBuf = Buffer.concat([
    Buffer.from([TOC_CMD_GET_ITEM_V2, 3, 0, 0x06]),
    Buffer.from("pid_attitude\0pitch_kp\0", "utf8"),
  ]);
  const item = decodeTocItemV2(itemBuf);
  assert.deepEqual(item, { id: 3, type: 0x06, group: "pid_attitude", name: "pitch_kp" });

  const readBuf = Buffer.alloc(7);
  readBuf.writeUInt16LE(3, 0);
  readBuf[2] = 0;
  readBuf.writeFloatLE(5.9, 3);
  const read = decodeParamReadFloatV2(readBuf);
  assert.ok(read);
  assert.equal(read.id, 3);
  assert.equal(read.status, 0);
  assert.ok(Math.abs(read.value - 5.9) < 1e-5);
}

// Log data block decoding
{
  const vars = [
    { varId: 0, logType: LOG_FLOAT, key: "stabilizer.roll" },
    { varId: 12, logType: LOG_INT8, key: "pm.state" },
    { varId: 13, logType: LOG_UINT8, key: "motor.m1" },
  ];
  const payload = Buffer.alloc(4 + 4 + 1 + 1);
  payload[0] = 2;
  payload[1] = 0x10;
  payload[2] = 0x27;
  payload[3] = 0x00;
  payload.writeFloatLE(-4.5, 4);
  payload.writeInt8(1, 8);
  payload.writeUInt8(35, 9);
  const pkt = decodeCrtpUdp(encodeCrtpUdp(PORT_LOG, 2, payload));
  assert.ok(pkt);
  const decoded = decodeLogData(pkt.data, vars);
  assert.ok(decoded);
  assert.equal(decoded.blockId, 2);
  assert.equal(decoded.timestampMs, 0x2710);
  assert.ok(Math.abs(decoded.values["stabilizer.roll"] + 4.5) < 1e-5);
  assert.equal(decoded.values["pm.state"], 1);
  assert.equal(decoded.values["motor.m1"], 35);
  assert.equal(decodePackState(decoded.values["pm.state"]), "ok");
}

console.log("crtp tests passed");
