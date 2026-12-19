/**
 * WiFi/CRTP UDP link for the IMU dashboard (`--link wifi`).
 *
 * Connects to ESP-Drone SoftAP (`192.168.43.42:2390`), binds local port `2399`,
 * fetches Param + Log TOCs, starts 25 Hz (or `--hz`) log blocks, maps PID edits
 * to CRTP param writes, streams RPYT setpoints, and sends CRTP Generic Commander
 * Stop (`port 7, ch 0, [0]`) on explicit Disarm.
 */

import dgram from "node:dgram";
import type { BenchSnapshot, Duties } from "./benchState.ts";
import {
  LOG_CH_CONTROL,
  LOG_CH_DATA,
  LOG_CH_TOC,
  LOG_FLOAT,
  LOG_INT8,
  LOG_UINT8,
  PARAM_CH_READ,
  PARAM_CH_TOC,
  PARAM_CH_WRITE,
  PID_PARAM_NAMES,
  PORT_LINK,
  PORT_LOG,
  PORT_PARAM,
  PORT_PLATFORM,
  decodeCrtpUdp,
  decodeLogData,
  decodeLogInfoV2,
  decodePackState,
  decodeParamInfoV2,
  decodeParamReadFloatV2,
  decodeTocItemV2,
  encodeGetProtocolVersion,
  encodeLinkEcho,
  encodeLogCreateBlockV2,
  encodeLogGetInfoV2,
  encodeLogGetItemV2,
  encodeLogReset,
  encodeLogStartBlock,
  encodeLogStopBlock,
  encodeParamGetInfoV2,
  encodeParamGetItemV2,
  encodeParamReadV2,
  encodeParamWriteFloatV2,
  encodeParamWriteU8V2,
  encodeRpyt,
  encodeStopSetpoint,
  type CrtpPacket,
  type LogBlockVar,
  type TocItem,
} from "./crtp.ts";
import type { BatteryReading } from "./parseBattery.ts";
import type { ImuSample } from "./parseImu.ts";
import { PID_DEFAULTS, PID_LOOPS, formatGain, parseGain, type PidLoop, type PidTerms } from "./parsePid.ts";

export type WifiLinkOptions = {
  droneIp: string;
  dronePort: number;
  localPort: number;
  hz: number;
};

export type WifiLinkCallbacks = {
  onStatus: (status: string, error?: string) => void;
  onSample: (sample: ImuSample & { t: number }) => void;
  onBattery: (reading: BatteryReading) => void;
  onBench: (bench: BenchSnapshot) => void;
  onLog: (line: string) => void;
  onEvent: (message: string) => void;
};

type Waiter = {
  match: (pkt: CrtpPacket) => boolean;
  resolve: (pkt: CrtpPacket) => void;
  reject: (err: Error) => void;
  timer: ReturnType<typeof setTimeout>;
};

const BLOCK_ATT_ACC = 1;
const BLOCK_GYRO_MOT = 2;
const BLOCK_PM = 3;

export class WifiCrtpLink {
  private readonly opts: WifiLinkOptions;
  private readonly cb: WifiLinkCallbacks;
  private readonly socket: dgram.Socket;
  private readonly waiters = new Set<Waiter>();

  private paramByName = new Map<string, TocItem>();
  private logByName = new Map<string, TocItem>();
  private blocks = new Map<number, LogBlockVar[]>();

  private latest: Partial<ImuSample> = {};
  private duties: Duties = [0, 0, 0, 0];
  private armedCode = 0; // 0 disarmed, 1 armed, 2 attitude
  private commanderActive = false;
  private commanderTimer: ReturnType<typeof setInterval> | null = null;
  private cmdRoll = 0;
  private cmdPitch = 0;
  private cmdYawRate = 0;
  private cmdThrustPct = 0;
  private streamHz: number;

  private lastRxMs = 0;
  private connected = false;
  private closed = false;
  private connecting = false;
  private livenessTimer: ReturnType<typeof setInterval> | null = null;

  constructor(opts: WifiLinkOptions, cb: WifiLinkCallbacks) {
    this.opts = opts;
    this.cb = cb;
    this.streamHz = opts.hz;
    this.socket = dgram.createSocket("udp4");
  }

