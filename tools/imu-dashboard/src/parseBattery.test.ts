import assert from "node:assert/strict";
import { batteryPercent, parseBatteryLine } from "./parseBattery.ts";

function expectLine(
  line: string,
  volts: number | null,
  state: "unwired" | "ok" | "low" | "critical",
) {
  assert.deepEqual(parseBatteryLine(line), { volts, state }, line);
}

expectLine("bat 3.92V ok", 3.92, "ok");
expectLine("bat 3.15V low", 3.15, "low");
expectLine("bat 2.96V critical", 2.96, "critical");
expectLine("bat 0.04V unwired", 0.04, "unwired");

expectLine("OK battery 3.92 V", 3.92, "ok");
expectLine("OK battery 3.15 V — low", 3.15, "low");
expectLine("OK battery 2.96 V — critical, arming blocked", 2.96, "critical");
expectLine("OK battery 0.04 V — no pack (D34)", 0.04, "unwired");

assert.equal(parseBatteryLine("OK battery waiting for first sample (D34)"), null);

expectLine("battery 3.92 V — pack detected", 3.92, "ok");
expectLine("battery low — 3.15 V", 3.15, "low");
expectLine("battery 2.95 V — too low", 2.95, "critical");
expectLine("battery unplugged", null, "unwired");

expectLine("OK disarmed — battery 2.95 V", 2.95, "critical");
expectLine("OK disarmed — battery 2.95 V, attitude mode off", 2.95, "critical");
expectLine("OK disarmed — battery unplugged", null, "unwired");
expectLine("OK disarmed — battery unplugged, attitude mode off", null, "unwired");

const imu =
  "IMU accel=(+0.05,-0.08,+0.92)g gyro=(+0,+0,+0)°/s roll=-4.6° pitch=+3.2° yaw=+1.4° temp=29.1°C";
assert.equal(parseBatteryLine(imu), null);
assert.equal(parseBatteryLine("OK armed"), null);

assert.equal(batteryPercent(3), 0);
assert.equal(batteryPercent(4.2), 100);
assert.equal(batteryPercent(3.6), 50);
assert.equal(batteryPercent(2.9), 0);
assert.equal(batteryPercent(4.8), 100);

console.log("parseBattery ok");
