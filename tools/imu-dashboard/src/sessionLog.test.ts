import assert from "node:assert/strict";
import { mkdtempSync, readFileSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import path from "node:path";
import { initialBench } from "./benchState.ts";
import { eventsToCsv, eventsToJsonl, SessionLog, type SessionEvent } from "./sessionLog.ts";

const sampleEvent: SessionEvent = {
  t: 1_700_000_000.25,
  iso: "2023-11-14T22:13:20.250Z",
  kind: "sample",
  sample: {
    ax: 0.05,
    ay: -0.08,
    az: 0.92,
    gx: 1,
    gy: 2,
    gz: 3,
    roll: -4.6,
    pitch: 3.2,
    yaw: 1.4,
    temp: 29.1,
  },
  bench: { ...initialBench(), armed: true, attitude: true, duties: [13, 37, 35, 11] },
  battery: { volts: 3.92, state: "ok" },
};

const attEvent: SessionEvent = {
  t: 1_700_000_000.3,
  iso: "2023-11-14T22:13:20.300Z",
  kind: "log",
  text: "att thr 24% sp=+0.0/+0.0/+1.2 meas=-4.8/+6.3/+0.1 | M1=13 M2=37 M3=35 M4=11",
};

const pidEvent: SessionEvent = {
  t: 1_700_000_000.1,
  iso: "2023-11-14T22:13:20.100Z",
  kind: "log",
  text: "OK pid roll-rate 180 300 2.0",
};

const cmdEvent: SessionEvent = {
  t: 1_700_000_000.2,
  iso: "2023-11-14T22:13:20.200Z",
  kind: "cmd",
  text: 'att thrust 24, "hold"',
};

const csv = eventsToCsv([pidEvent, cmdEvent, sampleEvent, attEvent]);
const lines = csv.trimEnd().split("\n");
assert.equal(lines.length, 5);
assert.match(lines[0], /^iso,t,kind,roll,pitch,yaw,/);
assert.match(lines[0], /pid_roll_rate_kp/);
assert.match(lines[0], /,text$/);

const sampleRow = lines[3].split(",");
assert.equal(sampleRow[2], "sample");
assert.equal(sampleRow[3], "-4.6");
assert.equal(sampleRow[13], "13");
assert.equal(sampleRow[16], "11");
assert.equal(sampleRow[21], "1");
assert.equal(sampleRow[22], "1");
assert.equal(sampleRow[24], "3.92");
assert.equal(sampleRow[25], "ok");
assert.equal(sampleRow[35], "180");
assert.equal(sampleRow[36], "300");
assert.equal(sampleRow[37], "2");

assert.match(lines[2], /"att thrust 24, ""hold"""/);

const attRow = lines[4];
assert.match(attRow, /,24,/);
assert.match(attRow, /,1\.2,/);

const jsonl = eventsToJsonl([sampleEvent, cmdEvent]);
assert.equal(jsonl.trimEnd().split("\n").length, 2);
assert.equal(JSON.parse(jsonl.split("\n")[0]).kind, "sample");

const dir = mkdtempSync(path.join(tmpdir(), "imu-session-"));
try {
  const session = new SessionLog(dir, { link: "serial", port: "/dev/ttyACM0", hz: 25 });
  session.recordCommand("arm");
  session.recordLog("OK armed — motor output enabled");
  session.recordSample(
    { ...sampleEvent.sample!, t: sampleEvent.t },
    sampleEvent.bench!,
    { volts: 3.92, state: "ok" },
  );
  const stats = session.stats();
  assert.equal(stats.samples, 1);
  assert.equal(stats.lines, 1);
  assert.equal(stats.commands, 1);
  assert.ok(stats.path.endsWith(".jsonl"));
  await session.close();
  const written = readFileSync(stats.path, "utf8");
  assert.match(written, /session start/);
  assert.match(written, /"kind":"cmd"/);
  assert.match(written, /"kind":"sample"/);
  assert.match(session.toCsv(), /sample/);
} finally {
  rmSync(dir, { recursive: true, force: true });
}

console.log("sessionLog ok");