  async start(): Promise<void> {
    this.cb.onStatus("connecting");
    await new Promise<void>((resolve, reject) => {
      this.socket.once("error", reject);
      this.socket.bind(this.opts.localPort, "0.0.0.0", () => {
        this.socket.off("error", reject);
        resolve();
      });
    });

    this.socket.on("error", (err) => {
      this.cb.onStatus("error", err.message);
    });

    this.socket.on("message", (msg) => {
      const pkt = decodeCrtpUdp(msg);
      if (!pkt) return;
      this.lastRxMs = Date.now();
      this.dispatchPacket(pkt);
    });

    this.livenessTimer = setInterval(() => {
      if (this.closed || this.connecting) return;
      if (this.connected && Date.now() - this.lastRxMs > 2500) {
        this.connected = false;
        this.stopCommanderLoop();
        this.armedCode = 0;
        this.duties = [0, 0, 0, 0];
        this.publishBench();
        this.cb.onStatus("connecting", "WiFi link quiet — retrying");
        this.cb.onLog("WiFi link lost — reconnecting to drone...");
        void this.connectLoop();
      }
    }, 500);

    void this.connectLoop();
  }

  async close(): Promise<void> {
    this.closed = true;
    if (this.livenessTimer) {
      clearInterval(this.livenessTimer);
      this.livenessTimer = null;
    }
    this.stopCommanderLoop();
    try {
      this.sendRaw(encodeStopSetpoint());
      this.sendRaw(encodeLogReset());
    } catch {
      // ignore on shutdown
    }
    for (const w of this.waiters) {
      clearTimeout(w.timer);
      w.reject(new Error("socket closed"));
    }
    this.waiters.clear();
    await new Promise<void>((resolve) => this.socket.close(() => resolve()));
  }

  async handleCommand(rawCmd: string): Promise<void> {
    const cmd = rawCmd.trim();
    const parts = cmd.split(/\s+/);
    const head = parts[0];

    if (cmd === "disarm" || cmd === "stop") {
      this.sendExplicitDisarm();
      return;
    }

    if (!this.connected) {
      throw new Error(`drone not connected over WiFi (${this.opts.droneIp}:${this.opts.dronePort})`);
    }

    if (cmd === "arm" || cmd === "att on") {
      this.startCommanderUnlocked();
      return;
    }

    if (cmd === "att off") {
      this.cmdRoll = 0;
      this.cmdPitch = 0;
      this.cmdYawRate = 0;
      this.cmdThrustPct = 0;
      if (this.commanderActive) {
        this.sendRaw(encodeRpyt(0, 0, 0, 0));
      }
      this.cb.onLog("OK attitude thrust 0 — motors stopped (click Disarm to disarm)");
      this.publishBench();
      return;
    }

    if (cmd === "att level") {
      this.cmdRoll = 0;
      this.cmdPitch = 0;
      this.cmdYawRate = 0;
      this.cb.onLog("OK attitude level — roll 0 pitch 0");
      return;
    }

    if (parts[0] === "att" && parts[1] === "thrust" && parts[2] !== undefined) {
      const pct = Number(parts[2]);
      if (!Number.isInteger(pct) || pct < 0 || pct > 100) {
        throw new Error("thrust must be 0-100");
      }
      if (!this.commanderActive) {
        throw new Error("click arm (or att on) first to unlock WiFi commander");
      }
      this.cmdThrustPct = pct;
      this.sendRaw(encodeRpyt(this.cmdRoll, this.cmdPitch, this.cmdYawRate, this.cmdThrustPct));
      this.cb.onLog(`OK WiFi commander thrust ${pct}%`);
      return;
    }

    if (parts[0] === "att" && parts[1] === "roll" && parts[2] !== undefined) {
      const deg = Number(parts[2]);
      if (!Number.isFinite(deg) || deg < -30 || deg > 30) {
        throw new Error("roll must be -30..+30");
      }
      this.cmdRoll = deg;
      this.cb.onLog(`OK WiFi commander roll ${deg.toFixed(1)}°`);
      return;
    }

    if (parts[0] === "att" && parts[1] === "pitch" && parts[2] !== undefined) {
      const deg = Number(parts[2]);
      if (!Number.isFinite(deg) || deg < -30 || deg > 30) {
        throw new Error("pitch must be -30..+30");
      }
      this.cmdPitch = deg;
      this.cb.onLog(`OK WiFi commander pitch ${deg.toFixed(1)}°`);
      return;
    }

    if (parts[0] === "imu" && parts[1] === "on") {
      const hz = parts[2] ? Math.max(1, Math.min(100, Number(parts[2]))) : this.streamHz;
      this.streamHz = hz;
      await this.startTelemetryBlocks(hz);
      this.cb.onLog(`OK WiFi telemetry on (${hz} Hz)`);
      return;
    }

    if (cmd === "imu off") {
      await this.stopTelemetryBlocks();
      this.cb.onLog("OK WiFi telemetry off");
      return;
    }

    if (cmd === "pid") {
      await this.readAllPidParams();
      return;
    }

    if (cmd === "pid defaults") {
      await this.writePidStore("pid_store.restore");
      await this.readAllPidParams();
      return;
    }

    if (cmd === "pid save") {
      await this.writePidStore("pid_store.save");
      await this.readAllPidParams();
      this.cb.onLog("OK pid saved");
      return;
    }

    if (cmd === "pid factory") {
      await this.writePidStore("pid_store.factory");
      await this.readAllPidParams();
      return;
    }

    if (head === "pid" && parts.length === 5) {
      const loop = parts[1] as PidLoop;
      if (!PID_LOOPS.includes(loop)) {
        throw new Error(`unknown pid loop '${parts[1]}'`);
      }
      const kp = parseGain(parts[2]);
      const ki = parseGain(parts[3]);
      const kd = parseGain(parts[4]);
      if (kp === null || ki === null || kd === null) {
        throw new Error("invalid PID gain");
      }
      await this.writePidLoop(loop, { kp, ki, kd });
      const actual = await this.readPidLoop(loop);
      this.cb.onLog(
        `OK pid ${loop} ${formatGain(actual.kp)} ${formatGain(actual.ki)} ${formatGain(actual.kd)}`,
      );
      return;
    }

    throw new Error(`'${cmd}' is serial-only — use Attitude, PID, and Disarm over WiFi`);
  }

