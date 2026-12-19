/**
 * Host-side session recorder for the IMU dashboard.
 *
 * The on-screen serial pane keeps only the last 200 lines and drops IMU/battery
 * telemetry. Tuning needs the full stream: samples, motor duties, commands, and
 * every serial/WiFi line. This module keeps that session in memory, writes JSONL
 * as it arrives, and can emit a CSV with last-known motors, setpoints, and PID.
 */

import { createWriteStream, mkdirSync, type WriteStream } from "node:fs";
import path from "node:path";
import type { BenchSnapshot, Duties } from "./benchState.ts";
import type { BatteryReading, BatteryState } from "./parseBattery.ts";
import type { ImuSample } from "./parseImu.ts";
import {
  PID_DEFAULTS,
  PID_LOOPS,
  parsePidLine,
  type PidLoop,
  type PidTerms,
} from "./parsePid.ts";

export type SessionKind =
  | "status"
  | "sample"
  | "battery"
  | "log"
  | "cmd"
  | "stick"
  | "bench"
  | "event";

export type SessionEvent = {
  t: number;
  iso: string;
  kind: SessionKind;
  text?: string;
  sample?: ImuSample;
  battery?: { volts: number | null; state: BatteryState };
  bench?: BenchSnapshot;
  status?: string;
  error?: string;
};

export type SessionStats = {
  samples: number;
  lines: number;
  commands: number;
  events: number;
  path: string;
  startedIso: string;
};

export type SessionMeta = {
  link: string;
  port: string;
  hz: number;
};

const CSV_HEADER = [
  "iso",
  "t",
  "kind",
  "roll",
  "pitch",
  "yaw",
  "gx",
  "gy",
  "gz",
  "ax",
  "ay",
  "az",
  "temp",
  "m1",
  "m2",
  "m3",
  "m4",
  "thr",
  "sp_roll",
  "sp_pitch",
  "sp_yaw",
  "armed",
  "attitude",
  "joystick",
  "bat_v",
  "bat_state",
  "pid_roll_kp",
  "pid_roll_ki",
  "pid_roll_kd",
  "pid_pitch_kp",
  "pid_pitch_ki",
  "pid_pitch_kd",
  "pid_yaw_kp",
  "pid_yaw_ki",
  "pid_yaw_kd",
  "pid_roll_rate_kp",
  "pid_roll_rate_ki",
  "pid_roll_rate_kd",
  "pid_pitch_rate_kp",
  "pid_pitch_rate_ki",
  "pid_pitch_rate_kd",
  "pid_yaw_rate_kp",
  "pid_yaw_rate_ki",
  "pid_yaw_rate_kd",
  "text",
].join(",");

const ATT_LINE =
  /^att thr (\d+)% sp=([+-]?\d+(?:\.\d+)?)\/([+-]?\d+(?:\.\d+)?)\/([+-]?\d+(?:\.\d+)?) meas=([+-]?\d+(?:\.\d+)?)\/([+-]?\d+(?:\.\d+)?)\/([+-]?\d+(?:\.\d+)?) \| M1=(\d+) M2=(\d+) M3=(\d+) M4=(\d+)$/;

const STICK_LINE =
  /^thr (\d+)% pitch [+-]?\d+ roll [+-]?\d+ \| M1=(\d+) M2=(\d+) M3=(\d+) M4=(\d+)$/;

type LastKnown = {
  sample: ImuSample | null;
  duties: Duties;
  armed: boolean;
  attitude: boolean;
  joystick: boolean;
  thrust: number | null;
  spRoll: number | null;
  spPitch: number | null;
  spYaw: number | null;
  batVolts: number | null;
  batState: BatteryState | "";
  pid: Record<PidLoop, PidTerms>;
};

function nowStamp(t = Date.now() / 1000): { t: number; iso: string } {
  return { t, iso: new Date(t * 1000).toISOString() };
}

function fileStamp(date = new Date()): string {
  const pad = (n: number) => String(n).padStart(2, "0");
  return (
    `${date.getFullYear()}${pad(date.getMonth() + 1)}${pad(date.getDate())}` +
    `-${pad(date.getHours())}${pad(date.getMinutes())}${pad(date.getSeconds())}`
  );
}

