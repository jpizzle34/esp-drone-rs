/** Serial battery lines: opt-in 1 Hz `bat 3.92V ok` (`bat on`) and human `bat` replies. */

export const BATTERY_STATES = ["unwired", "ok", "low", "critical"] as const;

export type BatteryState = (typeof BATTERY_STATES)[number];

export type BatteryReading = {
  volts: number | null;
  state: BatteryState;
};

/** Empty pack and full pack for the gauge. Linear, then clamped. */
export const PACK_EMPTY_V = 3;
export const PACK_FULL_V = 4.2;

const TELEMETRY = /^bat (\d+\.\d+)V (unwired|ok|low|critical)$/;

export function isBatteryTelemetry(line: string): boolean {
  return TELEMETRY.test(line.trim());
}

export function parseBatteryLine(line: string): BatteryReading | null {
  const text = line.trim();

  const telemetry = TELEMETRY.exec(text);
  if (telemetry) return reading(telemetry[1], telemetry[2] as BatteryState);

  let match = /^OK battery (\d+\.\d+) V$/.exec(text);
  if (match) return reading(match[1], "ok");

  match = /^OK battery (\d+\.\d+) V — low$/.exec(text);
  if (match) return reading(match[1], "low");

  match = /^OK battery (\d+\.\d+) V — critical, arming blocked$/.exec(text);
  if (match) return reading(match[1], "critical");

  match = /^OK battery (\d+\.\d+) V — no pack \(.+\)$/.exec(text);
  if (match) return reading(match[1], "unwired");

  match = /^battery (\d+\.\d+) V — pack detected$/.exec(text);
  if (match) return reading(match[1], "ok");

  match = /^battery low — (\d+\.\d+) V$/.exec(text);
  if (match) return reading(match[1], "low");

  match = /^battery (\d+\.\d+) V — too low$/.exec(text);
  if (match) return reading(match[1], "critical");

  if (text === "battery unplugged") return { volts: null, state: "unwired" };

  match = /^OK disarmed — battery (\d+\.\d+) V(?:, attitude mode off)?$/.exec(text);
  if (match) return reading(match[1], "critical");

  if (/^OK disarmed — battery unplugged(?:, attitude mode off)?$/.test(text)) {
    return { volts: null, state: "unwired" };
  }

  return null;
}

/** 3.00 V is 0%, 4.20 V is 100%. Unwired is not a percent — callers skip the fill. */
export function batteryPercent(volts: number): number {
  const raw = ((volts - PACK_EMPTY_V) / (PACK_FULL_V - PACK_EMPTY_V)) * 100;
  if (!Number.isFinite(raw)) return 0;
  return Math.min(100, Math.max(0, raw));
}

function reading(volts: string, state: BatteryState): BatteryReading {
  return { volts: Number(volts), state };
}