  private sendExplicitDisarm() {
    this.stopCommanderLoop();
    this.cmdRoll = 0;
    this.cmdPitch = 0;
    this.cmdYawRate = 0;
    this.cmdThrustPct = 0;
    const stopPkt = encodeStopSetpoint();
    // Send 3 packets spaced slightly so a single lost UDP datagram still cuts immediately.
    this.sendRaw(stopPkt);
    setTimeout(() => {
      if (!this.closed) this.sendRaw(stopPkt);
    }, 20);
    setTimeout(() => {
      if (!this.closed) this.sendRaw(stopPkt);
    }, 50);
    this.armedCode = 0;
    this.duties = [0, 0, 0, 0];
    this.publishBench();
    this.cb.onLog("OK disarmed — CRTP stop sent");
    this.cb.onEvent("Disarm sent over WiFi (CRTP stop)");
  }

  private startCommanderUnlocked() {
    this.cmdRoll = 0;
    this.cmdPitch = 0;
    this.cmdYawRate = 0;
    this.cmdThrustPct = 0;
    this.commanderActive = true;
    // Send zero-thrust unlock immediately, then keep alive at 20 Hz (<500 ms watchdog).
    this.sendRaw(encodeRpyt(0, 0, 0, 0));
    if (this.commanderTimer) clearInterval(this.commanderTimer);
    this.commanderTimer = setInterval(() => {
      if (this.closed || !this.commanderActive) return;
      this.sendRaw(encodeRpyt(this.cmdRoll, this.cmdPitch, this.cmdYawRate, this.cmdThrustPct));
    }, 50);
    this.cb.onLog("OK WiFi commander unlocked (20 Hz keepalive) — set Attitude thrust > 0 to arm/spin, Disarm to cut");
    this.publishBench();
  }

  private stopCommanderLoop() {
    this.commanderActive = false;
    if (this.commanderTimer) {
      clearInterval(this.commanderTimer);
      this.commanderTimer = null;
    }
  }

  private async connectLoop(): Promise<void> {
    if (this.connecting || this.closed) return;
    this.connecting = true;
    try {
      while (!this.closed) {
        try {
          await this.handshake();
          this.connected = true;
          this.cb.onStatus("streaming");
          return;
        } catch {
          this.cb.onStatus("connecting", `waiting for ${this.opts.droneIp}:${this.opts.dronePort}`);
          await sleep(1000);
        }
      }
    } finally {
      this.connecting = false;
    }
  }