function csvCell(value: string | number | boolean | null | undefined): string {
  if (value === null || value === undefined) return "";
  const text = String(value);
  if (/[",\n\r]/.test(text)) return `"${text.replaceAll('"', '""')}"`;
  return text;
}

function clonePid(): Record<PidLoop, PidTerms> {
  return Object.fromEntries(
    PID_LOOPS.map((loop) => [loop, { ...PID_DEFAULTS[loop] }]),
  ) as Record<PidLoop, PidTerms>;
}

function emptyLast(): LastKnown {
  return {
    sample: null,
    duties: [0, 0, 0, 0],
    armed: false,
    attitude: false,
    joystick: false,
    thrust: null,
    spRoll: null,
    spPitch: null,
    spYaw: null,
    batVolts: null,
    batState: "",
    pid: clonePid(),
  };
}

function applyLogText(last: LastKnown, text: string): void {
  const pid = parsePidLine(text);
  if (pid) {
    last.pid[pid.loop] = { ...pid.terms };
    return;
  }
  const att = ATT_LINE.exec(text.trim());
  if (att) {
    last.thrust = Number(att[1]);
    last.spRoll = Number(att[2]);
    last.spPitch = Number(att[3]);
    last.spYaw = Number(att[4]);
    last.duties = [Number(att[8]), Number(att[9]), Number(att[10]), Number(att[11])];
    last.armed = true;
    last.attitude = true;
    return;
  }
  const stick = STICK_LINE.exec(text.trim());
  if (stick) {
    last.thrust = Number(stick[1]);
    last.duties = [Number(stick[2]), Number(stick[3]), Number(stick[4]), Number(stick[5])];
    last.armed = true;
    last.joystick = true;
  }
}

function applyEvent(last: LastKnown, event: SessionEvent): void {
  if (event.sample) last.sample = event.sample;
  if (event.battery) {
    last.batVolts = event.battery.volts;
    last.batState = event.battery.state;
  }
  if (event.bench) {
    last.duties = [
      event.bench.duties[0],
      event.bench.duties[1],
      event.bench.duties[2],
      event.bench.duties[3],
    ];
    last.armed = event.bench.armed;
    last.attitude = event.bench.attitude;
    last.joystick = event.bench.joystick;
  }
  if (event.text) applyLogText(last, event.text);
}

function csvRow(event: SessionEvent, last: LastKnown): string {
  const sample = event.sample ?? last.sample;
  const pid = last.pid;
  return [
    event.iso,
    event.t.toFixed(3),
    event.kind,
    sample?.roll,
    sample?.pitch,
    sample?.yaw,
    sample?.gx,
    sample?.gy,
    sample?.gz,
    sample?.ax,
    sample?.ay,
    sample?.az,
    sample?.temp,
    last.duties[0],
    last.duties[1],
    last.duties[2],
    last.duties[3],
    last.thrust,
    last.spRoll,
    last.spPitch,
    last.spYaw,
    last.armed ? 1 : 0,
    last.attitude ? 1 : 0,
    last.joystick ? 1 : 0,
    last.batVolts,
    last.batState,
    pid.roll.kp,
    pid.roll.ki,
    pid.roll.kd,
    pid.pitch.kp,
    pid.pitch.ki,
    pid.pitch.kd,
    pid.yaw.kp,
    pid.yaw.ki,
    pid.yaw.kd,
    pid["roll-rate"].kp,
    pid["roll-rate"].ki,
    pid["roll-rate"].kd,
    pid["pitch-rate"].kp,
    pid["pitch-rate"].ki,
    pid["pitch-rate"].kd,
    pid["yaw-rate"].kp,
    pid["yaw-rate"].ki,
    pid["yaw-rate"].kd,
    event.text ?? event.status ?? "",
  ]
    .map(csvCell)
    .join(",");
}

export function eventsToCsv(events: SessionEvent[]): string {
  const last = emptyLast();
  const rows = [CSV_HEADER];
  for (const event of events) {
    applyEvent(last, event);
    rows.push(csvRow(event, last));
  }
  return `${rows.join("\n")}\n`;
}

export function eventsToJsonl(events: SessionEvent[]): string {
  return events.map((event) => JSON.stringify(event)).join("\n") + (events.length ? "\n" : "");
}

export class SessionLog {
  private readonly dir: string;
  private meta: SessionMeta;
  private events: SessionEvent[] = [];
  private stream: WriteStream | null = null;
  private filePath = "";
  private startedIso = "";
  private samples = 0;
  private lines = 0;
  private commands = 0;

  constructor(dir: string, meta: SessionMeta) {
    this.dir = dir;
    this.meta = meta;
    this.openNewFile();
  }

  stats(): SessionStats {
    return {
      samples: this.samples,
      lines: this.lines,
      commands: this.commands,
      events: this.events.length,
      path: this.filePath,
      startedIso: this.startedIso,
    };
  }

  fileName(ext: "csv" | "jsonl"): string {
    const base = path.basename(this.filePath, ".jsonl");
    return `${base}.${ext}`;
  }

  recordStatus(status: string, error = ""): void {
    this.push({
      ...nowStamp(),
      kind: "status",
      status,
      error: error || undefined,
      text: error ? `${status}: ${error}` : status,
    });
  }

  recordSample(sample: ImuSample & { t?: number }, bench: BenchSnapshot, battery: BatteryReading | null): void {
    const stamp = nowStamp(sample.t ?? Date.now() / 1000);
    this.samples += 1;
    this.push({
      ...stamp,
      kind: "sample",
      sample: {
        ax: sample.ax,
        ay: sample.ay,
        az: sample.az,
        gx: sample.gx,
        gy: sample.gy,
        gz: sample.gz,
        roll: sample.roll,
        pitch: sample.pitch,
        yaw: sample.yaw,
        temp: sample.temp,
      },
      bench: cloneBench(bench),
      battery: battery ? { volts: battery.volts, state: battery.state } : undefined,
    });
  }

  recordBattery(reading: BatteryReading): void {
    this.push({
      ...nowStamp(),
      kind: "battery",
      battery: { volts: reading.volts, state: reading.state },
      text:
        reading.volts === null
          ? `bat unwired`
          : `bat ${reading.volts.toFixed(2)}V ${reading.state}`,
    });
  }

  recordLog(text: string): void {
    this.lines += 1;
    this.push({ ...nowStamp(), kind: "log", text });
  }

  recordCommand(text: string): void {
    this.commands += 1;
    this.push({ ...nowStamp(), kind: "cmd", text });
  }

  recordStick(key: string): void {
    this.commands += 1;
    this.push({ ...nowStamp(), kind: "stick", text: key === " " ? "space" : key });
  }

  recordBench(bench: BenchSnapshot): void {
    this.push({ ...nowStamp(), kind: "bench", bench: cloneBench(bench) });
  }

  recordEvent(message: string): void {
    this.push({ ...nowStamp(), kind: "event", text: message });
  }

  toCsv(): string {
    return eventsToCsv(this.events);
  }

  toJsonl(): string {
    return eventsToJsonl(this.events);
  }

  clear(): SessionStats {
    this.closeStream();
    this.events = [];
    this.samples = 0;
    this.lines = 0;
    this.commands = 0;
    this.openNewFile();
    this.recordEvent("session cleared");
    return this.stats();
  }

  async close(): Promise<void> {
    await this.closeStreamAsync();
  }

  private push(event: SessionEvent): void {
    this.events.push(event);
    this.stream?.write(`${JSON.stringify(event)}\n`);
  }

  private openNewFile(): void {
    mkdirSync(this.dir, { recursive: true });
    const started = new Date();
    this.startedIso = started.toISOString();
    this.filePath = path.join(this.dir, `session-${fileStamp(started)}.jsonl`);
    this.stream = createWriteStream(this.filePath, { flags: "a" });
    this.push({
      ...nowStamp(),
      kind: "event",
      text: `session start link=${this.meta.link} port=${this.meta.port} hz=${this.meta.hz}`,
    });
  }

  private closeStream(): void {
    if (!this.stream) return;
    this.stream.end();
    this.stream = null;
  }

  private closeStreamAsync(): Promise<void> {
    const stream = this.stream;
    this.stream = null;
    if (!stream) return Promise.resolve();
    return new Promise((resolve) => {
      stream.end(() => resolve());
    });
  }
}

function cloneBench(bench: BenchSnapshot): BenchSnapshot {
  return {
    armed: bench.armed,
    joystick: bench.joystick,
    attitude: bench.attitude,
    pulsing: bench.pulsing,
    duties: [bench.duties[0], bench.duties[1], bench.duties[2], bench.duties[3]],
  };
}