  private async handshake(): Promise<void> {
    // 1. Ping link echo + protocol version
    await this.request(
      encodeLinkEcho(0x5a),
      (p) => p.port === PORT_LINK && p.channel === 0,
      600,
    );
    const ver = await this.request(
      encodeGetProtocolVersion(),
      (p) => p.port === PORT_PLATFORM && p.channel === 1 && p.data[0] === 0,
      600,
    );
    const proto = ver.data.length >= 5
      ? new DataView(ver.data.buffer, ver.data.byteOffset, ver.data.byteLength).getUint32(1, true)
      : 0;
    this.cb.onLog(`WiFi CRTP connected (${this.opts.droneIp}:${this.opts.dronePort}, protocol v${proto})`);

    // 2. Fetch Param TOC V2
    this.paramByName.clear();
    const pInfoPkt = await this.request(
      encodeParamGetInfoV2(),
      (p) => p.port === PORT_PARAM && p.channel === PARAM_CH_TOC && p.data[0] === 3,
      800,
    );
    const pInfo = decodeParamInfoV2(pInfoPkt.data);
    if (pInfo) {
      for (let id = 0; id < pInfo.count; id++) {
        const itemPkt = await this.request(
          encodeParamGetItemV2(id),
          (p) =>
            p.port === PORT_PARAM &&
            p.channel === PARAM_CH_TOC &&
            p.data[0] === 2 &&
            p.data.length >= 3 &&
            (p.data[1] | (p.data[2] << 8)) === id,
          500,
        );
        const item = decodeTocItemV2(itemPkt.data);
        if (item) this.paramByName.set(`${item.group}.${item.name}`, item);
      }
    }

    // 3. Read all PID params and feed into dashboard UI
    await this.readAllPidParams();

    // 4. Fetch Log TOC V2
    this.logByName.clear();
    const lInfoPkt = await this.request(
      encodeLogGetInfoV2(),
      (p) => p.port === PORT_LOG && p.channel === LOG_CH_TOC && p.data[0] === 3,
      800,
    );
    const lInfo = decodeLogInfoV2(lInfoPkt.data);
    if (lInfo) {
      for (let id = 0; id < lInfo.count; id++) {
        const itemPkt = await this.request(
          encodeLogGetItemV2(id),
          (p) =>
            p.port === PORT_LOG &&
            p.channel === LOG_CH_TOC &&
            p.data[0] === 2 &&
            p.data.length >= 3 &&
            (p.data[1] | (p.data[2] << 8)) === id,
          500,
        );
        const item = decodeTocItemV2(itemPkt.data);
        if (item) this.logByName.set(`${item.group}.${item.name}`, item);
      }
    }

    // 5. Reset & configure log blocks
    await this.setupAndStartLogBlocks(this.streamHz);
    this.cb.onLog(`WiFi telemetry streaming at ${this.streamHz} Hz (${this.logByName.size} log vars, ${this.paramByName.size} params)`);
  }

  private async setupAndStartLogBlocks(hz: number): Promise<void> {
    await this.request(
      encodeLogReset(),
      (p) => p.port === PORT_LOG && p.channel === LOG_CH_CONTROL && p.data[0] === 5,
      600,
    );
    this.blocks.clear();

    const makeVars = (specs: [string, number][]): LogBlockVar[] => {
      const out: LogBlockVar[] = [];
      for (const [key, logType] of specs) {
        const item = this.logByName.get(key);
        if (item) out.push({ varId: item.id, logType, key });
      }
      return out;
    };

    const block1 = makeVars([
      ["stabilizer.roll", LOG_FLOAT],
      ["stabilizer.pitch", LOG_FLOAT],
      ["stabilizer.yaw", LOG_FLOAT],
      ["acc.x", LOG_FLOAT],
      ["acc.y", LOG_FLOAT],
      ["acc.z", LOG_FLOAT],
    ]);
    const block2 = makeVars([
      ["gyro.x", LOG_FLOAT],
      ["gyro.y", LOG_FLOAT],
      ["gyro.z", LOG_FLOAT],
      ["imu.temp", LOG_FLOAT],
      ["motor.m1", LOG_UINT8],
      ["motor.m2", LOG_UINT8],
      ["motor.m3", LOG_UINT8],
      ["motor.m4", LOG_UINT8],
      ["sys.armed", LOG_UINT8],
    ]);
    const block3 = makeVars([
      ["pm.vbat", LOG_FLOAT],
      ["pm.state", LOG_INT8],
    ]);

    const defs: [number, LogBlockVar[]][] = [
      [BLOCK_ATT_ACC, block1],
      [BLOCK_GYRO_MOT, block2],
      [BLOCK_PM, block3],
    ];

    for (const [id, vars] of defs) {
      if (vars.length === 0) continue;
      this.blocks.set(id, vars);
      await this.request(
        encodeLogCreateBlockV2(id, vars),
        (p) => p.port === PORT_LOG && p.channel === LOG_CH_CONTROL && p.data[0] === 6 && p.data[1] === id,
        600,
      );
    }

    await this.startTelemetryBlocks(hz);
  }

  private async startTelemetryBlocks(hz: number): Promise<void> {
    const periodMs = Math.max(10, Math.round(1000 / Math.max(1, Math.min(100, hz))));
    for (const [id, period] of [
      [BLOCK_ATT_ACC, periodMs],
      [BLOCK_GYRO_MOT, periodMs],
      [BLOCK_PM, 500],
    ] as const) {
      if (!this.blocks.has(id)) continue;
      await this.request(
        encodeLogStartBlock(id, period),
        (p) => p.port === PORT_LOG && p.channel === LOG_CH_CONTROL && p.data[0] === 3 && p.data[1] === id,
        600,
      );
    }
  }

  private async stopTelemetryBlocks(): Promise<void> {
    for (const id of [BLOCK_ATT_ACC, BLOCK_GYRO_MOT, BLOCK_PM]) {
      if (!this.blocks.has(id)) continue;
      await this.request(
        encodeLogStopBlock(id),
        (p) => p.port === PORT_LOG && p.channel === LOG_CH_CONTROL && p.data[0] === 4 && p.data[1] === id,
        600,
      );
    }
  }

  private async readPidLoop(loop: PidLoop): Promise<PidTerms> {
    const names = PID_PARAM_NAMES[loop];
    const readOne = async (full: string, fallback: number): Promise<number> => {
      const item = this.paramByName.get(full);
      if (!item) return fallback;
      const pkt = await this.request(
        encodeParamReadV2(item.id),
        (p) =>
          p.port === PORT_PARAM &&
          p.channel === PARAM_CH_READ &&
          p.data.length >= 2 &&
          (p.data[0] | (p.data[1] << 8)) === item.id,
        600,
      );
      const decoded = decodeParamReadFloatV2(pkt.data);
      return decoded && decoded.status === 0 ? decoded.value : fallback;
    };
    const def = PID_DEFAULTS[loop];
    const kp = await readOne(names.kp, def.kp);
    const ki = await readOne(names.ki, def.ki);
    const kd = await readOne(names.kd, def.kd);
    return { kp, ki, kd };
  }

  private async readAllPidParams(): Promise<void> {
    for (const loop of PID_LOOPS) {
      const terms = await this.readPidLoop(loop);
      this.cb.onLog(
        `OK pid ${loop} ${formatGain(terms.kp)} ${formatGain(terms.ki)} ${formatGain(terms.kd)}`,
      );
    }
  }

  private async writePidStore(name: string): Promise<void> {
    const item = this.paramByName.get(name);
    if (!item) {
      throw new Error(`missing param ${name} — flash firmware that can save PID defaults`);
    }
    await this.request(
      encodeParamWriteU8V2(item.id, 1),
      (p) =>
        p.port === PORT_PARAM &&
        p.channel === PARAM_CH_WRITE &&
        p.data.length >= 3 &&
        (p.data[0] | (p.data[1] << 8)) === item.id &&
        p.data[2] === 0,
      600,
    );
  }

  private async writePidLoop(loop: PidLoop, terms: PidTerms): Promise<void> {
    const names = PID_PARAM_NAMES[loop];
    for (const term of ["kp", "ki", "kd"] as const) {
      const item = this.paramByName.get(names[term]);
      if (!item) continue;
      await this.request(
        encodeParamWriteFloatV2(item.id, terms[term]),
        (p) =>
          p.port === PORT_PARAM &&
          p.channel === PARAM_CH_WRITE &&
          p.data.length >= 2 &&
          (p.data[0] | (p.data[1] << 8)) === item.id,
        600,
      );
    }
  }

  private dispatchPacket(pkt: CrtpPacket) {
    for (const w of this.waiters) {
      if (w.match(pkt)) {
        clearTimeout(w.timer);
        this.waiters.delete(w);
        w.resolve(pkt);
        return;
      }
    }

    if (pkt.port === PORT_LOG && pkt.channel === LOG_CH_DATA && pkt.data.length >= 4) {
      const blockId = pkt.data[0];
      const vars = this.blocks.get(blockId);
      if (!vars) return;
      const decoded = decodeLogData(pkt.data, vars);
      if (!decoded) return;
      this.applyLogValues(blockId, decoded.values);
    }
  }

  private applyLogValues(blockId: number, v: Record<string, number>) {
    if (blockId === BLOCK_ATT_ACC) {
      this.latest.roll = v["stabilizer.roll"] ?? 0;
      this.latest.pitch = v["stabilizer.pitch"] ?? 0;
      this.latest.yaw = v["stabilizer.yaw"] ?? 0;
      this.latest.ax = v["acc.x"] ?? 0;
      this.latest.ay = v["acc.y"] ?? 0;
      this.latest.az = v["acc.z"] ?? 0;
      this.emitSampleIfReady();
    } else if (blockId === BLOCK_GYRO_MOT) {
      this.latest.gx = v["gyro.x"] ?? 0;
      this.latest.gy = v["gyro.y"] ?? 0;
      this.latest.gz = v["gyro.z"] ?? 0;
      this.latest.temp = v["imu.temp"] ?? 0;
      const nextDuties: Duties = [
        Math.round(v["motor.m1"] ?? 0),
        Math.round(v["motor.m2"] ?? 0),
        Math.round(v["motor.m3"] ?? 0),
        Math.round(v["motor.m4"] ?? 0),
      ];
      const nextArmed = v["sys.armed"] ?? 0;
      const changed =
        nextArmed !== this.armedCode ||
        nextDuties[0] !== this.duties[0] ||
        nextDuties[1] !== this.duties[1] ||
        nextDuties[2] !== this.duties[2] ||
        nextDuties[3] !== this.duties[3];
      // If firmware disarmed externally (watchdog, serial, battery) while we were commanding thrust > 0, stop commander loop!
      if (this.armedCode > 0 && nextArmed === 0 && this.cmdThrustPct > 0) {
        this.stopCommanderLoop();
        this.cmdThrustPct = 0;
        this.cb.onLog("Drone disarmed — WiFi commander stopped");
        this.cb.onEvent("Drone disarmed on board");
      }
      this.armedCode = nextArmed;
      this.duties = nextDuties;
      if (changed) this.publishBench();
    } else if (blockId === BLOCK_PM) {
      const state = decodePackState(v["pm.state"] ?? 0);
      const volts = state === "unwired" ? null : (v["pm.vbat"] ?? 0);
      this.cb.onBattery({ volts, state });
    }
  }

  private emitSampleIfReady() {
    if (
      this.latest.roll === undefined ||
      this.latest.ax === undefined ||
      this.latest.gx === undefined
    ) {
      return;
    }
    this.cb.onSample({
      ax: this.latest.ax ?? 0,
      ay: this.latest.ay ?? 0,
      az: this.latest.az ?? 0,
      gx: this.latest.gx ?? 0,
      gy: this.latest.gy ?? 0,
      gz: this.latest.gz ?? 0,
      roll: this.latest.roll ?? 0,
      pitch: this.latest.pitch ?? 0,
      yaw: this.latest.yaw ?? 0,
      temp: this.latest.temp ?? 0,
      t: Date.now() / 1000,
    });
  }

  private publishBench() {
    const armed = this.armedCode >= 1;
    const attitude = this.armedCode >= 2 || this.commanderActive;
    this.cb.onBench({
      armed,
      joystick: false,
      attitude,
      pulsing: false,
      duties: armed ? this.duties : [0, 0, 0, 0],
    });
  }

  private sendRaw(buf: Buffer) {
    this.socket.send(buf, this.opts.dronePort, this.opts.droneIp);
  }

  private request(
    buf: Buffer,
    match: (pkt: CrtpPacket) => boolean,
    timeoutMs: number,
  ): Promise<CrtpPacket> {
    return new Promise((resolve, reject) => {
      const waiter: Waiter = {
        match,
        resolve,
        reject,
        timer: setTimeout(() => {
          this.waiters.delete(waiter);
          reject(new Error("CRTP request timed out"));
        }, timeoutMs),
      };
      this.waiters.add(waiter);
      this.sendRaw(buf);
    });
  }
}

function sleep(ms: number): Promise<void> {
  return new Promise((resolve) => setTimeout(resolve, ms));
}
